//! Updates from inside the app: the commands the window calls, and how Heron restarts.
use std::sync::Arc;
use std::time::Duration;

use heron_storage::BufferedSampleWriter;
use app_update::{Check, Host, Install, Status, Tool, Updater};
use tauri::{AppHandle, Emitter, Manager, State};

struct Heron {
    app: AppHandle,
    writer: Arc<BufferedSampleWriter>,
    runtime: tokio::runtime::Handle,
}

impl Host for Heron {
    fn changed(&self, status: &Status) {
        let _ = self.app.emit("update-status", status);
    }

    /// Stores the samples that are still in memory first.
    fn close(&self) {
        let _ = self.runtime.block_on(async { tokio::time::timeout(Duration::from_secs(3), self.writer.flush()).await });
        self.app.exit(0);
    }
}

pub fn start(app: &AppHandle, writer: Arc<BufferedSampleWriter>, runtime: tokio::runtime::Handle) {
    // The version About and the file details show (tauri.conf.json).
    let version = app.package_info().version.to_string();
    let tool = Tool { id: "heron", name: "Heron", version: Box::leak(version.into_boxed_str()) };
    app.manage(app_update::start(tool, Heron { app: app.clone(), writer, runtime }));
    app_update::clean_up();
}

#[tauri::command]
pub fn update_status(updater: State<Updater>) -> Status {
    updater.status()
}

#[tauri::command]
pub fn update_choose(updater: State<Updater>, check: Check, install: Install) {
    updater.choose(check, install);
}

#[tauri::command]
pub fn update_action(updater: State<Updater>, action: &str) {
    match action {
        "check" => updater.check_now(),
        "install" => updater.install(),
        _ => {}
    }
}
