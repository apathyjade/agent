//! 事件历史与多连接扇出的契约测试。

use std::sync::{Arc, Mutex};

use agent_core::events::EventSink;
use agent_protocol::jsonrpc::EventFrame;
use agent_server::sink::{BroadcastWriter, LineWriter, ProtocolEventSink};
use serde_json::json;

/// 把写完的行收集到内存，便于断言。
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
fn since_returns_only_newer_frames() {
    let sink = ProtocolEventSink::new(Arc::new(MemoryWriter::default()), 10);
    for i in 1..=3 {
        sink.emit("t", None, None, json!({ "i": i }));
    }

    let frames = sink.since(1);
    assert_eq!(
        frames.iter().map(|f: &EventFrame| f.seq).collect::<Vec<_>>(),
        vec![2, 3]
    );
    assert_eq!(sink.last_seq(), 3);
}

#[test]
fn history_evicts_oldest_beyond_capacity() {
    let sink = ProtocolEventSink::new(Arc::new(MemoryWriter::default()), 2);
    for i in 1..=4 {
        sink.emit("t", None, None, json!({ "i": i }));
    }

    assert_eq!(
        sink.since(0)
            .iter()
            .map(|f| f.seq)
            .collect::<Vec<_>>(),
        vec![3, 4]
    );
    assert_eq!(sink.last_seq(), 4);
}

#[test]
fn broadcast_reaches_every_subscriber_and_survives_removal() {
    let hub = BroadcastWriter::new();
    let a = MemoryWriter::default();
    let b = MemoryWriter::default();
    let id_a = hub.add(Arc::new(a.clone()));
    hub.add(Arc::new(b.clone()));

    hub.write_line("x".into());
    assert_eq!(a.lines(), vec!["x"]);
    assert_eq!(b.lines(), vec!["x"]);

    hub.remove(id_a);
    hub.write_line("y".into());
    assert_eq!(a.lines(), vec!["x"]);
    assert_eq!(b.lines(), vec!["x", "y"]);
    assert_eq!(hub.len(), 1);
}
