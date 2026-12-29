use std::sync::Arc;

use tauri::{AppHandle, Emitter};
use tokio::sync::broadcast::error::RecvError;

pub use agent_client::daemon::map_client_error;
use agent_client::daemon::{
    default_config_dir, default_data_dir, ensure_daemon, handshake, DaemonLaunch, EventCursor,
};
use agent_client::Client;

pub struct RemoteState {
    pub client: Arc<Client>,
    _runtime: tokio::runtime::Runtime,
}

impl RemoteState {
    pub fn connect_blocking(
        resource_dir: &std::path::Path,
        client_version: &str,
    ) -> Result<Self, String> {
        let launch = DaemonLaunch::from_paths(
            default_data_dir(),
            default_config_dir(),
            resource_dir.to_path_buf(),
        );
        let client_version = client_version.to_string();
        let (runtime, client) = std::thread::spawn(move || -> Result<_, String> {
            let runtime = tokio::runtime::Runtime::new()
                .map_err(|error| format!("failed to create daemon runtime: {error}"))?;
            let client = runtime.block_on(ensure_daemon(&launch, &client_version))?;
            Ok((runtime, client))
        })
        .join()
        .map_err(|_| "daemon connection thread panicked".to_string())??;

        Ok(Self {
            client,
            _runtime: runtime,
        })
    }
}

pub fn spawn_event_pump(app: AppHandle, client: Arc<Client>) {
    tauri::async_runtime::spawn(async move {
        let mut events = client.subscribe();
        let mut cursor = EventCursor::new(client.last_seq());
        match handshake(&client, env!("CARGO_PKG_VERSION"), Some(cursor.last_seq())).await {
            Ok(result) => {
                if result.last_seq > cursor.last_seq() {
                    log::debug!(
                        "event replay requested after seq {} up to {}",
                        cursor.last_seq(),
                        result.last_seq
                    );
                }
            }
            Err(error) => log::error!("initial event replay failed: {error}"),
        }
        loop {
            match events.recv().await {
                Ok(frame) => {
                    if !cursor.accept(frame.seq) {
                        continue;
                    }
                    if let Err(error) = app.emit(&frame.topic, &frame.payload) {
                        log::warn!("emit `{}` failed: {error}", frame.topic);
                    }
                }
                Err(RecvError::Lagged(skipped)) => {
                    log::warn!(
                        "event pump lagged {skipped} frames; replaying after seq {}",
                        cursor.last_seq()
                    );
                    match handshake(&client, env!("CARGO_PKG_VERSION"), Some(cursor.last_seq()))
                        .await
                    {
                        Ok(result) => {
                            if result.last_seq > cursor.last_seq() {
                                log::debug!(
                                    "event replay requested after seq {} up to {}",
                                    cursor.last_seq(),
                                    result.last_seq
                                );
                            }
                        }
                        Err(error) => log::error!("event replay failed: {error}"),
                    }
                }
                Err(RecvError::Closed) => {
                    log::warn!("daemon event stream closed");
                    break;
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent_client::ClientError;
    use agent_protocol::jsonrpc::RpcError;

    #[test]
    fn rpc_error_keeps_message() {
        let error = ClientError::Rpc(RpcError::new(1001, "busy"));
        assert_eq!(map_client_error(error), "busy");
    }
}
