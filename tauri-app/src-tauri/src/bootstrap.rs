use std::sync::Arc;

use anyhow::Result;
use heron_snmp::SnmpMonitorEngine;
use heron_storage::{
    BufferedSampleWriter, CredentialRepository, DeviceRepository, JsonAppConfigStore,
    SampleRepository, SchemaInitializer, SensorRepository, SqliteConnectionFactory, SqlitePaths,
    TrapRepository,
};

pub struct AppServices {
    pub config_store: Arc<JsonAppConfigStore>,
    pub factory: SqliteConnectionFactory,
    pub credentials: Arc<CredentialRepository>,
    pub sensors: Arc<SensorRepository>,
    pub samples: Arc<SampleRepository>,
    pub engine: Arc<SnmpMonitorEngine>,
    pub writer: Arc<BufferedSampleWriter>,
}

pub fn build_services() -> Result<AppServices> {
    let config_store = Arc::new(JsonAppConfigStore::new(None));
    if !config_store.path().exists() {
        config_store.save(heron_core::AppConfig::default())?;
    }
    let config = config_store.load();
    let db_path = config
        .database_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(SqlitePaths::get_default_database_path);

    let factory = SqliteConnectionFactory::new(db_path);
    SchemaInitializer::new(factory.clone()).initialize()?;

    let devices = Arc::new(DeviceRepository::new(factory.clone()));
    let credentials = Arc::new(CredentialRepository::new(factory.clone()));
    let sensors = Arc::new(SensorRepository::new(factory.clone()));
    let samples = Arc::new(SampleRepository::new(factory.clone()));
    let traps = Arc::new(TrapRepository::new(factory.clone()));
    let writer = Arc::new(BufferedSampleWriter::start(
        Arc::clone(&samples),
        Arc::clone(&config_store),
    ));
    let engine = SnmpMonitorEngine::new(
        Arc::clone(&devices),
        Arc::clone(&credentials),
        Arc::clone(&sensors),
        Arc::clone(&writer),
        Arc::clone(&config_store),
        traps,
    );

    Ok(AppServices {
        config_store,
        factory,
        credentials,
        sensors,
        samples,
        engine,
        writer,
    })
}

pub async fn initialize(services: &AppServices) -> Result<()> {
    services.engine.start().await?;
    Ok(())
}
