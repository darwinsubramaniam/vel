use std::time::Duration;

use serde::Deserialize;
use tauri::State;
use vel_client::network::Connection;
use vel_core::{Edge, ScreenId};
use vel_server::network::Server;

use crate::state::{AppState, AppStatus, DaemonMode};

#[tauri::command]
pub fn get_status(state: State<'_, AppState>) -> AppStatus {
    state.status()
}

#[tauri::command]
pub async fn start_server(state: State<'_, AppState>) -> Result<u16, String> {
    {
        let mode = state.mode.lock().unwrap();
        if !matches!(*mode, DaemonMode::Idle) {
            return Err("already running in another mode".into());
        }
    }

    #[cfg(target_os = "macos")]
    let forwarding_flag = vel_platform_macos::forwarding_flag();
    #[cfg(not(target_os = "macos"))]
    let forwarding_flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));

    let server = Server::bind_with_topology(0, std::sync::Arc::clone(&forwarding_flag))
        .await
        .map_err(|e| e.to_string())?;

    let port = server.local_port();
    let peers = server.peer_registry();
    let event_tx = server.event_sender();

    // Wire edge detection: topology + local_id so the CGEventTap knows who is on which edge.
    #[cfg(target_os = "macos")]
    {
        let (screen_w, screen_h) = vel_platform_macos::get_main_display_size();
        vel_platform_macos::set_edge_config(
            screen_w,
            screen_h,
            state.topology_arc(),
            state.local_id,
        );
    }

    // Point the capture bridge at this server's event channel
    *state.capture_forward.lock().unwrap() = Some(event_tx);

    let task = tauri::async_runtime::spawn(async move {
        if let Err(e) = server.run().await {
            tracing::error!("server stopped: {e}");
        }
    });

    *state.mode.lock().unwrap() = DaemonMode::Server { port, peers, task };
    Ok(port)
}

#[tauri::command]
pub async fn stop_server(state: State<'_, AppState>) -> Result<(), String> {
    let prev = {
        let mut mode = state.mode.lock().unwrap();
        std::mem::replace(&mut *mode, DaemonMode::Idle)
    };
    if let DaemonMode::Server { task, .. } = prev {
        task.abort();
    }
    *state.capture_forward.lock().unwrap() = None;
    #[cfg(target_os = "macos")]
    vel_platform_macos::clear_edge_config();
    Ok(())
}

#[tauri::command]
pub async fn start_client(state: State<'_, AppState>) -> Result<String, String> {
    {
        let mode = state.mode.lock().unwrap();
        if !matches!(*mode, DaemonMode::Idle) {
            return Err("already running in another mode".into());
        }
    }

    let screen_id = state.local_id;
    let screen_name = state.local_name.clone();

    let mut conn = Connection::discover(screen_id, &screen_name, Duration::from_secs(10))
        .await
        .map_err(|e| format!("discovery failed: {e}"))?;

    let server_name = conn.server_name.clone();

    let task = tauri::async_runtime::spawn(async move {
        if let Err(e) = conn.run().await {
            tracing::error!("client stopped: {e}");
        }
    });

    *state.mode.lock().unwrap() = DaemonMode::Client {
        server_name: server_name.clone(),
        task,
    };

    Ok(server_name)
}

#[tauri::command]
pub async fn stop_client(state: State<'_, AppState>) -> Result<(), String> {
    let prev = {
        let mut mode = state.mode.lock().unwrap();
        std::mem::replace(&mut *mode, DaemonMode::Idle)
    };
    if let DaemonMode::Client { task, .. } = prev {
        task.abort();
    }
    Ok(())
}

#[tauri::command]
pub fn check_permissions() -> bool {
    #[cfg(target_os = "macos")]
    return vel_platform_macos::is_trusted();
    #[cfg(not(target_os = "macos"))]
    return true;
}

/// Opens System Settings → Accessibility so the user can grant permission.
/// Non-blocking. The frontend should poll `get_status` to detect when access is granted.
#[tauri::command]
pub fn request_permissions() {
    #[cfg(target_os = "macos")]
    vel_platform_macos::request_accessibility();
}

// ── Topology ─────────────────────────────────────────────────────────────────

#[derive(serde::Serialize)]
pub struct ScreenDto {
    pub id: String,
    pub name: String,
    pub left: Option<String>,
    pub right: Option<String>,
    pub top: Option<String>,
    pub bottom: Option<String>,
}

#[derive(serde::Serialize)]
pub struct TopologyDto {
    pub screens: Vec<ScreenDto>,
    pub local_id: String,
}

#[derive(Deserialize)]
pub struct TopologyLinkDto {
    pub from_id: String,
    pub edge: String,
    pub to_id: String,
}

#[tauri::command]
pub fn get_topology(state: State<'_, AppState>) -> TopologyDto {
    // Snapshot current peers before touching topology lock (prevents lock ordering deadlock)
    let peer_snapshot: Vec<(ScreenId, String)> = {
        let mode = state.mode.lock().unwrap();
        if let DaemonMode::Server { peers, .. } = &*mode {
            peers
                .lock()
                .unwrap()
                .iter()
                .filter_map(|p| p.id.parse::<ScreenId>().ok().map(|id| (id, p.name.clone())))
                .collect()
        } else {
            vec![]
        }
    };

    let mut topology = state.topology.lock().unwrap();
    for (id, name) in peer_snapshot {
        topology.ensure_screen(id, &name);
    }

    let screens = topology
        .screens
        .values()
        .map(|s| ScreenDto {
            id: s.id.to_string(),
            name: s.name.clone(),
            left: s.left.map(|id| id.to_string()),
            right: s.right.map(|id| id.to_string()),
            top: s.top.map(|id| id.to_string()),
            bottom: s.bottom.map(|id| id.to_string()),
        })
        .collect();

    TopologyDto { screens, local_id: state.local_id.to_string() }
}

#[tauri::command]
pub fn save_topology(
    state: State<'_, AppState>,
    links: Vec<TopologyLinkDto>,
) -> Result<(), String> {
    let mut parsed = Vec::with_capacity(links.len());
    for link in &links {
        let from: ScreenId = link.from_id.parse().map_err(|_| format!("bad from_id: {}", link.from_id))?;
        let to: ScreenId = link.to_id.parse().map_err(|_| format!("bad to_id: {}", link.to_id))?;
        let edge = match link.edge.as_str() {
            "left" => Edge::Left,
            "right" => Edge::Right,
            "top" => Edge::Top,
            "bottom" => Edge::Bottom,
            other => return Err(format!("unknown edge: {other}")),
        };
        parsed.push((from, edge, to));
    }
    state.topology.lock().unwrap().set_links(&parsed);
    Ok(())
}
