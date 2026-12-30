pub mod client;
mod traps;

pub use traps::TrapListenerStatus;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, Result};
use chrono::{DateTime, Utc};
use parking_lot::RwLock;
use heron_core::{
    compute_octet_rate_bps, detect_reboot, Device, DeviceStatus, DiscoveredInterface, Sensor,
    SensorSample, SensorValueKind, SnmpSystemInfo, SnmpWalkVarbind,
};
use heron_storage::{
    BufferedSampleWriter, CredentialRepository, DeviceRepository, JsonAppConfigStore,
    SensorRepository, TrapRepository,
};
use tokio::sync::{Notify, Semaphore};
use tracing::{info, warn};

#[derive(Debug, Clone)]
pub struct SensorLiveValue {
    pub numeric_value: Option<f64>,
    pub text_value: Option<String>,
    pub ok: bool,
    pub updated_utc: DateTime<Utc>,
}

pub struct SnmpMonitorEngine {
    devices_repo: Arc<DeviceRepository>,
    creds_repo: Arc<CredentialRepository>,
    sensors_repo: Arc<SensorRepository>,
    writer: Arc<BufferedSampleWriter>,
    config_store: Arc<JsonAppConfigStore>,
    traps_repo: Arc<TrapRepository>,
    trap_status: RwLock<TrapListenerStatus>,
    devices: RwLock<Vec<Device>>,
    counter_baselines: RwLock<HashMap<i64, (u64, DateTime<Utc>)>>,
    latest_sensor_values: RwLock<HashMap<i64, SensorLiveValue>>,
    changed: Arc<Notify>,
    semaphore: Arc<Semaphore>,
}

impl SnmpMonitorEngine {
    pub fn new(
        devices_repo: Arc<DeviceRepository>,
        creds_repo: Arc<CredentialRepository>,
        sensors_repo: Arc<SensorRepository>,
        writer: Arc<BufferedSampleWriter>,
        config_store: Arc<JsonAppConfigStore>,
        traps_repo: Arc<TrapRepository>,
    ) -> Arc<Self> {
        let max_concurrent = config_store
            .load()
            .polling
            .max_concurrent_polls
            .clamp(4, 256) as usize;
        Arc::new(Self {
            devices_repo,
            creds_repo,
            sensors_repo,
            writer,
            config_store,
            traps_repo,
            trap_status: RwLock::new(TrapListenerStatus::default()),
            devices: RwLock::new(Vec::new()),
            counter_baselines: RwLock::new(HashMap::new()),
            latest_sensor_values: RwLock::new(HashMap::new()),
            changed: Arc::new(Notify::new()),
            semaphore: Arc::new(Semaphore::new(max_concurrent)),
        })
    }

    pub async fn start(self: &Arc<Self>) -> Result<()> {
        self.creds_repo.ensure_default_profile()?;
        let loaded = self.devices_repo.list()?;
        *self.devices.write() = loaded;
        self.changed.notify_one();

        let engine = Arc::clone(self);
        tokio::spawn(async move {
            engine.poll_loop().await;
        });

        let polling = self.config_store.load().polling;
        let port = if polling.trap_listener_port == 0 {
            1162
        } else {
            polling.trap_listener_port
        };
        {
            let mut status = self.trap_status.write();
            status.enabled = polling.trap_listener_enabled;
            status.port = port;
        }
        if polling.trap_listener_enabled {
            let engine = Arc::clone(self);
            tokio::spawn(async move {
                if let Err(err) = traps::run(engine, port).await {
                    warn!("SNMP trap listener stopped: {err}");
                }
            });
        } else {
            info!("SNMP trap listener is disabled");
        }
        Ok(())
    }

    async fn poll_loop(self: Arc<Self>) {
        let mut ticker = tokio::time::interval(Duration::from_secs(15));
        loop {
            ticker.tick().await;
            let snapshot: Vec<Device> = self
                .devices
                .read()
                .iter()
                .filter(|d| d.enabled)
                .cloned()
                .collect();

            for dev in snapshot {
                let engine = Arc::clone(&self);
                tokio::spawn(async move {
                    if let Err(err) = engine.poll_device_internal(dev.id).await {
                        warn!(device_id = dev.id, error = %err, "SNMP poll failed");
                    }
                });
            }
        }
    }

    pub async fn poll_device_now(&self, device_id: i64) -> Result<SnmpSystemInfo> {
        self.poll_device_internal(device_id).await
    }

    async fn poll_device_internal(&self, device_id: i64) -> Result<SnmpSystemInfo> {
        let _permit = self
            .semaphore
            .acquire()
            .await
            .map_err(|_| anyhow!("poller semaphore closed"))?;

        let device = self
            .devices
            .read()
            .iter()
            .find(|d| d.id == device_id)
            .cloned()
            .ok_or_else(|| anyhow!("device {device_id} not found"))?;

        let prev_uptime = device.sys_uptime_ticks;
        let (profile, secret) = self.resolve_credential(device.credential_profile_id)?;

        match client::fetch_system_info(&device.address, &profile, &secret).await {
            Ok(info_res) => {
                let now = Utc::now();
                let rebooted = detect_reboot(prev_uptime, info_res.sys_uptime_ticks);
                if rebooted {
                    warn!(device = %device.display_name, "Device reboot detected via sysUpTime reset");
                }

                let _ = self.devices_repo.update_poll_metadata(
                    device.id,
                    DeviceStatus::Ok,
                    Some(&info_res.vendor_profile),
                    info_res.sys_name.as_deref(),
                    info_res.sys_descr.as_deref(),
                    info_res.sys_object_id.as_deref(),
                    info_res.sys_location.as_deref(),
                    info_res.sys_uptime_ticks,
                    Some(now),
                );
                if let Some(d) = self.devices.write().iter_mut().find(|d| d.id == device.id) {
                    d.status = DeviceStatus::Ok;
                    d.vendor_profile = Some(info_res.vendor_profile.clone());
                    d.sys_name = info_res.sys_name.clone();
                    d.sys_descr = info_res.sys_descr.clone();
                    d.sys_object_id = info_res.sys_object_id.clone();
                    d.sys_location = info_res.sys_location.clone();
                    d.sys_uptime_ticks = info_res.sys_uptime_ticks;
                    d.last_seen_utc = Some(now);
                }

                // Poll all enabled sensors for this device in batched GETs
                if let Ok(sensors) = self.sensors_repo.list_for_device(device.id) {
                    let enabled_sensors: Vec<Sensor> =
                        sensors.into_iter().filter(|s| s.enabled).collect();
                    if !enabled_sensors.is_empty() {
                        let oids: Vec<String> =
                            enabled_sensors.iter().map(|s| s.oid.clone()).collect();
                        if let Ok(values) =
                            client::get_oids_batched(&device.address, &profile, &secret, &oids)
                                .await
                        {
                            self.process_sensor_values(&enabled_sensors, &values, now, rebooted);
                        }
                    }
                }

                info!(
                    device = %device.display_name,
                    vendor = %info_res.vendor_profile,
                    rtt_ms = info_res.rtt_ms,
                    "SNMP poll ok"
                );
                self.changed.notify_one();
                Ok(info_res)
            }
            Err(err) => {
                let _ = self.devices_repo.update_poll_metadata(
                    device.id,
                    DeviceStatus::Down,
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                );
                if let Some(d) = self.devices.write().iter_mut().find(|d| d.id == device.id) {
                    d.status = DeviceStatus::Down;
                }
                self.changed.notify_one();
                Err(err)
            }
        }
    }

    fn process_sensor_values(
        &self,
        sensors: &[Sensor],
        values: &HashMap<String, (Option<u64>, Option<f64>, String)>,
        now: DateTime<Utc>,
        rebooted: bool,
    ) {
        let persist = self.config_store.load().polling.persist_history;
        let mut baselines = self.counter_baselines.write();
        let mut latest = self.latest_sensor_values.write();

        for s in sensors {
            let key = s.oid.trim_start_matches('.');
            let Some((raw_u64, raw_f64, text)) = values.get(key) else {
                continue;
            };

            let numeric = match s.value_kind {
                SensorValueKind::Counter64Rate | SensorValueKind::Counter32Rate => {
                    let is_64 = matches!(s.value_kind, SensorValueKind::Counter64Rate);
                    if let Some(curr) = raw_u64 {
                        let prev = baselines.insert(s.id, (*curr, now));
                        if let Some((prev_val, prev_ts)) = prev {
                            let elapsed = (now - prev_ts).num_milliseconds() as f64 / 1000.0;
                            compute_octet_rate_bps(prev_val, *curr, elapsed, is_64, rebooted, None)
                                .map(|bps| (bps / 1_000_000.0) * s.scale_factor) // Mbps
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                }
                _ => raw_f64.map(|v| v * s.scale_factor),
            };

            latest.insert(
                s.id,
                SensorLiveValue {
                    numeric_value: numeric,
                    text_value: Some(text.clone()),
                    ok: true,
                    updated_utc: now,
                },
            );

            if persist {
                self.writer.enqueue(SensorSample {
                    sensor_id: s.id,
                    timestamp_utc: now,
                    numeric_value: numeric,
                    text_value: Some(text.clone()),
                    ok: true,
                });
            }
        }
    }

    pub async fn discover_device_interfaces(
        &self,
        device_id: i64,
    ) -> Result<Vec<DiscoveredInterface>> {
        let device = self
            .devices
            .read()
            .iter()
            .find(|d| d.id == device_id)
            .cloned()
            .ok_or_else(|| anyhow!("device {device_id} not found"))?;
        let (profile, secret) = self.resolve_credential(device.credential_profile_id)?;
        client::discover_interfaces(&device.address, &profile, &secret).await
    }

    pub fn add_interface_sensors(
        &self,
        device_id: i64,
        interfaces: &[DiscoveredInterface],
    ) -> Result<usize> {
        let mut created = 0;
        for iface in interfaces {
            let (in_oid, out_oid, kind) = if iface.use_64bit {
                (
                    format!("1.3.6.1.2.1.31.1.1.1.6.{}", iface.if_index),
                    format!("1.3.6.1.2.1.31.1.1.1.10.{}", iface.if_index),
                    SensorValueKind::Counter64Rate,
                )
            } else {
                (
                    format!("1.3.6.1.2.1.2.2.1.10.{}", iface.if_index),
                    format!("1.3.6.1.2.1.2.2.1.16.{}", iface.if_index),
                    SensorValueKind::Counter32Rate,
                )
            };

            self.sensors_repo.insert(
                device_id,
                &format!("{} — Rx", iface.name),
                "Interface",
                &in_oid,
                kind,
                "Mbps",
                1.0,
                Some(&iface.name),
            )?;
            self.sensors_repo.insert(
                device_id,
                &format!("{} — Tx", iface.name),
                "Interface",
                &out_oid,
                kind,
                "Mbps",
                1.0,
                Some(&iface.name),
            )?;
            created += 2;
        }
        self.changed.notify_one();
        Ok(created)
    }

    pub fn latest_sensor_value(&self, sensor_id: i64) -> Option<SensorLiveValue> {
        self.latest_sensor_values.read().get(&sensor_id).cloned()
    }

    pub async fn test_connection(
        &self,
        address: &str,
        credential_profile_id: Option<i64>,
    ) -> Result<SnmpSystemInfo> {
        let (profile, secret) = self.resolve_credential(credential_profile_id)?;
        client::fetch_system_info(address, &profile, &secret).await
    }

    pub async fn walk_device(
        &self,
        address: &str,
        credential_profile_id: Option<i64>,
        base_oid: &str,
        max_results: usize,
    ) -> Result<Vec<SnmpWalkVarbind>> {
        let (profile, secret) = self.resolve_credential(credential_profile_id)?;
        client::walk_subtree(address, &profile, &secret, base_oid, max_results).await
    }

    fn resolve_credential(
        &self,
        credential_profile_id: Option<i64>,
    ) -> Result<(heron_core::CredentialProfile, heron_core::CredentialSecret)> {
        if let Some(id) = credential_profile_id {
            if let Some(pair) = self.creds_repo.get_decrypted(id)? {
                return Ok(pair);
            }
        }
        let all = self.creds_repo.list()?;
        let first = all
            .first()
            .ok_or_else(|| anyhow!("No SNMP credential profiles configured"))?;
        self.creds_repo
            .get_decrypted(first.id)?
            .ok_or_else(|| anyhow!("Failed to decrypt default credential profile"))
    }

    pub fn changed_notify(&self) -> Arc<Notify> {
        Arc::clone(&self.changed)
    }

    pub(crate) fn trap_status_mut(&self) -> parking_lot::RwLockWriteGuard<'_, TrapListenerStatus> {
        self.trap_status.write()
    }

    pub(crate) fn credentials(&self) -> &CredentialRepository {
        &self.creds_repo
    }

    pub(crate) fn traps(&self) -> &TrapRepository {
        &self.traps_repo
    }

    pub fn trap_listener_status(&self) -> TrapListenerStatus {
        self.trap_status.read().clone()
    }

    pub fn recent_traps(&self, limit: i64) -> Result<Vec<heron_storage::StoredTrap>> {
        self.traps_repo.recent(limit)
    }

    pub fn devices_snapshot(&self) -> Vec<Device> {
        self.devices.read().clone()
    }

    pub fn add_device(
        &self,
        display_name: &str,
        address: &str,
        group_tag: Option<&str>,
        credential_profile_id: Option<i64>,
    ) -> Result<Device> {
        let interval = self.config_store.load().polling.default_interval_secs;
        let name = if display_name.trim().is_empty() {
            address.trim()
        } else {
            display_name.trim()
        };
        let dev = self.devices_repo.insert(
            name,
            address.trim(),
            group_tag,
            credential_profile_id,
            interval,
        )?;
        self.devices.write().push(dev.clone());
        self.changed.notify_one();
        Ok(dev)
    }

    pub fn remove_device(&self, id: i64) -> Result<()> {
        self.devices_repo.delete(id)?;
        self.devices.write().retain(|d| d.id != id);
        self.changed.notify_one();
        Ok(())
    }
}
