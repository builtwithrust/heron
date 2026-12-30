use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum UiTheme {
    #[default]
    Dark,
    Light,
    System,
}

impl UiTheme {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
            Self::System => "system",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "light" => Self::Light,
            "system" => Self::System,
            _ => Self::Dark,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum BackupFrequency {
    #[default]
    Off,
    Daily,
    Weekly,
}

impl BackupFrequency {
    pub fn display(&self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Daily => "Daily",
            Self::Weekly => "Weekly",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PollingSettings {
    pub default_interval_secs: i32,
    pub default_timeout_ms: i32,
    pub default_retries: i32,
    pub max_concurrent_polls: i32,
    pub persist_history: bool,
    pub raw_retention_days: i32,
    pub rollup_5m_retention_days: i32,
    pub rollup_1h_retention_days: i32,
    pub trap_listener_enabled: bool,
    pub trap_listener_port: u16,
}

impl Default for PollingSettings {
    fn default() -> Self {
        Self {
            default_interval_secs: 30,
            default_timeout_ms: 2000,
            default_retries: 2,
            max_concurrent_polls: 48,
            persist_history: true,
            raw_retention_days: 7,
            rollup_5m_retention_days: 60,
            rollup_1h_retention_days: 365,
            trap_listener_enabled: true,
            trap_listener_port: 1162,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub database_path: Option<String>,
    pub backup_folder: Option<String>,
    pub backup_frequency: BackupFrequency,
    pub backup_keep_count: i32,
    pub last_backup_utc: Option<DateTime<Utc>>,
    pub ui_theme: UiTheme,
    pub minimize_to_tray: bool,
    pub polling: PollingSettings,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            database_path: None,
            backup_folder: None,
            backup_frequency: BackupFrequency::Off,
            backup_keep_count: 7,
            last_backup_utc: None,
            ui_theme: UiTheme::Dark,
            minimize_to_tray: true,
            polling: PollingSettings::default(),
        }
    }
}

impl AppConfig {
    pub fn clamp_keep_count(&mut self) {
        self.backup_keep_count = self.backup_keep_count.clamp(1, 365);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum DeviceStatus {
    #[default]
    Unknown,
    Ok,
    Warn,
    Crit,
    Down,
}

impl DeviceStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Ok => "ok",
            Self::Warn => "warn",
            Self::Crit => "crit",
            Self::Down => "down",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SnmpVersion {
    V1,
    #[default]
    V2c,
    V3,
}

impl SnmpVersion {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::V1 => "v1",
            Self::V2c => "v2c",
            Self::V3 => "v3",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "v1" | "1" => Self::V1,
            "v3" | "3" => Self::V3,
            _ => Self::V2c,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SnmpV3SecurityLevel {
    NoAuthNoPriv,
    AuthNoPriv,
    #[default]
    AuthPriv,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SnmpV3AuthProto {
    Md5,
    Sha1,
    #[default]
    Sha256,
    Sha512,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SnmpV3PrivProto {
    Des,
    #[default]
    Aes128,
    Aes192,
    Aes256,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CredentialSecret {
    Community {
        community: String,
    },
    V3 {
        username: String,
        security_level: SnmpV3SecurityLevel,
        auth_proto: Option<SnmpV3AuthProto>,
        auth_pass: Option<String>,
        priv_proto: Option<SnmpV3PrivProto>,
        priv_pass: Option<String>,
        context_name: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnmpSystemInfo {
    pub sys_name: Option<String>,
    pub sys_descr: Option<String>,
    pub sys_object_id: Option<String>,
    pub sys_location: Option<String>,
    pub sys_uptime_ticks: Option<u64>,
    pub vendor_profile: String,
    pub rtt_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnmpWalkVarbind {
    pub oid: String,
    pub symbolic_name: Option<String>,
    pub value_type: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredInterface {
    pub if_index: u32,
    pub name: String,
    pub descr: String,
    pub oper_status: String,
    pub speed_mbps: u64,
    pub use_64bit: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CredentialProfile {
    pub id: i64,
    pub name: String,
    pub version: SnmpVersion,
    pub port: u16,
    pub timeout_ms: i32,
    pub retries: i32,
    /// Encrypted (DPAPI) or placeholder secret payload; never exposed in plaintext DTOs.
    pub secret_blob: Vec<u8>,
    pub created_utc: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Device {
    pub id: i64,
    pub display_name: String,
    pub address: String,
    pub group_tag: Option<String>,
    pub credential_profile_id: Option<i64>,
    pub enabled: bool,
    pub poll_interval_secs: i32,
    pub vendor_profile: Option<String>,
    pub sys_name: Option<String>,
    pub sys_descr: Option<String>,
    pub sys_object_id: Option<String>,
    pub sys_location: Option<String>,
    pub sys_uptime_ticks: Option<u64>,
    pub status: DeviceStatus,
    pub last_seen_utc: Option<DateTime<Utc>>,
    pub created_utc: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SensorValueKind {
    Gauge,
    Counter32Rate,
    Counter64Rate,
    PercentOfMax,
    StateEnum,
    Timeticks,
    StringValue,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Sensor {
    pub id: i64,
    pub device_id: i64,
    pub name: String,
    pub category: String,
    pub oid: String,
    pub value_kind: SensorValueKind,
    pub unit: String,
    pub scale_factor: f64,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SensorSample {
    pub sensor_id: i64,
    pub timestamp_utc: DateTime<Utc>,
    pub numeric_value: Option<f64>,
    pub text_value: Option<String>,
    pub ok: bool,
}
