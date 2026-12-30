use anyhow::Result;
use chrono::{DateTime, Utc};
use rusqlite::params;
use heron_core::{Device, DeviceStatus};

use crate::db::SqliteConnectionFactory;

pub struct DeviceRepository {
    factory: SqliteConnectionFactory,
}

impl DeviceRepository {
    pub fn new(factory: SqliteConnectionFactory) -> Self {
        Self { factory }
    }

    pub fn list(&self) -> Result<Vec<Device>> {
        let conn = self.factory.open()?;
        let mut stmt = conn.prepare(
            "SELECT id, display_name, address, group_tag, credential_profile_id, enabled,
                    poll_interval_secs, vendor_profile, sys_name, sys_descr, sys_object_id,
                    sys_location, sys_uptime_ticks, status, last_seen_utc, created_utc
             FROM devices ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let status_str: String = row.get(13)?;
            let last_seen_str: Option<String> = row.get(14)?;
            let created_str: String = row.get(15)?;
            Ok(Device {
                id: row.get(0)?,
                display_name: row.get(1)?,
                address: row.get(2)?,
                group_tag: row.get(3)?,
                credential_profile_id: row.get(4)?,
                enabled: row.get::<_, i64>(5)? != 0,
                poll_interval_secs: row.get(6)?,
                vendor_profile: row.get(7)?,
                sys_name: row.get(8)?,
                sys_descr: row.get(9)?,
                sys_object_id: row.get(10)?,
                sys_location: row.get(11)?,
                sys_uptime_ticks: row.get::<_, Option<i64>>(12)?.map(|v| v as u64),
                status: match status_str.as_str() {
                    "ok" => DeviceStatus::Ok,
                    "warn" => DeviceStatus::Warn,
                    "crit" => DeviceStatus::Crit,
                    "down" => DeviceStatus::Down,
                    _ => DeviceStatus::Unknown,
                },
                last_seen_utc: last_seen_str
                    .and_then(|s| DateTime::parse_from_rfc3339(&s).ok())
                    .map(|dt| dt.with_timezone(&Utc)),
                created_utc: DateTime::parse_from_rfc3339(&created_str)
                    .map(|dt| dt.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
            })
        })?;

        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    pub fn insert(
        &self,
        display_name: &str,
        address: &str,
        group_tag: Option<&str>,
        credential_profile_id: Option<i64>,
        poll_interval_secs: i32,
    ) -> Result<Device> {
        let conn = self.factory.open()?;
        let now = Utc::now();
        conn.execute(
            "INSERT INTO devices (display_name, address, group_tag, credential_profile_id, enabled, poll_interval_secs, status, created_utc)
             VALUES (?1, ?2, ?3, ?4, 1, ?5, 'unknown', ?6)",
            params![
                display_name,
                address,
                group_tag,
                credential_profile_id,
                poll_interval_secs.max(5),
                now.to_rfc3339(),
            ],
        )?;
        let id = conn.last_insert_rowid();
        Ok(Device {
            id,
            display_name: display_name.to_string(),
            address: address.to_string(),
            group_tag: group_tag.map(ToString::to_string),
            credential_profile_id,
            enabled: true,
            poll_interval_secs: poll_interval_secs.max(5),
            vendor_profile: None,
            sys_name: None,
            sys_descr: None,
            sys_object_id: None,
            sys_location: None,
            sys_uptime_ticks: None,
            status: DeviceStatus::Unknown,
            last_seen_utc: None,
            created_utc: now,
        })
    }

    pub fn update_poll_metadata(
        &self,
        id: i64,
        status: DeviceStatus,
        vendor_profile: Option<&str>,
        sys_name: Option<&str>,
        sys_descr: Option<&str>,
        sys_object_id: Option<&str>,
        sys_location: Option<&str>,
        sys_uptime_ticks: Option<u64>,
        last_seen_utc: Option<DateTime<Utc>>,
    ) -> Result<()> {
        let conn = self.factory.open()?;
        conn.execute(
            "UPDATE devices
             SET status = ?2,
                 vendor_profile = COALESCE(?3, vendor_profile),
                 sys_name = COALESCE(?4, sys_name),
                 sys_descr = COALESCE(?5, sys_descr),
                 sys_object_id = COALESCE(?6, sys_object_id),
                 sys_location = COALESCE(?7, sys_location),
                 sys_uptime_ticks = COALESCE(?8, sys_uptime_ticks),
                 last_seen_utc = COALESCE(?9, last_seen_utc)
             WHERE id = ?1",
            params![
                id,
                status.as_str(),
                vendor_profile,
                sys_name,
                sys_descr,
                sys_object_id,
                sys_location,
                sys_uptime_ticks.map(|v| v as i64),
                last_seen_utc.map(|dt| dt.to_rfc3339()),
            ],
        )?;
        Ok(())
    }

    pub fn delete(&self, id: i64) -> Result<()> {
        let conn = self.factory.open()?;
        conn.execute("DELETE FROM devices WHERE id = ?1", params![id])?;
        Ok(())
    }
}
