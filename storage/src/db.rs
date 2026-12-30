use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Result;
use rusqlite::Connection;

use crate::paths::SqlitePaths;

#[derive(Debug, Clone)]
pub struct SqliteConnectionFactory {
    database_path: PathBuf,
}

impl SqliteConnectionFactory {
    pub fn new(database_path: PathBuf) -> Self {
        SqlitePaths::ensure_parent(&database_path);
        Self { database_path }
    }

    pub fn database_path(&self) -> &Path {
        &self.database_path
    }

    pub fn open(&self) -> Result<Connection> {
        let conn = Connection::open(&self.database_path)?;
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        Ok(conn)
    }
}
