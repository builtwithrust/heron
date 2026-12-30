use anyhow::Result;
use chrono::Utc;
use rusqlite::params;

use crate::db::SqliteConnectionFactory;

#[derive(Debug, Clone)]
pub struct StoredTrap {
    pub id: i64,
    pub received_utc: String,
    pub source_ip: String,
    pub device_id: Option<i64>,
    pub device_name: Option<String>,
    pub snmp_version: String,
    pub trap_oid: String,
    pub resolved_name: Option<String>,
    pub severity: String,
    pub varbinds_json: String,
}

pub struct TrapRepository {
    factory: SqliteConnectionFactory,
}

impl TrapRepository {
    pub fn new(factory: SqliteConnectionFactory) -> Self {
        Self { factory }
    }

    pub fn insert(
        &self,
        source_ip: &str,
        device_id: Option<i64>,
        snmp_version: &str,
        trap_oid: &str,
        resolved_name: Option<&str>,
        severity: &str,
        varbinds_json: &str,
    ) -> Result<i64> {
        let conn = self.factory.open()?;
        conn.execute(
            "INSERT INTO trap_events
                (received_utc, source_ip, device_id, snmp_version, trap_oid, resolved_name, severity, varbinds_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                Utc::now().to_rfc3339(),
                source_ip,
                device_id,
                snmp_version,
                trap_oid,
                resolved_name,
                severity,
                varbinds_json,
            ],
        )?;
        let id = conn.last_insert_rowid();
        conn.execute(
            "DELETE FROM trap_events
             WHERE id NOT IN (SELECT id FROM trap_events ORDER BY id DESC LIMIT 2000)",
            [],
        )?;
        Ok(id)
    }

    pub fn recent(&self, limit: i64) -> Result<Vec<StoredTrap>> {
        let limit = limit.clamp(1, 500);
        let conn = self.factory.open()?;
        let mut stmt = conn.prepare(
            "SELECT t.id, t.received_utc, t.source_ip, t.device_id, d.display_name,
                    t.snmp_version, t.trap_oid, t.resolved_name, t.severity, t.varbinds_json
             FROM trap_events t
             LEFT JOIN devices d ON d.id = t.device_id
             ORDER BY t.id DESC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit], |row| {
            Ok(StoredTrap {
                id: row.get(0)?,
                received_utc: row.get(1)?,
                source_ip: row.get(2)?,
                device_id: row.get(3)?,
                device_name: row.get(4)?,
                snmp_version: row.get(5)?,
                trap_oid: row.get(6)?,
                resolved_name: row.get(7)?,
                severity: row.get(8)?,
                varbinds_json: row.get(9)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }
}
