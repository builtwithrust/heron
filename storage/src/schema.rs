use anyhow::Result;

use crate::db::SqliteConnectionFactory;

pub struct SchemaInitializer {
    factory: SqliteConnectionFactory,
}

impl SchemaInitializer {
    pub fn new(factory: SqliteConnectionFactory) -> Self {
        Self { factory }
    }

    pub fn initialize(&self) -> Result<()> {
        let conn = self.factory.open()?;
        conn.execute_batch(
            r#"
            PRAGMA auto_vacuum=INCREMENTAL;
            PRAGMA journal_mode=WAL;
            PRAGMA synchronous=NORMAL;
            PRAGMA foreign_keys=ON;

            CREATE TABLE IF NOT EXISTS credential_profiles (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL UNIQUE,
                version TEXT NOT NULL,
                port INTEGER NOT NULL DEFAULT 161,
                timeout_ms INTEGER NOT NULL DEFAULT 2000,
                retries INTEGER NOT NULL DEFAULT 2,
                secret_blob BLOB NOT NULL,
                created_utc TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS devices (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                display_name TEXT NOT NULL,
                address TEXT NOT NULL,
                group_tag TEXT NULL,
                credential_profile_id INTEGER NULL,
                enabled INTEGER NOT NULL DEFAULT 1,
                poll_interval_secs INTEGER NOT NULL DEFAULT 30,
                vendor_profile TEXT NULL,
                sys_name TEXT NULL,
                sys_descr TEXT NULL,
                sys_object_id TEXT NULL,
                sys_location TEXT NULL,
                sys_uptime_ticks INTEGER NULL,
                status TEXT NOT NULL DEFAULT 'unknown',
                last_seen_utc TEXT NULL,
                created_utc TEXT NOT NULL,
                FOREIGN KEY(credential_profile_id) REFERENCES credential_profiles(id) ON DELETE SET NULL
            );

            CREATE TABLE IF NOT EXISTS sensors (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                device_id INTEGER NOT NULL,
                name TEXT NOT NULL,
                category TEXT NOT NULL,
                oid TEXT NOT NULL,
                value_kind TEXT NOT NULL,
                unit TEXT NOT NULL DEFAULT '',
                scale_factor REAL NOT NULL DEFAULT 1.0,
                interface_key TEXT NULL,
                enabled INTEGER NOT NULL DEFAULT 1,
                FOREIGN KEY(device_id) REFERENCES devices(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS sensor_samples_raw (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                sensor_id INTEGER NOT NULL,
                timestamp_utc TEXT NOT NULL,
                numeric_value REAL NULL,
                text_value TEXT NULL,
                ok INTEGER NOT NULL DEFAULT 1,
                FOREIGN KEY(sensor_id) REFERENCES sensors(id) ON DELETE CASCADE
            );

            CREATE INDEX IF NOT EXISTS ix_sensor_samples_raw_sensor_time
            ON sensor_samples_raw(sensor_id, timestamp_utc);

            CREATE TABLE IF NOT EXISTS alert_rules (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                scope TEXT NOT NULL,
                device_id INTEGER NULL,
                sensor_id INTEGER NULL,
                condition_json TEXT NOT NULL,
                for_consecutive_polls INTEGER NOT NULL DEFAULT 3,
                cooldown_secs INTEGER NOT NULL DEFAULT 3600,
                severity TEXT NOT NULL DEFAULT 'warn',
                enabled INTEGER NOT NULL DEFAULT 1
            );

            CREATE TABLE IF NOT EXISTS alert_events (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                rule_id INTEGER NULL,
                device_id INTEGER NOT NULL,
                sensor_id INTEGER NULL,
                state TEXT NOT NULL,
                severity TEXT NOT NULL,
                message TEXT NOT NULL,
                opened_utc TEXT NOT NULL,
                acked_utc TEXT NULL,
                resolved_utc TEXT NULL,
                FOREIGN KEY(device_id) REFERENCES devices(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS trap_events (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                received_utc TEXT NOT NULL,
                source_ip TEXT NOT NULL,
                device_id INTEGER NULL,
                snmp_version TEXT NOT NULL,
                trap_oid TEXT NOT NULL,
                resolved_name TEXT NULL,
                severity TEXT NOT NULL DEFAULT 'info',
                varbinds_json TEXT NOT NULL
            );
            "#,
        )?;
        Ok(())
    }
}
