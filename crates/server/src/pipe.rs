use std::future::Future;
use std::io;
use std::sync::Arc;

use interprocess::local_socket::tokio::{Listener as LocalListener, Stream as LocalStream};
use interprocess::local_socket::traits::tokio::Listener as _;
#[cfg(unix)]
use interprocess::local_socket::{ConnectOptions, GenericFilePath, ToFsName};
#[cfg(windows)]
use interprocess::local_socket::{GenericNamespaced, ToNsName};
use interprocess::local_socket::{ListenerOptions, Name};
#[cfg(unix)]
use interprocess::os::unix::local_socket::ListenerOptionsExt;
use tokio::io::{AsyncWrite, AsyncWriteExt, BufReader};
use tokio::task::JoinSet;

use crate::connection::serve_stream;
use crate::dispatch::Server;
use crate::sink::{BroadcastWriter, ChannelWriter};

#[cfg(windows)]
const PIPE_PREFIX: &str = r"\\.\pipe\";
#[cfg(windows)]
const ERROR_ACCESS_DENIED: i32 = 5;

fn endpoint_name(name: &str) -> io::Result<Name<'_>> {
    #[cfg(windows)]
    {
        let short = name.strip_prefix(PIPE_PREFIX).unwrap_or(name);
        short.to_ns_name::<GenericNamespaced>()
    }
    #[cfg(unix)]
    {
        name.to_fs_name::<GenericFilePath>()
    }
    #[cfg(not(any(windows, unix)))]
    {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "local socket transport is not supported on this platform",
        ))
    }
}

pub fn is_already_serving(error: &std::io::Error) -> bool {
    #[cfg(windows)]
    if error.raw_os_error() == Some(ERROR_ACCESS_DENIED) {
        return true;
    }
    error.kind() == io::ErrorKind::AddrInUse
}

pub struct Listener {
    inner: LocalListener,
    endpoint: String,
}

pub fn listen(name: String) -> io::Result<Listener> {
    match create_listener(&name) {
        Ok(inner) => Ok(Listener {
            inner,
            endpoint: name,
        }),
        #[cfg(unix)]
        Err(error) if error.kind() == io::ErrorKind::AddrInUse => {
            if reclaim_stale_socket(&name) {
                let inner = create_listener(&name)?;
                Ok(Listener {
                    inner,
                    endpoint: name,
                })
            } else {
                Err(error)
            }
        }
        Err(error) => Err(error),
    }
}

fn create_listener(name: &str) -> io::Result<LocalListener> {
    let endpoint = endpoint_name(name)?;
    let options = ListenerOptions::new().name(endpoint);
    #[cfg(unix)]
    let options = options.mode(0o600);
    options.create_tokio()
}

#[cfg(unix)]
fn reclaim_stale_socket(name: &str) -> bool {
    let endpoint = match endpoint_name(name) {
        Ok(endpoint) => endpoint,
        Err(_) => return false,
    };
    if ConnectOptions::new().name(endpoint).connect_sync().is_ok() {
        return false;
    }
    match std::fs::remove_file(name) {
        Ok(()) => true,
        Err(error) if error.kind() == io::ErrorKind::NotFound => true,
        Err(error) => {
            log::warn!("failed to remove stale socket {name}: {error}");
            false
        }
    }
}

impl Listener {
    pub async fn serve(self, server: Arc<Server>, hub: Arc<BroadcastWriter>) -> io::Result<()> {
        self.serve_with_shutdown(server, hub, std::future::pending::<()>())
            .await
    }

    pub async fn serve_with_shutdown<F>(
        self,
        server: Arc<Server>,
        hub: Arc<BroadcastWriter>,
        shutdown: F,
    ) -> io::Result<()>
    where
        F: Future<Output = ()>,
    {
        let endpoint = self.endpoint;
        let mut accept_task = tokio::spawn(accept_loop(self.inner, server, hub));
        tokio::pin!(shutdown);
        let result = tokio::select! {
            joined = &mut accept_task => match joined {
                Ok(result) => result,
                Err(error) if error.is_cancelled() => Ok(()),
                Err(error) => Err(io::Error::other(format!("accept task failed: {error}"))),
            },
            _ = &mut shutdown => {
                accept_task.abort();
                let _ = accept_task.await;
                Ok(())
            }
        };
        log::info!("listener on {endpoint} stopped");
        result
    }
}

async fn accept_loop(
    listener: LocalListener,
    server: Arc<Server>,
    hub: Arc<BroadcastWriter>,
) -> io::Result<()> {
    let mut connections = JoinSet::new();
    loop {
        let stream = listener.accept().await?;
        connections.spawn(run_connection(stream, server.clone(), hub.clone()));
        while connections.try_join_next().is_some() {}
    }
}

async fn run_connection(conn: LocalStream, server: Arc<Server>, hub: Arc<BroadcastWriter>) {
    let (writer, mut outbox, mut overflow) = ChannelWriter::new();
    let id = hub.add(writer.clone());

    let (reader, mut write_half) = tokio::io::split(conn);
    {
        let write_loop = async {
            loop {
                tokio::select! {
                    changed = overflow.changed() => {
                        if changed.is_err() || *overflow.borrow() {
                            break;
                        }
                    }
                    line = outbox.recv() => match line {
                        Some(line) => {
                            if write_all(&mut write_half, &line).await.is_err() {
                                break;
                            }
                        }
                        None => break,
                    },
                }
            }
        };
        let serve = serve_stream(server, BufReader::new(reader), writer.clone());
        tokio::pin!(write_loop);
        tokio::pin!(serve);
        tokio::select! {
            _ = &mut serve => {}
            _ = &mut write_loop => {}
        }
    }

    hub.remove(id);
    drop(writer);
}

async fn write_all<W>(write_half: &mut W, line: &str) -> io::Result<()>
where
    W: AsyncWrite + Unpin,
{
    write_half.write_all(line.as_bytes()).await?;
    write_half.write_all(b"\n").await?;
    write_half.flush().await
}
