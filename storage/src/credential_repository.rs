use anyhow::Result;
use chrono::{DateTime, Utc};
use rusqlite::{params, OptionalExtension};
use heron_core::{CredentialProfile, CredentialSecret, SnmpVersion};

use crate::db::SqliteConnectionFactory;
use crate::secrets::{decrypt_secret, encrypt_secret};

pub struct CredentialRepository {
    factory: SqliteConnectionFactory,
}

impl CredentialRepository {
    pub fn new(factory: SqliteConnectionFactory) -> Self {
        Self { factory }
    }

    pub fn list(&self) -> Result<Vec<CredentialProfile>> {
        let conn = self.factory.open()?;
        let mut stmt = conn.prepare(
            "SELECT id, name, version, port, timeout_ms, retries, secret_blob, created_utc
             FROM credential_profiles ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let ver: String = row.get(2)?;
            let created: String = row.get(7)?;
            Ok(CredentialProfile {
                id: row.get(0)?,
                name: row.get(1)?,
                version: SnmpVersion::parse(&ver),
                port: row.get::<_, i64>(3)? as u16,
                timeout_ms: row.get(4)?,
                retries: row.get(5)?,
                secret_blob: row.get(6)?,
                created_utc: DateTime::parse_from_rfc3339(&created)
                    .map(|dt| dt.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
            })
        })?;

        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn get(&self, id: i64) -> Result<Option<CredentialProfile>> {
        let conn = self.factory.open()?;
        let row = conn
            .query_row(
                "SELECT id, name, version, port, timeout_ms, retries, secret_blob, created_utc
                 FROM credential_profiles WHERE id = ?1",
                params![id],
                |row| {
                    let ver: String = row.get(2)?;
                    let created: String = row.get(7)?;
                    Ok(CredentialProfile {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        version: SnmpVersion::parse(&ver),
                        port: row.get::<_, i64>(3)? as u16,
                        timeout_ms: row.get(4)?,
                        retries: row.get(5)?,
                        secret_blob: row.get(6)?,
                        created_utc: DateTime::parse_from_rfc3339(&created)
                            .map(|dt| dt.with_timezone(&Utc))
                            .unwrap_or_else(|_| Utc::now()),
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    pub fn get_decrypted(&self, id: i64) -> Result<Option<(CredentialProfile, CredentialSecret)>> {
        let Some(profile) = self.get(id)? else {
            return Ok(None);
        };
        let secret = decrypt_secret(&profile.secret_blob)?;
        Ok(Some((profile, secret)))
    }

    pub fn insert(
        &self,
        name: &str,
        version: SnmpVersion,
        port: u16,
        timeout_ms: i32,
        retries: i32,
        secret: &CredentialSecret,
    ) -> Result<CredentialProfile> {
        let blob = encrypt_secret(secret)?;
        let now = Utc::now();
        let conn = self.factory.open()?;
        conn.execute(
            "INSERT INTO credential_profiles (name, version, port, timeout_ms, retries, secret_blob, created_utc)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                name.trim(),
                version.as_str(),
                port as i64,
                timeout_ms.max(250),
                retries.clamp(0, 5),
                blob,
                now.to_rfc3339(),
            ],
        )?;
        let id = conn.last_insert_rowid();
        Ok(CredentialProfile {
            id,
            name: name.trim().to_string(),
            version,
            port,
            timeout_ms: timeout_ms.max(250),
            retries: retries.clamp(0, 5),
            secret_blob: blob,
            created_utc: now,
        })
    }

    pub fn delete(&self, id: i64) -> Result<()> {
        let conn = self.factory.open()?;
        conn.execute("DELETE FROM credential_profiles WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Ensures a default SNMPv2c `public` profile exists on a brand-new database.
    pub fn ensure_default_profile(&self) -> Result<()> {
        if self.list()?.is_empty() {
            self.insert(
                "Default SNMPv2c (public)",
                SnmpVersion::V2c,
                161,
                2000,
                1,
                &CredentialSecret::Community {
                    community: "public".to_string(),
                },
            )?;
        }
        Ok(())
    }
}
