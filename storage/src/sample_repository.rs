use anyhow::Result;
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection};
use heron_core::SensorSample;

use crate::db::SqliteConnectionFactory;

pub struct SampleRepository {
    factory: SqliteConnectionFactory,
}

impl SampleRepository {
    pub fn new(factory: SqliteConnectionFactory) -> Self {
        Self { factory }
    }

    pub fn factory(&self) -> &SqliteConnectionFactory {
        &self.factory
    }

    pub fn insert_many_on(conn: &mut Connection, samples: &[SensorSample]) -> Result<()> {
        let tx = conn.transaction()?;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT INTO sensor_samples_raw (sensor_id, timestamp_utc, numeric_value, text_value, ok)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for s in samples {
                stmt.execute(params![
                    s.sensor_id,
                    s.timestamp_utc.to_rfc3339(),
                    s.numeric_value,
                    s.text_value,
                    if s.ok { 1 } else { 0 },
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn get_range(
        &self,
        sensor_id: i64,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        max_points: usize,
    ) -> Result<Vec<SensorSample>> {
        let conn = self.factory.open()?;
        let mut stmt = conn.prepare(
            "SELECT sensor_id, timestamp_utc, numeric_value, text_value, ok
             FROM sensor_samples_raw
             WHERE sensor_id = ?1 AND timestamp_utc >= ?2 AND timestamp_utc <= ?3
             ORDER BY timestamp_utc ASC",
        )?;
        let rows = stmt.query_map(
            params![sensor_id, from.to_rfc3339(), to.to_rfc3339()],
            |row| {
                let ts: String = row.get(1)?;
                Ok(SensorSample {
                    sensor_id: row.get(0)?,
                    timestamp_utc: DateTime::parse_from_rfc3339(&ts)
                        .map(|dt| dt.with_timezone(&Utc))
                        .unwrap_or_else(|_| Utc::now()),
                    numeric_value: row.get(2)?,
                    text_value: row.get(3)?,
                    ok: row.get::<_, i64>(4)? != 0,
                })
            },
        )?;
        let mut all = Vec::new();
        for r in rows {
            all.push(r?);
        }
        if max_points > 0 && all.len() > max_points {
            let step = (all.len() as f64 / max_points as f64).ceil() as usize;
            all = all.into_iter().step_by(step.max(1)).collect();
        }
        Ok(all)
    }

    pub fn prune_older_than_on(conn: &mut Connection, cutoff: DateTime<Utc>) -> Result<usize> {
        let deleted = conn.execute(
            "DELETE FROM sensor_samples_raw WHERE timestamp_utc < ?1",
            params![cutoff.to_rfc3339()],
        )?;
        Ok(deleted)
    }
}
