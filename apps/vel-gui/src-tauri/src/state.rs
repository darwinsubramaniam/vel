use std::sync::{Arc, Mutex};

use serde::Serialize;
use vel_core::{Message, ScreenId, Topology};
use vel_server::PeerRegistry;

#[derive(Debug, Clone, Serialize)]
pub struct PeerInfo {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Serialize)]
pub struct AppStatus {
    pub mode: String,
    pub port: Option<u16>,
    pub server_name: Option<String>,
    pub peers: Vec<PeerInfo>,
    pub permissions_granted: bool,
    /// true when the user has since granted permission but the capture bridge
    /// was not started at launch — the app must be restarted to enable capture.
    pub needs_restart: bool,
}

pub enum DaemonMode {
    Idle,
    Server {
        port: u16,
        peers: PeerRegistry,
        task: tauri::async_runtime::JoinHandle<()>,
    },
    Client {
        server_name: String,
        task: tauri::async_runtime::JoinHandle<()>,
    },
}

/// Shared ref to whichever server's event channel is currently active.
/// The capture bridge thread sends captured events here.
pub type CaptureForward = Arc<Mutex<Option<tokio::sync::mpsc::Sender<Message>>>>;

pub struct AppState {
    pub mode: Mutex<DaemonMode>,
    pub capture_forward: CaptureForward,
    pub topology: Arc<Mutex<Topology>>,
    pub local_id: ScreenId,
    pub local_name: String,
    /// Set to true in lib.rs after EventCapture bridge starts successfully at launch.
    /// If false while permissions_granted is true, the app needs a restart.
    pub capture_started: bool,
}

impl AppState {
    pub fn new() -> Self {
        let local_id = ScreenId::new_v4();
        let local_name = hostname::get()
            .ok()
            .and_then(|h| h.into_string().ok())
            .unwrap_or_else(|| "vel".into());

        let mut topology = Topology::new();
        topology.ensure_screen(local_id, &local_name);

        Self {
            mode: Mutex::new(DaemonMode::Idle),
            capture_forward: Arc::new(Mutex::new(None)),
            topology: Arc::new(Mutex::new(topology)),
            local_id,
            local_name,
            capture_started: false,
        }
    }

    pub fn topology_arc(&self) -> Arc<Mutex<Topology>> {
        Arc::clone(&self.topology)
    }

    pub fn status(&self) -> AppStatus {
        let mode = self.mode.lock().unwrap();
        let permissions_granted = check_permissions();
        let needs_restart = permissions_granted && !self.capture_started;

        match &*mode {
            DaemonMode::Idle => AppStatus {
                mode: "idle".into(),
                port: None,
                server_name: None,
                peers: vec![],
                permissions_granted,
                needs_restart,
            },
            DaemonMode::Server { port, peers, .. } => {
                let peers = peers
                    .lock()
                    .unwrap()
                    .iter()
                    .map(|p| PeerInfo { id: p.id.clone(), name: p.name.clone() })
                    .collect();
                AppStatus {
                    mode: "server".into(),
                    port: Some(*port),
                    server_name: None,
                    peers,
                    permissions_granted,
                    needs_restart,
                }
            }
            DaemonMode::Client { server_name, .. } => AppStatus {
                mode: "client".into(),
                port: None,
                server_name: Some(server_name.clone()),
                peers: vec![],
                permissions_granted,
                needs_restart,
            },
        }
    }
}

fn check_permissions() -> bool {
    #[cfg(target_os = "macos")]
    return vel_platform_macos::is_trusted();
    #[cfg(not(target_os = "macos"))]
    return true;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_state_is_idle() {
        let state = AppState::new();
        assert!(matches!(*state.mode.lock().unwrap(), DaemonMode::Idle));
    }

    #[test]
    fn idle_status_has_correct_fields() {
        let state = AppState::new();
        let status = state.status();
        assert_eq!(status.mode, "idle");
        assert!(status.port.is_none());
        assert!(status.server_name.is_none());
        assert!(status.peers.is_empty());
    }

    #[test]
    fn topology_arc_returns_shared_reference() {
        let state = AppState::new();
        let a = state.topology_arc();
        let b = state.topology_arc();
        assert!(Arc::ptr_eq(&a, &b));
    }

    #[test]
    fn local_id_is_present_in_topology() {
        let state = AppState::new();
        let topo = state.topology.lock().unwrap();
        assert!(topo.screens.contains_key(&state.local_id));
    }

    #[test]
    fn capture_forward_starts_empty() {
        let state = AppState::new();
        assert!(state.capture_forward.lock().unwrap().is_none());
    }

    #[test]
    fn needs_restart_is_false_when_capture_started() {
        let mut state = AppState::new();
        state.capture_started = true;
        let status = state.status();
        assert!(!status.needs_restart);
    }

    #[test]
    fn needs_restart_consistent_with_permissions_and_capture() {
        let state = AppState::new();
        let status = state.status();
        assert_eq!(status.needs_restart, status.permissions_granted && !state.capture_started);
    }

    #[tokio::test]
    async fn status_shows_client_mode() {
        let state = AppState::new();
        let task = tauri::async_runtime::spawn(async {});
        *state.mode.lock().unwrap() = DaemonMode::Client {
            server_name: "my-server".into(),
            task,
        };
        let status = state.status();
        assert_eq!(status.mode, "client");
        assert_eq!(status.server_name.as_deref(), Some("my-server"));
        assert!(status.port.is_none());
        assert!(status.peers.is_empty());
    }

    #[tokio::test]
    async fn status_shows_server_mode_with_peers() {
        let state = AppState::new();
        let peers: PeerRegistry = Arc::new(Mutex::new(vec![
            vel_server::RegisteredPeer { id: "aaa".into(), name: "peer-a".into() },
            vel_server::RegisteredPeer { id: "bbb".into(), name: "peer-b".into() },
        ]));
        let task = tauri::async_runtime::spawn(async {});
        *state.mode.lock().unwrap() = DaemonMode::Server {
            port: 9876,
            peers: Arc::clone(&peers),
            task,
        };
        let status = state.status();
        assert_eq!(status.mode, "server");
        assert_eq!(status.port, Some(9876));
        assert_eq!(status.peers.len(), 2);
        assert!(status.peers.iter().any(|p| p.name == "peer-a"));
        assert!(status.peers.iter().any(|p| p.name == "peer-b"));
    }

    #[test]
    fn peer_info_serializes() {
        let info = PeerInfo { id: "x".into(), name: "n".into() };
        let json = serde_json::to_string(&info).unwrap();
        assert!(json.contains("\"id\":\"x\""));
        assert!(json.contains("\"name\":\"n\""));
    }

    #[test]
    fn app_status_serializes() {
        let status = AppStatus {
            mode: "idle".into(),
            port: None,
            server_name: None,
            peers: vec![],
            permissions_granted: false,
            needs_restart: false,
        };
        let json = serde_json::to_string(&status).unwrap();
        assert!(json.contains("\"mode\":\"idle\""));
    }
}
