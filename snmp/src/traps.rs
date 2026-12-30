use std::net::SocketAddr;
use std::sync::Arc;

use anyhow::Result;
use heron_core::SnmpVersion;
use serde_json::json;
use snmp2::{MessageType, Pdu, Value, Version};
use tokio::net::UdpSocket;
use tracing::{debug, info, warn};

use crate::client::{self, format_value};
use crate::SnmpMonitorEngine;

const SNMP_TRAP_OID: &str = "1.3.6.1.6.3.1.1.4.1.0";

#[derive(Debug, Clone)]
pub struct TrapListenerStatus {
    pub enabled: bool,
    pub port: u16,
    pub bound: bool,
    pub error: Option<String>,
}

impl Default for TrapListenerStatus {
    fn default() -> Self {
        Self {
            enabled: false,
            port: 1162,
            bound: false,
            error: None,
        }
    }
}

struct DecodedTrap {
    version: String,
    trap_oid: String,
    resolved_name: Option<String>,
    severity: String,
    varbinds_json: String,
}

pub async fn run(engine: Arc<SnmpMonitorEngine>, port: u16) -> Result<()> {
    let socket = match UdpSocket::bind(("0.0.0.0", port)).await {
        Ok(socket) => socket,
        Err(err) => {
            let message = format!("UDP {port}: {err}");
            engine.trap_status_mut().error = Some(message.clone());
            warn!("SNMP trap listener failed to bind: {message}");
            engine.changed_notify().notify_waiters();
            return Ok(());
        }
    };
    {
        let mut status = engine.trap_status_mut();
        status.bound = true;
        status.error = None;
    }
    info!("SNMP trap listener bound on UDP {port} (v1, v2c, v3)");
    engine.changed_notify().notify_waiters();

    let mut buf = vec![0u8; 65535];
    loop {
        let (len, addr) = match socket.recv_from(&mut buf).await {
            Ok(pair) => pair,
            Err(err) => {
                warn!("SNMP trap recv failed: {err}");
                continue;
            }
        };
        let packet = buf[..len].to_vec();
        if let Some(decoded) = decode_packet(&engine, &packet) {
            if let Err(err) = store_trap(&engine, addr, decoded) {
                warn!("failed to store SNMP trap from {addr}: {err}");
            }
        }
    }
}

fn decode_packet(engine: &SnmpMonitorEngine, bytes: &[u8]) -> Option<DecodedTrap> {
    if let Ok(pdu) = Pdu::from_bytes(bytes) {
        if matches!(pdu.version().ok(), Some(Version::V1 | Version::V2C)) {
            return decode_pdu(&pdu);
        }
    }

    let creds = engine.credentials().list().ok()?;
    for profile in creds.into_iter().filter(|p| p.version == SnmpVersion::V3) {
        let Ok(Some((_, secret))) = engine.credentials().get_decrypted(profile.id) else {
            continue;
        };
        let Some(mut security) = client::build_v3_security(&secret) else {
            continue;
        };
        match Pdu::from_bytes_with_security(bytes, Some(&mut security)) {
            Ok(pdu) => {
                if let Some(decoded) = decode_pdu(&pdu) {
                    return Some(decoded);
                }
            }
            Err(err) => debug!(
                user = %profile.name,
                "SNMPv3 trap did not match credential: {err:?}"
            ),
        }
    }
    None
}

fn decode_pdu(pdu: &Pdu<'_>) -> Option<DecodedTrap> {
    let version = match pdu.version().ok()? {
        Version::V1 => "v1",
        Version::V2C => "v2c",
        Version::V3 => "v3",
    };
    let version = match pdu.message_type {
        MessageType::Trap | MessageType::TrapV1 => version.to_string(),
        MessageType::InformRequest => format!("{version} inform"),
        _ => return None,
    };

    let v1_oid = pdu.v1_trap_info.as_ref().map(|info| match info.generic_trap {
        0 => "1.3.6.1.6.3.1.1.5.1".to_string(),
        1 => "1.3.6.1.6.3.1.1.5.2".to_string(),
        2 => "1.3.6.1.6.3.1.1.5.3".to_string(),
        3 => "1.3.6.1.6.3.1.1.5.4".to_string(),
        4 => "1.3.6.1.6.3.1.1.5.5".to_string(),
        5 => "1.3.6.1.6.3.1.1.5.6".to_string(),
        _ => {
            let enterprise = info.enterprise.to_string();
            let enterprise = enterprise.trim_start_matches('.');
            format!("{enterprise}.0.{}", info.specific_trap)
        }
    });

    let mut trap_oid = v1_oid.unwrap_or_default();
    let mut binds = Vec::new();
    for (oid, val) in pdu.varbinds.clone() {
        let oid_str = oid.to_string();
        let oid_str = oid_str.trim_start_matches('.').to_string();
        if trap_oid.is_empty() && oid_str == SNMP_TRAP_OID {
            if let Value::ObjectIdentifier(inner) = &val {
                let inner = inner.to_string();
                trap_oid = inner.trim_start_matches('.').to_string();
            }
        }
        let (value_type, value) = format_value(&val);
        binds.push(json!({
            "oid": oid_str,
            "type": value_type,
            "value": value,
        }));
    }
    if trap_oid.is_empty() {
        trap_oid = "unknown".to_string();
    }
    let resolved_name = heron_mib::resolve_well_known_oid(&trap_oid).map(str::to_string);
    let severity = severity_for(&trap_oid);
    let varbinds_json = serde_json::to_string(&binds).unwrap_or_else(|_| "[]".to_string());
    let varbinds_json = truncate_on_char_boundary(varbinds_json, 8000);
    Some(DecodedTrap {
        version,
        trap_oid,
        resolved_name,
        severity,
        varbinds_json,
    })
}

/// Trap payloads are unauthenticated network input; slicing at a fixed byte offset can split a
/// multibyte char and panic (which aborts the app), so back off to the nearest char boundary.
fn truncate_on_char_boundary(s: String, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &s[..end])
}

fn severity_for(oid: &str) -> String {
    match oid {
        "1.3.6.1.6.3.1.1.5.3" => "crit",
        "1.3.6.1.6.3.1.1.5.1" | "1.3.6.1.6.3.1.1.5.2" | "1.3.6.1.6.3.1.1.5.5" => "warn",
        "1.3.6.1.6.3.1.1.5.4" => "ok",
        _ => "info",
    }
    .to_string()
}

fn store_trap(engine: &SnmpMonitorEngine, addr: SocketAddr, decoded: DecodedTrap) -> Result<()> {
    let source_ip = addr.ip().to_string();
    let device_id = engine.devices_snapshot().into_iter().find_map(|device| {
        host_of(&device.address)
            .eq_ignore_ascii_case(&source_ip)
            .then_some(device.id)
    });
    engine.traps().insert(
        &source_ip,
        device_id,
        &decoded.version,
        &decoded.trap_oid,
        decoded.resolved_name.as_deref(),
        &decoded.severity,
        &decoded.varbinds_json,
    )?;
    info!(
        source = %source_ip,
        oid = %decoded.trap_oid,
        version = %decoded.version,
        "SNMP trap received"
    );
    engine.changed_notify().notify_waiters();
    Ok(())
}

fn host_of(address: &str) -> &str {
    let address = address.trim();
    if address.matches(':').count() == 1 {
        address.split(':').next().unwrap_or(address)
    } else {
        address
    }
}

#[cfg(test)]
mod truncate_tests {
    use super::truncate_on_char_boundary;

    #[test]
    fn multibyte_payload_at_limit_does_not_panic() {
        let s = format!("a{}", "€".repeat(4000));
        let out = truncate_on_char_boundary(s, 8000);
        assert!(out.ends_with('…'));
        assert!(out.len() <= 8000 + '…'.len_utf8());
    }
}
