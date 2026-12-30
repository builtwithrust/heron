use heron_core::{
    CredentialSecret, SnmpSystemInfo, SnmpV3AuthProto, SnmpV3PrivProto, SnmpV3SecurityLevel,
    SnmpVersion, SnmpWalkVarbind,
};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::state::AppState;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceDto {
    pub id: i64,
    pub display_name: String,
    pub address: String,
    pub group_tag: String,
    pub credential_profile_id: Option<i64>,
    pub enabled: bool,
    pub poll_interval_secs: i32,
    pub vendor_profile: String,
    pub sys_name: Option<String>,
    pub sys_location: Option<String>,
    pub uptime_text: String,
    pub status: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CredentialDto {
    pub id: i64,
    pub name: String,
    pub version: String,
    pub port: u16,
    pub timeout_ms: i32,
    pub retries: i32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DashboardDto {
    pub product: String,
    pub database_path: String,
    pub ui_theme: String,
    pub trap_listener_enabled: bool,
    pub trap_listener_port: u16,
    pub trap_listener_bound: bool,
    pub trap_listener_error: Option<String>,
    pub devices: Vec<DeviceDto>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddDeviceRequest {
    pub display_name: String,
    pub address: String,
    pub group_tag: Option<String>,
    pub credential_profile_id: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddCredentialRequest {
    pub name: String,
    pub version: String,
    pub port: Option<u16>,
    pub timeout_ms: Option<i32>,
    pub retries: Option<i32>,
    pub community: Option<String>,
    pub username: Option<String>,
    pub security_level: Option<SnmpV3SecurityLevel>,
    pub auth_proto: Option<SnmpV3AuthProto>,
    pub auth_pass: Option<String>,
    pub priv_proto: Option<SnmpV3PrivProto>,
    pub priv_pass: Option<String>,
    pub context_name: Option<String>,
}

#[tauri::command]
pub fn get_dashboard(state: State<'_, AppState>) -> Result<DashboardDto, String> {
    let cfg = state.services.config_store.load();
    let devices = state
        .services
        .engine
        .devices_snapshot()
        .into_iter()
        .map(|d| DeviceDto {
            id: d.id,
            display_name: d.display_name,
            address: d.address,
            group_tag: d.group_tag.unwrap_or_else(|| "Ungrouped".to_string()),
            credential_profile_id: d.credential_profile_id,
            enabled: d.enabled,
            poll_interval_secs: d.poll_interval_secs,
            vendor_profile: d.vendor_profile.unwrap_or_else(|| "Generic SNMP".to_string()),
            sys_name: d.sys_name,
            sys_location: d.sys_location,
            uptime_text: d
                .sys_uptime_ticks
                .map(heron_snmp::client::format_timeticks)
                .unwrap_or_else(|| "—".to_string()),
            status: d.status.as_str().to_string(),
        })
        .collect();
    let trap_status = state.services.engine.trap_listener_status();

    Ok(DashboardDto {
        product: heron_storage::SqlitePaths::DISPLAY_NAME.to_string(),
        database_path: state
            .services
            .factory
            .database_path()
            .display()
            .to_string(),
        ui_theme: cfg.ui_theme.as_str().to_string(),
        trap_listener_enabled: trap_status.enabled,
        trap_listener_port: trap_status.port,
        trap_listener_bound: trap_status.bound,
        trap_listener_error: trap_status.error,
        devices,
    })
}

#[tauri::command]
pub fn add_device(state: State<'_, AppState>, req: AddDeviceRequest) -> Result<i64, String> {
    let dev = state
        .services
        .engine
        .add_device(
            &req.display_name,
            &req.address,
            req.group_tag.as_deref(),
            req.credential_profile_id,
        )
        .map_err(|e| e.to_string())?;
    Ok(dev.id)
}

#[tauri::command]
pub fn delete_device(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    state
        .services
        .engine
        .remove_device(id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_credentials(state: State<'_, AppState>) -> Result<Vec<CredentialDto>, String> {
    let list = state
        .services
        .credentials
        .list()
        .map_err(|e| e.to_string())?;
    Ok(list
        .into_iter()
        .map(|c| CredentialDto {
            id: c.id,
            name: c.name,
            version: c.version.as_str().to_string(),
            port: c.port,
            timeout_ms: c.timeout_ms,
            retries: c.retries,
        })
        .collect())
}

#[tauri::command]
pub fn add_credential(
    state: State<'_, AppState>,
    req: AddCredentialRequest,
) -> Result<i64, String> {
    let version = SnmpVersion::parse(&req.version);
    let secret = match version {
        SnmpVersion::V1 | SnmpVersion::V2c => CredentialSecret::Community {
            community: req.community.unwrap_or_else(|| "public".to_string()),
        },
        SnmpVersion::V3 => CredentialSecret::V3 {
            username: req.username.unwrap_or_default(),
            security_level: req.security_level.unwrap_or_default(),
            auth_proto: req.auth_proto,
            auth_pass: req.auth_pass,
            priv_proto: req.priv_proto,
            priv_pass: req.priv_pass,
            context_name: req.context_name,
        },
    };
    let created = state
        .services
        .credentials
        .insert(
            &req.name,
            version,
            req.port.unwrap_or(161),
            req.timeout_ms.unwrap_or(2000),
            req.retries.unwrap_or(1),
            &secret,
        )
        .map_err(|e| e.to_string())?;
    Ok(created.id)
}

#[tauri::command]
pub fn delete_credential(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    state
        .services
        .credentials
        .delete(id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn test_snmp_connection(
    state: State<'_, AppState>,
    address: String,
    credential_profile_id: Option<i64>,
) -> Result<SnmpSystemInfo, String> {
    state
        .services
        .engine
        .test_connection(&address, credential_profile_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn poll_device_now(
    state: State<'_, AppState>,
    device_id: i64,
) -> Result<SnmpSystemInfo, String> {
    state
        .services
        .engine
        .poll_device_now(device_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn snmp_walk(
    state: State<'_, AppState>,
    address: String,
    credential_profile_id: Option<i64>,
    base_oid: String,
    max_results: Option<usize>,
) -> Result<Vec<SnmpWalkVarbind>, String> {
    state
        .services
        .engine
        .walk_device(
            &address,
            credential_profile_id,
            &base_oid,
            max_results.unwrap_or(100),
        )
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_ui_theme(state: State<'_, AppState>, ui_theme: String) -> Result<String, String> {
    let mut cfg = state.services.config_store.load();
    cfg.ui_theme = heron_core::UiTheme::parse(&ui_theme);
    state
        .services
        .config_store
        .save(cfg.clone())
        .map_err(|e| e.to_string())?;
    Ok(cfg.ui_theme.as_str().to_string())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfoDto {
    pub name: String,
    pub version: String,
    pub author: &'static str,
    pub repository: &'static str,
}

/// What can be opened from About. Nothing else leaves the program from there.
pub const AUTHOR: &str = env!("CARGO_PKG_AUTHORS");
pub const AUTHOR_LINK: &str = concat!("mailto:", env!("CARGO_PKG_AUTHORS"));
pub const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

/// For About in the title bar: name and version from the build (tauri.conf.json), author and GitHub from Cargo.toml, so they never drift.
#[tauri::command]
pub fn app_info(app: tauri::AppHandle) -> AppInfoDto {
    let info = app.package_info();
    AppInfoDto {
        name: info.name.clone(),
        version: info.version.to_string(),
        author: AUTHOR,
        repository: REPOSITORY,
    }
}

/// Hard allowlist: avoids turning a compromised webview into an open-redirect / handler abuse.
fn may_open(url: &str) -> bool {
    [AUTHOR_LINK, REPOSITORY].contains(&url)
}

#[tauri::command]
pub fn open_url(url: String) -> Result<(), String> {
    let url = url.trim();
    if !may_open(url) {
        return Err("URL is not on the allowlist.".into());
    }
    open::that(url).map_err(|e| format!("Could not open URL: {e}"))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrapDto {
    pub id: i64,
    pub received_utc: String,
    pub source_ip: String,
    pub device_name: Option<String>,
    pub snmp_version: String,
    pub trap_oid: String,
    pub resolved_name: Option<String>,
    pub severity: String,
    pub varbinds_json: String,
}

#[tauri::command]
pub fn list_traps(state: State<'_, AppState>) -> Result<Vec<TrapDto>, String> {
    state
        .services
        .engine
        .recent_traps(200)
        .map(|rows| {
            rows.into_iter()
                .map(|row| TrapDto {
                    id: row.id,
                    received_utc: row.received_utc,
                    source_ip: row.source_ip,
                    device_name: row.device_name,
                    snmp_version: row.snmp_version,
                    trap_oid: row.trap_oid,
                    resolved_name: row.resolved_name,
                    severity: row.severity,
                    varbinds_json: row.varbinds_json,
                })
                .collect()
        })
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_trap_listener(
    state: State<'_, AppState>,
    enabled: bool,
    port: u16,
) -> Result<(), String> {
    if port == 0 {
        return Err("Trap listener port must be between 1 and 65535".to_string());
    }
    let mut cfg = state.services.config_store.load();
    cfg.polling.trap_listener_enabled = enabled;
    cfg.polling.trap_listener_port = port;
    state
        .services
        .config_store
        .save(cfg)
        .map_err(|e| e.to_string())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SensorDto {
    pub id: i64,
    pub device_id: i64,
    pub name: String,
    pub category: String,
    pub oid: String,
    pub unit: String,
    pub enabled: bool,
    pub numeric_value: Option<f64>,
    pub text_value: Option<String>,
    pub ok: bool,
}

#[tauri::command]
pub async fn discover_device_interfaces(
    state: State<'_, AppState>,
    device_id: i64,
) -> Result<Vec<heron_core::DiscoveredInterface>, String> {
    state
        .services
        .engine
        .discover_device_interfaces(device_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn add_interface_sensors(
    state: State<'_, AppState>,
    device_id: i64,
    interfaces: Vec<heron_core::DiscoveredInterface>,
) -> Result<usize, String> {
    state
        .services
        .engine
        .add_interface_sensors(device_id, &interfaces)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_device_sensors(
    state: State<'_, AppState>,
    device_id: i64,
) -> Result<Vec<SensorDto>, String> {
    let sensors = state
        .services
        .sensors
        .list_for_device(device_id)
        .map_err(|e| e.to_string())?;
    Ok(sensors
        .into_iter()
        .map(|s| {
            let live = state.services.engine.latest_sensor_value(s.id);
            SensorDto {
                id: s.id,
                device_id: s.device_id,
                name: s.name,
                category: s.category,
                oid: s.oid,
                unit: s.unit,
                enabled: s.enabled,
                numeric_value: live.as_ref().and_then(|l| l.numeric_value),
                text_value: live.as_ref().and_then(|l| l.text_value.clone()),
                ok: live.as_ref().map(|l| l.ok).unwrap_or(true),
            }
        })
        .collect())
}

#[tauri::command]
pub fn get_sensor_history(
    state: State<'_, AppState>,
    sensor_id: i64,
    range_minutes: i32,
) -> Result<Vec<[f64; 2]>, String> {
    let now = chrono::Utc::now();
    let from = now - chrono::Duration::minutes(range_minutes.max(1) as i64);
    let samples = state
        .services
        .samples
        .get_range(sensor_id, from, now, 240)
        .map_err(|e| e.to_string())?;
    Ok(samples
        .into_iter()
        .filter_map(|s| {
            s.numeric_value
                .map(|v| [s.timestamp_utc.timestamp() as f64, v])
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn about_names_the_author_and_the_repository() {
        assert_eq!(AUTHOR, "builtwithrust@gmail.com");
        assert_eq!(REPOSITORY, "https://github.com/builtwithrust/heron");
    }

    #[test]
    fn only_the_links_of_about_leave_the_program() {
        assert!(may_open("mailto:builtwithrust@gmail.com") && may_open(REPOSITORY));
        assert!(!may_open("https://example.com/") && !may_open("file:///C:/Windows/") && !may_open(""));
    }
}
