use anyhow::Result;
use rusqlite::params;
use heron_core::{Sensor, SensorValueKind};

use crate::db::SqliteConnectionFactory;

pub struct SensorRepository {
    factory: SqliteConnectionFactory,
}

impl SensorRepository {
    pub fn new(factory: SqliteConnectionFactory) -> Self {
        Self { factory }
    }

    pub fn list_for_device(&self, device_id: i64) -> Result<Vec<Sensor>> {
        let conn = self.factory.open()?;
        let mut stmt = conn.prepare(
            "SELECT id, device_id, name, category, oid, value_kind, unit, scale_factor, enabled
             FROM sensors WHERE device_id = ?1 ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(params![device_id], |row| {
            let kind_str: String = row.get(5)?;
            Ok(Sensor {
                id: row.get(0)?,
                device_id: row.get(1)?,
                name: row.get(2)?,
                category: row.get(3)?,
                oid: row.get(4)?,
                value_kind: parse_kind(&kind_str),
                unit: row.get(6)?,
                scale_factor: row.get(7)?,
                enabled: row.get::<_, i64>(8)? != 0,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn insert(
        &self,
        device_id: i64,
        name: &str,
        category: &str,
        oid: &str,
        value_kind: SensorValueKind,
        unit: &str,
        scale_factor: f64,
        interface_key: Option<&str>,
    ) -> Result<Sensor> {
        let conn = self.factory.open()?;
        conn.execute(
            "INSERT INTO sensors (device_id, name, category, oid, value_kind, unit, scale_factor, interface_key, enabled)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 1)",
            params![
                device_id,
                name,
                category,
                oid,
                kind_to_str(value_kind),
                unit,
                scale_factor,
                interface_key,
            ],
        )?;
        let id = conn.last_insert_rowid();
        Ok(Sensor {
            id,
            device_id,
            name: name.to_string(),
            category: category.to_string(),
            oid: oid.to_string(),
            value_kind,
            unit: unit.to_string(),
            scale_factor,
            enabled: true,
        })
    }

    pub fn delete(&self, id: i64) -> Result<()> {
        let conn = self.factory.open()?;
        conn.execute("DELETE FROM sensors WHERE id = ?1", params![id])?;
        Ok(())
    }
}

fn kind_to_str(k: SensorValueKind) -> &'static str {
    match k {
        SensorValueKind::Gauge => "gauge",
        SensorValueKind::Counter32Rate => "counter32_rate",
        SensorValueKind::Counter64Rate => "counter64_rate",
        SensorValueKind::PercentOfMax => "percent_of_max",
        SensorValueKind::StateEnum => "state_enum",
        SensorValueKind::Timeticks => "timeticks",
        SensorValueKind::StringValue => "string_value",
    }
}

fn parse_kind(s: &str) -> SensorValueKind {
    match s {
        "counter32_rate" => SensorValueKind::Counter32Rate,
        "counter64_rate" => SensorValueKind::Counter64Rate,
        "percent_of_max" => SensorValueKind::PercentOfMax,
        "state_enum" => SensorValueKind::StateEnum,
        "timeticks" => SensorValueKind::Timeticks,
        "string_value" => SensorValueKind::StringValue,
        _ => SensorValueKind::Gauge,
    }
}
