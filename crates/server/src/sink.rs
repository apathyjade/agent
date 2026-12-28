use std::collections::VecDeque;
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use tokio::sync::{mpsc, watch};

use agent_core::events::EventSink;
use agent_protocol::jsonrpc::{self, EventFrame, Message};

pub trait LineWriter: Send + Sync {
    fn write_line(&self, line: String);
}

pub struct StdoutLineWriter {
    out: Mutex<std::io::Stdout>,
}

impl StdoutLineWriter {
    pub fn shared() -> Arc<dyn LineWriter> {
        Arc::new(Self {
            out: Mutex::new(std::io::stdout()),
        })
    }
}

impl LineWriter for StdoutLineWriter {
    fn write_line(&self, line: String) {
        let mut out = self
            .out
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    }
}

pub const HISTORY_CAPACITY: usize = 2000;

pub const OUTBOX_CAPACITY: usize = 1024;

pub struct ProtocolEventSink {
    out: Arc<dyn LineWriter>,
    seq: AtomicU64,
    capacity: usize,
    history: Mutex<VecDeque<EventFrame>>,
}

impl ProtocolEventSink {
    pub fn new(out: Arc<dyn LineWriter>, capacity: usize) -> Self {
        Self {
            out,
            seq: AtomicU64::new(0),
            capacity,
            history: Mutex::new(VecDeque::new()),
        }
    }

    pub fn since(&self, seq: u64) -> Vec<EventFrame> {
        let history = self
            .history
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        history
            .iter()
            .filter(|frame| frame.seq > seq)
            .cloned()
            .collect()
    }

    pub fn last_seq(&self) -> u64 {
        self.seq.load(Ordering::Relaxed)
    }
}

impl EventSink for ProtocolEventSink {
    fn emit(
        &self,
        topic: &str,
        session_id: Option<&str>,
        turn_id: Option<&str>,
        payload: serde_json::Value,
    ) {
        let frame = {
            let mut history = self
                .history
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let seq = self.seq.fetch_add(1, Ordering::Relaxed) + 1;
            let frame = EventFrame {
                topic: topic.to_string(),
                seq,
                session_id: session_id.map(str::to_string),
                turn_id: turn_id.map(str::to_string),
                payload,
            };
            if self.capacity > 0 {
                while history.len() >= self.capacity {
                    history.pop_front();
                }
                history.push_back(frame.clone());
            }
            frame
        };
        self.out.write_line(jsonrpc::encode(&Message::Event(frame)));
    }
}

pub struct BroadcastWriter {
    next_id: AtomicU64,
    subscribers: Mutex<Vec<(u64, Arc<dyn LineWriter>)>>,
}

impl BroadcastWriter {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            next_id: AtomicU64::new(0),
            subscribers: Mutex::new(Vec::new()),
        })
    }

    pub fn add(&self, writer: Arc<dyn LineWriter>) -> u64 {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        self.subscribers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push((id, writer));
        id
    }

    pub fn remove(&self, id: u64) {
        self.subscribers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .retain(|(existing, _)| *existing != id);
    }

    pub fn len(&self) -> usize {
        self.subscribers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl LineWriter for BroadcastWriter {
    fn write_line(&self, line: String) {
        let targets: Vec<Arc<dyn LineWriter>> = self
            .subscribers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .iter()
            .map(|(_, writer)| writer.clone())
            .collect();
        for writer in targets {
            writer.write_line(line.clone());
        }
    }
}

pub struct ChannelWriter {
    tx: mpsc::Sender<String>,
    overflow: watch::Sender<bool>,
    overflowed: AtomicBool,
}

impl ChannelWriter {
    pub fn new() -> (Arc<Self>, mpsc::Receiver<String>, watch::Receiver<bool>) {
        let (tx, rx) = mpsc::channel(OUTBOX_CAPACITY);
        let (overflow_tx, overflow_rx) = watch::channel(false);
        (
            Arc::new(Self {
                tx,
                overflow: overflow_tx,
                overflowed: AtomicBool::new(false),
            }),
            rx,
            overflow_rx,
        )
    }

    pub fn overflowed(&self) -> bool {
        self.overflowed.load(Ordering::SeqCst)
    }
}

impl LineWriter for ChannelWriter {
    fn write_line(&self, line: String) {
        match self.tx.try_send(line) {
            Ok(()) => {}
            Err(mpsc::error::TrySendError::Full(_)) => {
                if !self.overflowed.swap(true, Ordering::SeqCst) {
                    log::warn!(
                        "connection outbox full ({OUTBOX_CAPACITY} lines); disconnecting slow client"
                    );
                    let _ = self.overflow.send(true);
                }
            }
            Err(mpsc::error::TrySendError::Closed(_)) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Default)]
    struct MemoryWriter {
        lines: Arc<Mutex<Vec<String>>>,
    }

    impl MemoryWriter {
        fn lines(&self) -> Vec<String> {
            self.lines
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clone()
        }
    }

    impl LineWriter for MemoryWriter {
        fn write_line(&self, line: String) {
            self.lines
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .push(line);
        }
    }

    #[test]
    fn bounded_outbox_flags_slow_client_without_blocking_others() {
        let hub = BroadcastWriter::new();
        let (slow, _slow_rx, overflow) = ChannelWriter::new();
        let slow_id = hub.add(slow.clone());
        let fast = MemoryWriter::default();
        hub.add(Arc::new(fast.clone()));

        for i in 0..=OUTBOX_CAPACITY {
            hub.write_line(format!("line-{i}"));
        }

        assert!(slow.overflowed());
        assert!(overflow.has_changed().unwrap_or(false));
        assert_eq!(fast.lines().len(), OUTBOX_CAPACITY + 1);

        hub.remove(slow_id);
        hub.write_line("after-remove".into());
        let lines = fast.lines();
        assert_eq!(lines.len(), OUTBOX_CAPACITY + 2);
        assert_eq!(lines.last().map(String::as_str), Some("after-remove"));
    }
}
