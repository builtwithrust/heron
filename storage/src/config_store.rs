use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use parking_lot::RwLock;
use heron_core::AppConfig;

use crate::paths::SqlitePaths;

pub struct JsonAppConfigStore {
    path: PathBuf,
    cache: RwLock<AppConfig>,
}

impl JsonAppConfigStore {
    pub fn new(path: Option<PathBuf>) -> Self {
        let path = path.unwrap_or_else(SqlitePaths::get_app_config_path);
        let initial = Self::read_from(&path).unwrap_or_default();
        Self {
            path,
            cache: RwLock::new(initial),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self) -> AppConfig {
        self.cache.read().clone()
    }

    pub fn save(&self, mut config: AppConfig) -> Result<()> {
        config.clamp_keep_count();
        Self::write_to(&self.path, &config)?;
        *self.cache.write() = config;
        Ok(())
    }

    pub fn read_from(path: &Path) -> Result<AppConfig> {
        let text = fs::read_to_string(path)?;
        let cfg: AppConfig = serde_json::from_str(&text)?;
        Ok(cfg)
    }

    pub fn write_to(path: &Path, config: &AppConfig) -> Result<()> {
        SqlitePaths::ensure_parent(path);
        let json = serde_json::to_string_pretty(config)?;
        fs::write(path, json)?;
        Ok(())
    }
}
