use std::sync::Arc;
use std::time::Duration;

use chrono::{Duration as ChronoDuration, Utc};
use rusqlite::Connection;
use heron_core::SensorSample;
use tokio::sync::{mpsc, oneshot};
use tracing::{error, warn};

use crate::config_store::JsonAppConfigStore;
use crate::sample_repository::SampleRepository;

const BATCH_SIZE: usize = 500;
const FLUSH_INTERVAL: Duration = Duration::from_secs(2);
const QUEUE_CAPACITY: usize = 8_192;

pub struct BufferedSampleWriter {
    tx: mpsc::Sender<WriterMsg>,
}

enum WriterMsg {
    Sample(SensorSample),
    Flush(oneshot::Sender<()>),
}

impl BufferedSampleWriter {
    pub fn start(
        repository: Arc<SampleRepository>,
        config_store: Arc<JsonAppConfigStore>,
    ) -> Self {
        let (tx, rx) = mpsc::channel(QUEUE_CAPACITY);
        tokio::spawn(process_loop(repository, config_store, rx));
        Self { tx }
    }

    pub fn enqueue(&self, sample: SensorSample) {
        if let Err(err) = self.tx.try_send(WriterMsg::Sample(sample)) {
            warn!(error = %err, "sensor sample queue full; dropping sample");
        }
    }

    /// Returns once everything queued so far is in the database.
    pub async fn flush(&self) {
        let (done, stored) = oneshot::channel();
        if self.tx.send(WriterMsg::Flush(done)).await.is_ok() {
            let _ = stored.await;
        }
    }
}

async fn process_loop(
    repository: Arc<SampleRepository>,
    config_store: Arc<JsonAppConfigStore>,
    mut rx: mpsc::Receiver<WriterMsg>,
) {
    let mut batch = Vec::with_capacity(BATCH_SIZE);
    let mut flush_deadline = tokio::time::Instant::now() + FLUSH_INTERVAL;
    let mut last_prune = tokio::time::Instant::now() - Duration::from_secs(3600);
    let mut writer_conn: Option<Connection> = None;

    loop {
        tokio::select! {
            biased;
            msg = rx.recv() => {
                match msg {
                    Some(WriterMsg::Flush(done)) => {
                        flush_batch(&repository, &mut writer_conn, &mut batch).await;
                        let _ = done.send(());
                    }
                    Some(WriterMsg::Sample(sample)) => {
                        batch.push(sample);
                        if batch.len() >= BATCH_SIZE {
                            flush_batch(&repository, &mut writer_conn, &mut batch).await;
                            maybe_prune(&repository, &mut writer_conn, &config_store, &mut last_prune).await;
                            flush_deadline = tokio::time::Instant::now() + FLUSH_INTERVAL;
                        }
                    }
                    None => {
                        flush_batch(&repository, &mut writer_conn, &mut batch).await;
                        break;
                    }
                }
            }
            _ = tokio::time::sleep_until(flush_deadline) => {
                flush_batch(&repository, &mut writer_conn, &mut batch).await;
                maybe_prune(&repository, &mut writer_conn, &config_store, &mut last_prune).await;
                flush_deadline = tokio::time::Instant::now() + FLUSH_INTERVAL;
            }
        }
    }
}

async fn flush_batch(
    repository: &Arc<SampleRepository>,
    writer_conn: &mut Option<Connection>,
    batch: &mut Vec<SensorSample>,
) {
    if batch.is_empty() {
        return;
    }
    let to_write = std::mem::take(batch);
    let factory = repository.factory().clone();
    let existing = writer_conn.take();
    let res = tokio::task::spawn_blocking(move || {
        let mut conn = match existing {
            Some(c) => c,
            None => factory.open()?,
        };
        SampleRepository::insert_many_on(&mut conn, &to_write)?;
        Ok::<Connection, anyhow::Error>(conn)
    })
    .await;

    match res {
        Ok(Ok(conn)) => *writer_conn = Some(conn),
        Ok(Err(err)) => error!(error = %err, "Failed to persist sensor samples"),
        Err(err) => error!(error = %err, "Writer task join error"),
    }
}

async fn maybe_prune(
    repository: &Arc<SampleRepository>,
    writer_conn: &mut Option<Connection>,
    config_store: &Arc<JsonAppConfigStore>,
    last_prune: &mut tokio::time::Instant,
) {
    if last_prune.elapsed() < Duration::from_secs(3600) {
        return;
    }
    let days = config_store.load().polling.raw_retention_days;
    if days <= 0 {
        return;
    }
    *last_prune = tokio::time::Instant::now();
    let cutoff = Utc::now() - ChronoDuration::days(days as i64);
    let factory = repository.factory().clone();
    let existing = writer_conn.take();
    let res = tokio::task::spawn_blocking(move || {
        let mut conn = match existing {
            Some(c) => c,
            None => factory.open()?,
        };
        SampleRepository::prune_older_than_on(&mut conn, cutoff)?;
        Ok::<Connection, anyhow::Error>(conn)
    })
    .await;

    if let Ok(Ok(conn)) = res {
        *writer_conn = Some(conn);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SchemaInitializer, SqliteConnectionFactory};

    /// The updater closes the tool right after this: nothing may still be in memory.
    #[tokio::test]
    async fn flush_stores_what_is_queued() {
        let dir = std::env::temp_dir().join(format!("heron-test-flush-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let factory = SqliteConnectionFactory::new(dir.join("test.db"));
        SchemaInitializer::new(factory.clone()).initialize().unwrap();
        factory
            .open()
            .unwrap()
            .execute_batch(
                "INSERT INTO devices (id, display_name, address, created_utc) VALUES (1, 'd', '192.0.2.1', '');
                 INSERT INTO sensors (id, device_id, name, category, oid, value_kind) VALUES (1, 1, 's', 'c', '1.3', 'gauge');",
            )
            .unwrap();
        let writer = BufferedSampleWriter::start(
            Arc::new(SampleRepository::new(factory.clone())),
            Arc::new(JsonAppConfigStore::new(Some(dir.join("test.json")))),
        );

        writer.enqueue(SensorSample { sensor_id: 1, timestamp_utc: Utc::now(), numeric_value: Some(1.0), text_value: None, ok: true });
        writer.flush().await;

        let stored: i64 = factory.open().unwrap().query_row("SELECT COUNT(*) FROM sensor_samples_raw", [], |r| r.get(0)).unwrap();
        assert_eq!(stored, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
