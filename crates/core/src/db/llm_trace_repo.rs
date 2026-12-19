//! LLM 原文留痕（`session_llm_traces`）的读写。
//!
//! 与 `session_turn_logs` 的时间线解耦：一次 LLM 子调用一行，原始请求/响应
//! 全文保存。仅对单字段施加 5MB 安全上限（防极端膨胀），不是常规截断。

use rusqlite::{params, OptionalExtension};

use crate::db::models::{LlmTraceRecord, LlmTraceSummary};
use crate::db::repository::Database;
use crate::error::Result;

/// 单个 `request_json` / `response_json` 字段的字节安全上限。
const LLM_TRACE_MAX_FIELD_BYTES: usize = 5 * 1024 * 1024;

/// 超过上限时按字符边界截断并打标；返回（截断后的文本，是否截断）。
fn sanitize_field(text: &str) -> (String, bool) {
    if text.len() <= LLM_TRACE_MAX_FIELD_BYTES {
        return (text.to_string(), false);
    }
    // 不能直接按字节切片：中文会落在多字节字符中间导致 panic。
    let mut end = LLM_TRACE_MAX_FIELD_BYTES;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    let mut out = String::with_capacity(end + 16);
    out.push_str(&text[..end]);
    out.push_str("…[truncated]");
    (out, true)
}

impl Database {
    /// 写入（或覆盖）一条 LLM 调用留痕。
    pub fn insert_llm_trace(&self, rec: &LlmTraceRecord) -> Result<()> {
        let (request_json, req_trunc) = sanitize_field(&rec.request_json);
        let (response_json, resp_trunc) = sanitize_field(&rec.response_json);
        let is_truncated = rec.is_truncated || req_trunc || resp_trunc;

        self.conn.execute(
            "INSERT OR REPLACE INTO session_llm_traces (
                id, turn_id, session_id, seq, stage, round, model_id, started_at,
                elapsed_ms, request_tokens, response_tokens, request_json, response_json,
                is_truncated, is_error, error
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
            params![
                rec.id,
                rec.turn_id,
                rec.session_id,
                rec.seq,
                rec.stage,
                rec.round,
                rec.model_id,
                rec.started_at,
                rec.elapsed_ms,
                rec.request_tokens,
                rec.response_tokens,
                request_json,
                response_json,
                is_truncated as i64,
                rec.is_error as i64,
                rec.error,
            ],
        )?;
        Ok(())
    }

    /// 列出某回合的全部调用摘要，按调用序号升序。
    pub fn list_llm_traces(&self, turn_id: &str) -> Result<Vec<LlmTraceSummary>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, turn_id, session_id, seq, stage, round, model_id, started_at,
                    elapsed_ms, request_tokens, response_tokens, is_truncated, is_error, error
             FROM session_llm_traces
             WHERE turn_id = ?1
             ORDER BY seq ASC",
        )?;
        let rows = stmt.query_map(params![turn_id], |row| {
            Ok(LlmTraceSummary {
                id: row.get(0)?,
                turn_id: row.get(1)?,
                session_id: row.get(2)?,
                seq: row.get(3)?,
                stage: row.get(4)?,
                round: row.get(5)?,
                model_id: row.get(6)?,
                started_at: row.get(7)?,
                elapsed_ms: row.get(8)?,
                request_tokens: row.get(9)?,
                response_tokens: row.get(10)?,
                is_truncated: row.get::<_, i64>(11)? != 0,
                is_error: row.get::<_, i64>(12)? != 0,
                error: row.get(13)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// 读取单条调用的完整原文；不存在时返回 `None`。
    pub fn get_llm_trace(&self, id: &str) -> Result<Option<LlmTraceRecord>> {
        let record = self
            .conn
            .query_row(
                "SELECT id, turn_id, session_id, seq, stage, round, model_id, started_at,
                        elapsed_ms, request_tokens, response_tokens, request_json, response_json,
                        is_truncated, is_error, error
                 FROM session_llm_traces WHERE id = ?1",
                params![id],
                |row| {
                    Ok(LlmTraceRecord {
                        id: row.get(0)?,
                        turn_id: row.get(1)?,
                        session_id: row.get(2)?,
                        seq: row.get(3)?,
                        stage: row.get(4)?,
                        round: row.get(5)?,
                        model_id: row.get(6)?,
                        started_at: row.get(7)?,
                        elapsed_ms: row.get(8)?,
                        request_tokens: row.get(9)?,
                        response_tokens: row.get(10)?,
                        request_json: row.get(11)?,
                        response_json: row.get(12)?,
                        is_truncated: row.get::<_, i64>(13)? != 0,
                        is_error: row.get::<_, i64>(14)? != 0,
                        error: row.get(15)?,
                    })
                },
            )
            .optional()?;
        Ok(record)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(id: &str, turn_id: &str, session_id: &str, seq: i64) -> LlmTraceRecord {
        LlmTraceRecord {
            id: id.to_string(),
            turn_id: turn_id.to_string(),
            session_id: session_id.to_string(),
            seq,
            stage: "execute".to_string(),
            round: Some(0),
            model_id: Some("model-a".to_string()),
            started_at: "2026-01-01T00:00:00Z".to_string(),
            elapsed_ms: Some(120),
            request_tokens: Some(88),
            response_tokens: Some(42),
            request_json: r#"{"kind":"tool_round","messages":[{"role":"user","text":"你好"}]}"#
                .to_string(),
            response_json: r#"{"kind":"tool_round","text":"你好！"}"#.to_string(),
            is_truncated: false,
            is_error: false,
            error: None,
        }
    }

    #[test]
    fn round_trip_preserves_raw() {
        let db = Database::new_test().unwrap();
        db.insert_llm_trace(&record("t1", "turn-1", "s1", 1))
            .unwrap();

        let got = db.get_llm_trace("t1").unwrap().expect("must exist");
        assert_eq!(
            got.request_json,
            record("t1", "turn-1", "s1", 1).request_json
        );
        assert_eq!(
            got.response_json,
            record("t1", "turn-1", "s1", 1).response_json
        );
        assert!(!got.is_truncated);
        assert!(got.response_json.contains("你好！"));
    }

    #[test]
    fn oversize_marks_truncated() {
        let db = Database::new_test().unwrap();
        let mut rec = record("big", "turn-1", "s1", 1);
        // 略大于 5MB 的 ASCII，触发安全上限。
        rec.request_json = "a".repeat(LLM_TRACE_MAX_FIELD_BYTES + 1024);
        db.insert_llm_trace(&rec).unwrap();

        let got = db.get_llm_trace("big").unwrap().expect("must exist");
        assert!(got.is_truncated);
        assert!(got.request_json.ends_with("…[truncated]"));
        assert!(got.request_json.len() <= LLM_TRACE_MAX_FIELD_BYTES + "…[truncated]".len());
    }

    #[test]
    fn list_orders_by_seq() {
        let db = Database::new_test().unwrap();
        db.insert_llm_trace(&record("c", "turn-1", "s1", 3))
            .unwrap();
        db.insert_llm_trace(&record("a", "turn-1", "s1", 1))
            .unwrap();
        db.insert_llm_trace(&record("b", "turn-1", "s1", 2))
            .unwrap();

        let list = db.list_llm_traces("turn-1").unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].seq, 1);
        assert_eq!(list[2].seq, 3);
        assert_eq!(list[0].id, "a");
    }

    #[test]
    fn get_unknown_returns_none() {
        let db = Database::new_test().unwrap();
        assert!(db.get_llm_trace("missing").unwrap().is_none());
    }

    #[test]
    fn delete_session_cascades_traces() {
        let db = Database::new_test().unwrap();
        db.insert_llm_trace(&record("t1", "turn-1", "s1", 1))
            .unwrap();
        db.delete_session("s1").unwrap();
        assert!(db.list_llm_traces("turn-1").unwrap().is_empty());
        assert!(db.get_llm_trace("t1").unwrap().is_none());
    }
}
