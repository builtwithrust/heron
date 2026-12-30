use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use heron_core::{
    CredentialProfile, CredentialSecret, SnmpSystemInfo, SnmpV3AuthProto, SnmpV3PrivProto,
    SnmpV3SecurityLevel, SnmpVersion, SnmpWalkVarbind,
};
use snmp2::{v3, AsyncSession, Oid, Value};

const SYS_DESCR_OID: &[u64] = &[1, 3, 6, 1, 2, 1, 1, 1, 0];
const SYS_OBJECT_ID_OID: &[u64] = &[1, 3, 6, 1, 2, 1, 1, 2, 0];
const SYS_UPTIME_OID: &[u64] = &[1, 3, 6, 1, 2, 1, 1, 3, 0];
const SYS_NAME_OID: &[u64] = &[1, 3, 6, 1, 2, 1, 1, 5, 0];
const SYS_LOCATION_OID: &[u64] = &[1, 3, 6, 1, 2, 1, 1, 6, 0];

pub async fn open_session(
    address: &str,
    profile: &CredentialProfile,
    secret: &CredentialSecret,
) -> Result<AsyncSession> {
    let target = if address.contains(':') {
        address.to_string()
    } else {
        format!("{}:{}", address.trim(), profile.port)
    };
    let timeout = Duration::from_millis(profile.timeout_ms.max(250) as u64);

    match (profile.version, secret) {
        (SnmpVersion::V1, CredentialSecret::Community { community }) => {
            AsyncSession::new_v1(&target, community.as_bytes(), 1)
                .await
                .map_err(|e| anyhow!("SNMPv1 session error: {e:?}"))
        }
        (SnmpVersion::V2c, CredentialSecret::Community { community }) => {
            AsyncSession::new_v2c(&target, community.as_bytes(), 1)
                .await
                .map_err(|e| anyhow!("SNMPv2c session error: {e:?}"))
        }
        (SnmpVersion::V3, secret) => {
            let security = build_v3_security(secret).ok_or_else(|| {
                anyhow!(
                    "Credential secret kind does not match SNMP version {:?}",
                    profile.version
                )
            })?;
            let mut session = AsyncSession::new_v3(&target, 1, security)
                .await
                .map_err(|e| anyhow!("SNMPv3 session error: {e:?}"))?;
            tokio::time::timeout(timeout, session.init())
                .await
                .map_err(|_| anyhow!("SNMPv3 engine discovery timed out"))?
                .map_err(|e| anyhow!("SNMPv3 init failed: {e:?}"))?;
            Ok(session)
        }
        _ => Err(anyhow!(
            "Credential secret kind does not match SNMP version {:?}",
            profile.version
        )),
    }
}

pub fn build_v3_security(secret: &CredentialSecret) -> Option<v3::Security> {
    let CredentialSecret::V3 {
        username,
        security_level,
        auth_proto,
        auth_pass,
        priv_proto,
        priv_pass,
        context_name,
    } = secret
    else {
        return None;
    };
    let auth_bytes = auth_pass.clone().unwrap_or_default().into_bytes();
    let auth = match security_level {
        SnmpV3SecurityLevel::NoAuthNoPriv => v3::Auth::NoAuthNoPriv,
        SnmpV3SecurityLevel::AuthNoPriv => v3::Auth::AuthNoPriv,
        SnmpV3SecurityLevel::AuthPriv => v3::Auth::AuthPriv {
            cipher: map_priv_proto(priv_proto.unwrap_or_default()),
            privacy_password: priv_pass.clone().unwrap_or_default().into_bytes(),
        },
    };
    let mut security = v3::Security::new(username.as_bytes(), &auth_bytes)
        .with_auth_protocol(map_auth_proto(auth_proto.unwrap_or_default()))
        .with_auth(auth);
    if let Some(ctx) = context_name.as_deref().filter(|s| !s.is_empty()) {
        security = security.with_context_name(ctx);
    }
    Some(security)
}

fn map_auth_proto(p: SnmpV3AuthProto) -> v3::AuthProtocol {
    match p {
        SnmpV3AuthProto::Md5 => v3::AuthProtocol::Md5,
        SnmpV3AuthProto::Sha1 => v3::AuthProtocol::Sha1,
        SnmpV3AuthProto::Sha256 => v3::AuthProtocol::Sha256,
        SnmpV3AuthProto::Sha512 => v3::AuthProtocol::Sha512,
    }
}

fn map_priv_proto(p: SnmpV3PrivProto) -> v3::Cipher {
    match p {
        SnmpV3PrivProto::Des => v3::Cipher::Des,
        SnmpV3PrivProto::Aes128 => v3::Cipher::Aes128,
        SnmpV3PrivProto::Aes192 => v3::Cipher::Aes192,
        SnmpV3PrivProto::Aes256 => v3::Cipher::Aes256,
    }
}

pub async fn fetch_system_info(
    address: &str,
    profile: &CredentialProfile,
    secret: &CredentialSecret,
) -> Result<SnmpSystemInfo> {
    let start = Instant::now();
    let timeout = Duration::from_millis(profile.timeout_ms.max(250) as u64);
    let mut session = open_session(address, profile, secret).await?;

    let oids = [
        Oid::from(SYS_DESCR_OID).map_err(|e| anyhow!("oid: {e:?}"))?,
        Oid::from(SYS_OBJECT_ID_OID).map_err(|e| anyhow!("oid: {e:?}"))?,
        Oid::from(SYS_UPTIME_OID).map_err(|e| anyhow!("oid: {e:?}"))?,
        Oid::from(SYS_NAME_OID).map_err(|e| anyhow!("oid: {e:?}"))?,
        Oid::from(SYS_LOCATION_OID).map_err(|e| anyhow!("oid: {e:?}"))?,
    ];
    let oid_refs: Vec<&Oid<'_>> = oids.iter().collect();

    let resp = tokio::time::timeout(timeout, session.get_many(&oid_refs))
        .await
        .map_err(|_| anyhow!("SNMP GET timed out after {}ms", profile.timeout_ms))?
        .map_err(|e| anyhow!("SNMP GET failed: {e:?}"))?;

    let mut sys_descr = None;
    let mut sys_object_id = None;
    let mut sys_uptime_ticks = None;
    let mut sys_name = None;
    let mut sys_location = None;

    for (oid, val) in resp.varbinds {
        let oid_str = oid.to_string();
        match oid_str.trim_start_matches('.') {
            "1.3.6.1.2.1.1.1.0" => sys_descr = Some(format_value(&val).1),
            "1.3.6.1.2.1.1.2.0" => sys_object_id = Some(format_value(&val).1),
            "1.3.6.1.2.1.1.3.0" => {
                if let Value::Timeticks(t) = val {
                    sys_uptime_ticks = Some(t as u64);
                }
            }
            "1.3.6.1.2.1.1.5.0" => sys_name = Some(format_value(&val).1),
            "1.3.6.1.2.1.1.6.0" => sys_location = Some(format_value(&val).1),
            _ => {}
        }
    }

    let vendor_profile =
        fingerprint_vendor(sys_object_id.as_deref(), sys_descr.as_deref()).to_string();

    Ok(SnmpSystemInfo {
        sys_name,
        sys_descr,
        sys_object_id,
        sys_location,
        sys_uptime_ticks,
        vendor_profile,
        rtt_ms: start.elapsed().as_millis() as u64,
    })
}

pub async fn walk_subtree(
    address: &str,
    profile: &CredentialProfile,
    secret: &CredentialSecret,
    base_oid_str: &str,
    max_results: usize,
) -> Result<Vec<SnmpWalkVarbind>> {
    let base_parts = parse_oid_parts(base_oid_str)?;
    let mut current_oid = Oid::from(&base_parts).map_err(|e| anyhow!("invalid OID: {e:?}"))?;
    let base_prefix = format!("{}.", base_oid_str.trim().trim_start_matches('.'));
    let timeout = Duration::from_millis(profile.timeout_ms.max(250) as u64);
    let mut session = open_session(address, profile, secret).await?;

    let mut results = Vec::new();
    let limit = max_results.clamp(1, 500);

    while results.len() < limit {
        let resp = tokio::time::timeout(timeout, session.getnext(&current_oid))
            .await
            .map_err(|_| anyhow!("SNMP GETNEXT timed out"))?
            .map_err(|e| anyhow!("SNMP GETNEXT failed: {e:?}"))?;

        let mut progressed = false;
        for (oid, val) in resp.varbinds {
            let oid_str = oid.to_string();
            let clean = oid_str.trim_start_matches('.');
            if !clean.starts_with(&base_prefix) && clean != base_oid_str.trim().trim_start_matches('.')
            {
                return Ok(results);
            }
            if matches!(val, Value::EndOfMibView | Value::NoSuchObject | Value::NoSuchInstance) {
                return Ok(results);
            }
            let (vtype, vstr) = format_value(&val);
            results.push(SnmpWalkVarbind {
                oid: clean.to_string(),
                symbolic_name: heron_mib::resolve_well_known_oid(clean).map(ToString::to_string),
                value_type: vtype.to_string(),
                value: vstr,
            });
            let next_parts = parse_oid_parts(clean)?;
            current_oid = Oid::from(&next_parts).map_err(|e| anyhow!("oid: {e:?}"))?;
            progressed = true;
            if results.len() >= limit {
                break;
            }
        }
        if !progressed {
            break;
        }
    }

    Ok(results)
}

/// Discovers network interfaces on a device by walking `ifDescr`, `ifOperStatus`,
/// `ifSpeed`, `ifName`, and `ifHighSpeed` (preferring 64-bit `ifXTable` counters).
pub async fn discover_interfaces(
    address: &str,
    profile: &CredentialProfile,
    secret: &CredentialSecret,
) -> Result<Vec<heron_core::DiscoveredInterface>> {
    use std::collections::BTreeMap;

    let descrs = walk_subtree(address, profile, secret, "1.3.6.1.2.1.2.2.1.2", 128).await?;
    let statuses = walk_subtree(address, profile, secret, "1.3.6.1.2.1.2.2.1.8", 128)
        .await
        .unwrap_or_default();
    let speeds = walk_subtree(address, profile, secret, "1.3.6.1.2.1.2.2.1.5", 128)
        .await
        .unwrap_or_default();
    let if_names = walk_subtree(address, profile, secret, "1.3.6.1.2.1.31.1.1.1.1", 128)
        .await
        .unwrap_or_default();
    let high_speeds = walk_subtree(address, profile, secret, "1.3.6.1.2.1.31.1.1.1.15", 128)
        .await
        .unwrap_or_default();

    let mut map: BTreeMap<u32, heron_core::DiscoveredInterface> = BTreeMap::new();
    for vb in descrs {
        if let Some(idx) = vb.oid.rsplit('.').next().and_then(|s| s.parse::<u32>().ok()) {
            map.insert(
                idx,
                heron_core::DiscoveredInterface {
                    if_index: idx,
                    name: vb.value.clone(),
                    descr: vb.value,
                    oper_status: "unknown".to_string(),
                    speed_mbps: 0,
                    use_64bit: !high_speeds.is_empty(),
                },
            );
        }
    }

    for vb in if_names {
        if let Some(idx) = vb.oid.rsplit('.').next().and_then(|s| s.parse::<u32>().ok()) {
            if let Some(iface) = map.get_mut(&idx) {
                if !vb.value.trim().is_empty() {
                    iface.name = vb.value;
                }
            }
        }
    }

    for vb in statuses {
        if let Some(idx) = vb.oid.rsplit('.').next().and_then(|s| s.parse::<u32>().ok()) {
            if let Some(iface) = map.get_mut(&idx) {
                iface.oper_status = match vb.value.as_str() {
                    "1" => "up".to_string(),
                    "2" => "down".to_string(),
                    "5" => "dormant".to_string(),
                    other => other.to_string(),
                };
            }
        }
    }

    for vb in speeds {
        if let Some(idx) = vb.oid.rsplit('.').next().and_then(|s| s.parse::<u32>().ok()) {
            if let Some(iface) = map.get_mut(&idx) {
                if let Ok(bps) = vb.value.parse::<u64>() {
                    iface.speed_mbps = bps / 1_000_000;
                }
            }
        }
    }

    for vb in high_speeds {
        if let Some(idx) = vb.oid.rsplit('.').next().and_then(|s| s.parse::<u32>().ok()) {
            if let Some(iface) = map.get_mut(&idx) {
                if let Ok(mbps) = vb.value.parse::<u64>() {
                    if mbps > 0 {
                        iface.speed_mbps = mbps;
                        iface.use_64bit = true;
                    }
                }
            }
        }
    }

    Ok(map.into_values().collect())
}

/// Batched SNMP GET for a list of OID strings, returning `(oid, numeric_u64_or_f64, text)`.
pub async fn get_oids_batched(
    address: &str,
    profile: &CredentialProfile,
    secret: &CredentialSecret,
    oid_strings: &[String],
) -> Result<std::collections::HashMap<String, (Option<u64>, Option<f64>, String)>> {
    use std::collections::HashMap;

    let mut out = HashMap::new();
    if oid_strings.is_empty() {
        return Ok(out);
    }

    let timeout = Duration::from_millis(profile.timeout_ms.max(250) as u64);
    let mut session = open_session(address, profile, secret).await?;

    for chunk in oid_strings.chunks(20) {
        let mut parsed_parts = Vec::with_capacity(chunk.len());
        for s in chunk {
            if let Ok(parts) = parse_oid_parts(s) {
                parsed_parts.push(parts);
            }
        }
        let mut oids = Vec::with_capacity(parsed_parts.len());
        for p in &parsed_parts {
            if let Ok(o) = Oid::from(p) {
                oids.push(o);
            }
        }
        if oids.is_empty() {
            continue;
        }
        let refs: Vec<&Oid<'_>> = oids.iter().collect();
        let resp = tokio::time::timeout(timeout, session.get_many(&refs))
            .await
            .map_err(|_| anyhow!("SNMP batched GET timed out"))?
            .map_err(|e| anyhow!("SNMP batched GET failed: {e:?}"))?;

        for (oid, val) in resp.varbinds {
            let key = oid.to_string().trim_start_matches('.').to_string();
            let raw_u64 = match val {
                Value::Counter64(c) => Some(c),
                Value::Counter32(c) => Some(c as u64),
                Value::Unsigned32(u) => Some(u as u64),
                Value::Timeticks(t) => Some(t as u64),
                Value::Integer(i) if i >= 0 => Some(i as u64),
                _ => None,
            };
            let raw_f64 = match val {
                Value::Integer(i) => Some(i as f64),
                _ => raw_u64.map(|v| v as f64),
            };
            let (_, text) = format_value(&val);
            out.insert(key, (raw_u64, raw_f64, text));
        }
    }

    Ok(out)
}

fn parse_oid_parts(s: &str) -> Result<Vec<u64>> {
    let trimmed = s.trim().trim_start_matches('.');
    if trimmed.is_empty() {
        return Err(anyhow!("OID cannot be empty"));
    }
    trimmed
        .split('.')
        .map(|part| part.parse::<u64>().with_context(|| format!("invalid OID arc: {part}")))
        .collect()
}

pub(crate) fn format_value(val: &Value<'_>) -> (&'static str, String) {
    match val {
        Value::Boolean(b) => ("Boolean", b.to_string()),
        Value::Null => ("Null", "null".to_string()),
        Value::Integer(i) => ("Integer32", i.to_string()),
        Value::OctetString(bytes) => {
            if bytes.iter().all(|b| b.is_ascii_graphic() || *b == b' ' || *b == b'\t' || *b == b'\r' || *b == b'\n') {
                ("OctetString", String::from_utf8_lossy(bytes).trim().to_string())
            } else {
                let hex = bytes
                    .iter()
                    .map(|b| format!("{b:02X}"))
                    .collect::<Vec<_>>()
                    .join(":");
                ("OctetString", hex)
            }
        }
        Value::ObjectIdentifier(oid) => ("OID", oid.to_string()),
        Value::IpAddress(ip) => ("IpAddress", format!("{}.{}.{}.{}", ip[0], ip[1], ip[2], ip[3])),
        Value::Counter32(c) => ("Counter32", c.to_string()),
        Value::Unsigned32(u) => ("Gauge32", u.to_string()),
        Value::Timeticks(t) => ("TimeTicks", format_timeticks(*t as u64)),
        Value::Counter64(c) => ("Counter64", c.to_string()),
        _ => ("Other", format!("{val:?}")),
    }
}

pub fn format_timeticks(ticks: u64) -> String {
    let total_secs = ticks / 100;
    let days = total_secs / 86_400;
    let hours = (total_secs % 86_400) / 3_600;
    let mins = (total_secs % 3_600) / 60;
    if days > 0 {
        format!("{days}d {hours:02}h {mins:02}m")
    } else {
        format!("{hours:02}h {mins:02}m")
    }
}

pub fn fingerprint_vendor(sys_object_id: Option<&str>, sys_descr: Option<&str>) -> &'static str {
    let oid = sys_object_id.unwrap_or_default();
    let descr = sys_descr.unwrap_or_default().to_ascii_lowercase();

    if oid.contains("1.3.6.1.4.1.9.") || descr.contains("cisco") {
        "Cisco IOS"
    } else if oid.contains("1.3.6.1.4.1.14988.") || descr.contains("mikrotik") || descr.contains("routeros") {
        "MikroTik RouterOS"
    } else if oid.contains("1.3.6.1.4.1.6574.") || descr.contains("synology") {
        "Synology DSM"
    } else if oid.contains("1.3.6.1.4.1.318.") || descr.contains("apc") {
        "APC Smart-UPS"
    } else if oid.contains("1.3.6.1.4.1.41112.") || descr.contains("ubiquiti") || descr.contains("unifi") {
        "Ubiquiti UniFi"
    } else if oid.contains("1.3.6.1.4.1.311.") || descr.contains("windows") {
        "Windows SNMP"
    } else if oid.contains("1.3.6.1.4.1.8072.") || descr.contains("linux") {
        "Linux Net-SNMP"
    } else {
        "Generic SNMP"
    }
}
