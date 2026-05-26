mod commands;
mod state;

use state::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt::init();

    let mut app_state = AppState::new();

    // Start EventCapture bridge on macOS.
    // If Accessibility permission is not granted at launch, the bridge is skipped —
    // the user must grant permission and restart the app for capture to work.
    #[cfg(target_os = "macos")]
    {
        app_state.capture_started = start_capture_bridge(app_state.capture_forward.clone());
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .manage(app_state)
        .invoke_handler(tauri::generate_handler![
            commands::get_status,
            commands::start_server,
            commands::stop_server,
            commands::start_client,
            commands::stop_client,
            commands::check_permissions,
            commands::get_topology,
            commands::save_topology,
            commands::request_permissions,
        ])
        .run(tauri::generate_context!())
        .expect("error running vel");
}

#[cfg(target_os = "macos")]
fn start_capture_bridge(forward: state::CaptureForward) -> bool {
    if !vel_platform_macos::is_trusted() {
        tracing::warn!("Accessibility permission not granted — input capture disabled");
        return false;
    }

    match vel_platform_macos::EventCapture::start() {
        Ok(capture) => {
            std::thread::spawn(move || {
                while let Some(msg) = capture.recv() {
                    let tx_opt = forward.lock().unwrap().clone();
                    if let Some(tx) = tx_opt
                        && tx.blocking_send(msg).is_err() {
                        // Server stopped; clear the stale sender
                        *forward.lock().unwrap() = None;
                    }
                }
            });
            true
        }
        Err(e) => {
            tracing::error!("EventCapture failed to start: {e}");
            false
        }
    }
}
