mod bootstrap;
mod commands;
mod state;
mod updates;

use std::sync::Arc;
use std::time::Duration;

use state::AppState;
use tauri::Emitter;

const DASHBOARD_DIRTY_EVENT: &str = "dashboard-dirty";
const DASHBOARD_DIRTY_COALESCE: Duration = Duration::from_millis(180);

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Before the database opens: after an update the old version may still be closing.
    app_update::finish_update();
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_target(false)
        .init();

    let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
    let rt_handle = runtime.handle().clone();
    let services = runtime
        .block_on(async {
            let services = bootstrap::build_services()?;
            bootstrap::initialize(&services).await?;
            Ok::<_, anyhow::Error>(services)
        })
        .expect("startup failed");
    let services = Arc::new(services);
    let engine = Arc::clone(&services.engine);
    let writer = Arc::clone(&services.writer);

    tauri::Builder::default()
        .manage(AppState {
            services,
            _runtime: runtime,
        })
        .setup(move |app| {
            updates::start(app.handle(), writer, rt_handle.clone());
            let app_handle = app.handle().clone();
            rt_handle.spawn(async move {
                bridge_dashboard_dirty(engine, app_handle).await;
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_dashboard,
            commands::add_device,
            commands::delete_device,
            commands::list_credentials,
            commands::add_credential,
            commands::delete_credential,
            commands::test_snmp_connection,
            commands::poll_device_now,
            commands::snmp_walk,
            commands::discover_device_interfaces,
            commands::add_interface_sensors,
            commands::get_device_sensors,
            commands::get_sensor_history,
            commands::list_traps,
            commands::set_trap_listener,
            commands::set_ui_theme,
            commands::open_url,
            commands::app_info,
            updates::update_status,
            updates::update_choose,
            updates::update_action,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

async fn bridge_dashboard_dirty(
    engine: Arc<heron_snmp::SnmpMonitorEngine>,
    app: tauri::AppHandle,
) {
    let notify = engine.changed_notify();
    loop {
        notify.notified().await;
        let deadline = tokio::time::Instant::now() + DASHBOARD_DIRTY_COALESCE;
        loop {
            let remain = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remain.is_zero() {
                break;
            }
            tokio::select! {
                biased;
                _ = notify.notified() => {}
                _ = tokio::time::sleep(remain) => break,
            }
        }
        if let Err(err) = app.emit(DASHBOARD_DIRTY_EVENT, ()) {
            tracing::warn!(error = %err, "failed to emit {DASHBOARD_DIRTY_EVENT}");
        }
    }
}
