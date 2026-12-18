use serde_json::{Value, json};
use std::{collections::BTreeSet, path::PathBuf, sync::Mutex, time::Duration};
use tokio::{net::UnixDatagram, sync::broadcast, task::JoinHandle};

const SOCKET_NAME: &str = "job-updates.sock";

fn socket_path(store_path: &std::path::Path) -> PathBuf {
    store_path.join(SOCKET_NAME)
}

pub(super) fn announce(store_path: &std::path::Path, id: &str) {
    let Ok(sender) = std::os::unix::net::UnixDatagram::unbound() else {
        return;
    };
    let _ = sender.set_nonblocking(true);
    let _ = sender.send_to(id.as_bytes(), socket_path(store_path));
}

pub struct AgentJobUpdates {
    notifications: broadcast::Sender<Value>,
    listener: Mutex<Option<JoinHandle<()>>>,
}

impl AgentJobUpdates {
    pub fn new() -> Self {
        let (notifications, _) = broadcast::channel(64);
        Self {
            notifications,
            listener: Mutex::new(None),
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Value> {
        self.notifications.subscribe()
    }

    pub fn start(&self) {
        let Ok(mut listener) = self.listener.lock() else {
            return;
        };
        if listener.is_some() {
            return;
        }
        let path = match super::storage::Store::open() {
            Ok(store) => socket_path(store.path()),
            Err(error) => {
                eprintln!("omamail: agent job updates unavailable: {error}");
                return;
            }
        };
        let _ = std::fs::remove_file(&path);
        let socket = match UnixDatagram::bind(&path) {
            Ok(socket) => socket,
            Err(error) => {
                eprintln!("omamail: agent job updates could not bind {}: {error}", path.display());
                return;
            }
        };
        *listener = Some(tokio::spawn(relay_updates(
            socket,
            path,
            self.notifications.clone(),
        )));
    }

    pub fn shutdown(&self) {
        if let Ok(mut listener) = self.listener.lock()
            && let Some(task) = listener.take()
        {
            task.abort();
        }
    }
}

impl Default for AgentJobUpdates {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for AgentJobUpdates {
    fn drop(&mut self) {
        self.shutdown();
    }
}

async fn relay_updates(socket: UnixDatagram, path: PathBuf, notifications: broadcast::Sender<Value>) {
    let mut datagram = [0u8; 128];
    loop {
        let mut ids = BTreeSet::new();
        match socket.recv(&mut datagram).await {
            Ok(length) => collect_id(&datagram[..length], &mut ids),
            Err(error) => {
                eprintln!("omamail: agent job updates stopped on {}: {error}", path.display());
                return;
            }
        }
        let settle = tokio::time::sleep(Duration::from_millis(50));
        tokio::pin!(settle);
        loop {
            tokio::select! {
                _ = &mut settle => break,
                received = socket.recv(&mut datagram) => match received {
                    Ok(length) => collect_id(&datagram[..length], &mut ids),
                    Err(_) => break,
                },
            }
        }
        if !ids.is_empty() {
            let _ = notifications.send(json!({
                "jsonrpc":"2.0","method":"agent.jobsChanged","params":{"ids":ids.into_iter().collect::<Vec<_>>()}
            }));
        }
    }
}

fn collect_id(bytes: &[u8], ids: &mut BTreeSet<String>) {
    if let Ok(id) = std::str::from_utf8(bytes)
        && super::storage::check_id(id).is_ok()
    {
        ids.insert(id.to_owned());
    }
}
