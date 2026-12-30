use rusqlite::{params, params_from_iter, OptionalExtension};
use serde_json::{Map, Value};

use crate::db::models::{McpAuditLogFilter, McpAuditLogRecord, McpTrustedServer};
use crate::db::repository::Database;
use crate::error::Result;

const AUDIT_SUMMARY_MAX_CHARS: usize = 500;

fn mask_secret(value: &str) -> String {
    let chars: Vec<char> = value.chars().collect();
    if chars.len() <= 4 {
        return "***".to_string();
    }
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("***{tail}")
}

fn key_is_secret(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    [
        "password",
        "passwd",
        "pwd",
        "secret",
        "token",
        "api_key",
        "apikey",
        "authorization",
        "cookie",
        "credential",
        "private_key",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

fn key_is_hard_secret(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    ["password", "passwd", "pwd", "secret"]
        .iter()
        .any(|needle| lower.contains(needle))
}

fn redact_scalar(value: &Value, hard: bool) -> Value {
    match value {
        Value::String(text) => {
            if hard {
                Value::String("***".to_string())
            } else {
                Value::String(mask_secret(text))
            }
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => Value::String("***".to_string()),
        Value::Array(items) => {
            Value::Array(items.iter().map(|item| redact_scalar(item, hard)).collect())
        }
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), redact_scalar(v, hard)))
                .collect(),
        ),
    }
}

fn redact_value(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut out = Map::new();
            for (key, child) in map {
                if key_is_secret(key) {
                    out.insert(key.clone(), redact_scalar(child, key_is_hard_secret(key)));
                } else {
                    out.insert(key.clone(), redact_value(child));
                }
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(redact_value).collect()),
        other => other.clone(),
    }
}

pub fn redact_arguments_snapshot(arguments: &Value) -> String {
    let redacted = redact_value(arguments);
    serde_json::to_string(&redacted).unwrap_or_else(|_| "{}".to_string())
}

pub fn summarize_tool_result(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let head = crate::util::truncate_chars(text, max_chars);
    format!("{head}...")
}

impl Database {
    pub fn insert_mcp_audit_log(&self, record: &McpAuditLogRecord) -> Result<()> {
        let arguments_snapshot = record.arguments_snapshot.as_deref().map(|raw| {
            match serde_json::from_str::<Value>(raw) {
                Ok(value) => redact_arguments_snapshot(&value),
                Err(_) => raw.to_string(),
            }
        });
        let result_summary = record
            .result_summary
            .as_deref()
            .map(|raw| summarize_tool_result(raw, AUDIT_SUMMARY_MAX_CHARS));
        self.conn.execute(
            "INSERT OR REPLACE INTO mcp_audit_log (
                id, server_id, server_name, tool_name, arguments_snapshot, result_summary,
                duration_ms, success, error_message, confirmation_mode, user_confirmed,
                conversation_id, agent_iteration, created_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                record.id,
                record.server_id,
                record.server_name,
                record.tool_name,
                arguments_snapshot,
                result_summary,
                record.duration_ms,
                record.success as i64,
                record.error_message,
                record.confirmation_mode,
                record.user_confirmed as i64,
                record.conversation_id,
                record.agent_iteration,
                record.created_at,
            ],
        )?;
        Ok(())
    }

    pub fn list_mcp_audit_logs(
        &self,
        filter: &McpAuditLogFilter,
    ) -> Result<Vec<McpAuditLogRecord>> {
        let mut sql = String::from(
            "SELECT id, server_id, server_name, tool_name, arguments_snapshot, result_summary,
                    duration_ms, success, error_message, confirmation_mode, user_confirmed,
                    conversation_id, agent_iteration, created_at
             FROM mcp_audit_log",
        );
        let mut clauses: Vec<String> = Vec::new();
        let mut values: Vec<rusqlite::types::Value> = Vec::new();
        if let Some(server_id) = &filter.server_id {
            clauses.push(format!("server_id = ?{}", values.len() + 1));
            values.push(rusqlite::types::Value::Text(server_id.clone()));
        }
        if let Some(tool_name) = &filter.tool_name {
            clauses.push(format!("tool_name LIKE ?{}", values.len() + 1));
            values.push(rusqlite::types::Value::Text(format!("%{tool_name}%")));
        }
        if let Some(conversation_id) = &filter.conversation_id {
            clauses.push(format!("conversation_id = ?{}", values.len() + 1));
            values.push(rusqlite::types::Value::Text(conversation_id.clone()));
        }
        if let Some(since) = &filter.since {
            clauses.push(format!("created_at >= ?{}", values.len() + 1));
            values.push(rusqlite::types::Value::Text(since.clone()));
        }
        if let Some(until) = &filter.until {
            clauses.push(format!("created_at <= ?{}", values.len() + 1));
            values.push(rusqlite::types::Value::Text(until.clone()));
        }
        if !clauses.is_empty() {
            sql.push_str(" WHERE ");
            sql.push_str(&clauses.join(" AND "));
        }
        let limit = filter.limit.unwrap_or(200).max(0);
        let offset = filter.offset.unwrap_or(0).max(0);
        let limit_idx = values.len() + 1;
        let offset_idx = values.len() + 2;
        sql.push_str(&format!(
            " ORDER BY created_at DESC, id DESC LIMIT ?{limit_idx} OFFSET ?{offset_idx}"
        ));
        values.push(rusqlite::types::Value::Integer(limit));
        values.push(rusqlite::types::Value::Integer(offset));

        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt
            .query_map(params_from_iter(values.iter()), |row| {
                Ok(McpAuditLogRecord {
                    id: row.get(0)?,
                    server_id: row.get(1)?,
                    server_name: row.get(2)?,
                    tool_name: row.get(3)?,
                    arguments_snapshot: row.get(4)?,
                    result_summary: row.get(5)?,
                    duration_ms: row.get(6)?,
                    success: row.get::<_, i64>(7)? != 0,
                    error_message: row.get(8)?,
                    confirmation_mode: row.get(9)?,
                    user_confirmed: row.get::<_, i64>(10)? != 0,
                    conversation_id: row.get(11)?,
                    agent_iteration: row.get(12)?,
                    created_at: row.get(13)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn clear_mcp_audit_logs(&self, older_than_days: Option<u32>) -> Result<usize> {
        let affected = match older_than_days {
            Some(days) => {
                let cutoff =
                    (chrono::Utc::now() - chrono::Duration::days(i64::from(days))).to_rfc3339();
                self.conn.execute(
                    "DELETE FROM mcp_audit_log WHERE created_at < ?1",
                    params![cutoff],
                )?
            }
            None => self.conn.execute("DELETE FROM mcp_audit_log", [])?,
        };
        Ok(affected)
    }

    pub fn get_mcp_trusted_server(&self, server_hash: &str) -> Result<Option<McpTrustedServer>> {
        let found = self
            .conn
            .query_row(
                "SELECT server_hash, first_trusted_at, last_connected_at, trust_level
                 FROM mcp_trusted_servers WHERE server_hash = ?1",
                params![server_hash],
                |row| {
                    Ok(McpTrustedServer {
                        server_hash: row.get(0)?,
                        first_trusted_at: row.get(1)?,
                        last_connected_at: row.get(2)?,
                        trust_level: row.get(3)?,
                    })
                },
            )
            .optional()?;
        Ok(found)
    }

    pub fn upsert_mcp_trusted_server(
        &self,
        server_hash: &str,
        now: &str,
        trust_level: i64,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO mcp_trusted_servers (
                server_hash, first_trusted_at, last_connected_at, trust_level
             ) VALUES (?1, ?2, ?2, ?3)
             ON CONFLICT(server_hash) DO UPDATE SET
                last_connected_at = excluded.last_connected_at,
                trust_level = excluded.trust_level",
            params![server_hash, now, trust_level],
        )?;
        Ok(())
    }

    pub fn touch_mcp_trusted_server(&self, server_hash: &str, now: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE mcp_trusted_servers SET last_connected_at = ?2 WHERE server_hash = ?1",
            params![server_hash, now],
        )?;
        Ok(())
    }

    pub fn list_mcp_trusted_servers(&self) -> Result<Vec<McpTrustedServer>> {
        let mut stmt = self.conn.prepare(
            "SELECT server_hash, first_trusted_at, last_connected_at, trust_level
             FROM mcp_trusted_servers
             ORDER BY last_connected_at DESC, server_hash ASC",
        )?;
        let rows = stmt
            .query_map([], |row| {
                Ok(McpTrustedServer {
                    server_hash: row.get(0)?,
                    first_trusted_at: row.get(1)?,
                    last_connected_at: row.get(2)?,
                    trust_level: row.get(3)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn delete_mcp_trusted_server(&self, server_hash: &str) -> Result<usize> {
        let affected = self.conn.execute(
            "DELETE FROM mcp_trusted_servers WHERE server_hash = ?1",
            params![server_hash],
        )?;
        Ok(affected)
    }

    pub fn get_mcp_market_cache(
        &self,
        source: &str,
        server_id: &str,
    ) -> Result<Option<(String, String)>> {
        let entry = self
            .conn
            .query_row(
                "SELECT cache_json, expires_at FROM mcp_market_cache
                 WHERE source = ?1 AND server_id = ?2",
                params![source, server_id],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
            )
            .optional()?;
        Ok(entry)
    }

    pub fn put_mcp_market_cache(
        &self,
        source: &str,
        server_id: &str,
        cache_json: &str,
        expires_at: &str,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO mcp_market_cache (source, server_id, cache_json, expires_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(source, server_id) DO UPDATE SET
               cache_json = excluded.cache_json,
               expires_at = excluded.expires_at",
            params![source, server_id, cache_json, expires_at],
        )?;
        Ok(())
    }

    pub fn clear_expired_mcp_market_cache(&self, now: &str) -> Result<usize> {
        let affected = self.conn.execute(
            "DELETE FROM mcp_market_cache WHERE expires_at <= ?1",
            params![now],
        )?;
        Ok(affected)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::models::{McpAuditLogFilter, McpAuditLogRecord, McpTrustedServer};
    use crate::db::repository::Database;

    fn record(id: &str, server: &str, tool: &str, created_at: &str) -> McpAuditLogRecord {
        McpAuditLogRecord {
            id: id.to_string(),
            server_id: server.to_string(),
            server_name: format!("name-{server}"),
            tool_name: tool.to_string(),
            arguments_snapshot: Some("{}".to_string()),
            result_summary: Some("ok".to_string()),
            duration_ms: 12,
            success: true,
            error_message: None,
            confirmation_mode: Some("auto_allow".to_string()),
            user_confirmed: false,
            conversation_id: Some("conv-1".to_string()),
            agent_iteration: Some(1),
            created_at: created_at.to_string(),
        }
    }

    #[test]
    fn audit_log_round_trip_filters_and_clears() {
        let db = Database::new_test().expect("db");
        let mut failed = record("a3", "s1", "write_file", "2026-12-01T00:00:00Z");
        failed.success = false;
        failed.error_message = Some("boom".to_string());
        failed.conversation_id = Some("conv-2".to_string());
        db.insert_mcp_audit_log(&record("a1", "s1", "search", "2026-12-03T00:00:00Z"))
            .expect("insert");
        db.insert_mcp_audit_log(&record("a2", "s2", "create_issue", "2026-12-02T00:00:00Z"))
            .expect("insert");
        db.insert_mcp_audit_log(&failed).expect("insert failed");

        let all = db
            .list_mcp_audit_logs(&McpAuditLogFilter::default())
            .expect("list");
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].id, "a1");
        assert_eq!(all[2].id, "a3");
        assert!(!all[2].success);
        assert_eq!(all[2].error_message.as_deref(), Some("boom"));

        let by_server = db
            .list_mcp_audit_logs(&McpAuditLogFilter {
                server_id: Some("s1".to_string()),
                ..Default::default()
            })
            .expect("filter server");
        assert_eq!(by_server.len(), 2);

        let by_tool = db
            .list_mcp_audit_logs(&McpAuditLogFilter {
                tool_name: Some("issue".to_string()),
                ..Default::default()
            })
            .expect("filter tool");
        assert_eq!(by_tool.len(), 1);
        assert_eq!(by_tool[0].id, "a2");

        let by_conv = db
            .list_mcp_audit_logs(&McpAuditLogFilter {
                conversation_id: Some("conv-2".to_string()),
                ..Default::default()
            })
            .expect("filter conversation");
        assert_eq!(by_conv.len(), 1);
        assert_eq!(by_conv[0].id, "a3");

        let limited = db
            .list_mcp_audit_logs(&McpAuditLogFilter {
                limit: Some(2),
                offset: Some(1),
                ..Default::default()
            })
            .expect("limit");
        assert_eq!(limited.len(), 2);
        assert_eq!(limited[0].id, "a2");

        let cleared = db.clear_mcp_audit_logs(None).expect("clear");
        assert_eq!(cleared, 3);
        assert!(db
            .list_mcp_audit_logs(&McpAuditLogFilter::default())
            .expect("list empty")
            .is_empty());
    }

    #[test]
    fn audit_log_clear_older_than_days_keeps_recent_entries() {
        let db = Database::new_test().expect("db");
        let now = chrono::Utc::now();
        let old = (now - chrono::Duration::days(120)).to_rfc3339();
        let recent = (now - chrono::Duration::days(3)).to_rfc3339();
        db.insert_mcp_audit_log(&record("old", "s1", "search", &old))
            .expect("insert old");
        db.insert_mcp_audit_log(&record("new", "s1", "search", &recent))
            .expect("insert new");
        let cleared = db.clear_mcp_audit_logs(Some(90)).expect("clear older");
        assert_eq!(cleared, 1);
        let left = db
            .list_mcp_audit_logs(&McpAuditLogFilter::default())
            .expect("list");
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].id, "new");
    }

    #[test]
    fn audit_redacts_sensitive_arguments_recursively() {
        let snapshot = redact_arguments_snapshot(&serde_json::json!({
            "repo": "acme/app",
            "password": "hunter2",
            "token": "sk-1234567890bcde",
            "nested": { "api_key": "abcdef123456", "list": [{ "secret": "value" }] }
        }));
        assert!(!snapshot.contains("hunter2"));
        assert!(!snapshot.contains("sk-1234567890bcde"));
        assert!(!snapshot.contains("abcdef123456"));
        assert!(!snapshot.contains("value"));
        assert!(snapshot.contains("acme/app"));
        assert!(snapshot.contains("bcde"));
    }

    #[test]
    fn audit_result_summary_truncates_by_chars() {
        let summary = summarize_tool_result("一二三四五六七八九十", 5);
        assert!(summary.starts_with("一二三四五"));
        assert!(!summary.contains("六"));
    }

    #[test]
    fn trusted_server_round_trip_and_update() {
        let db = Database::new_test().expect("db");
        assert_eq!(db.get_mcp_trusted_server("hash-a").expect("get"), None);
        db.upsert_mcp_trusted_server("hash-a", "2026-12-01T00:00:00Z", 1)
            .expect("upsert");
        let stored = db
            .get_mcp_trusted_server("hash-a")
            .expect("get")
            .expect("trusted");
        assert_eq!(
            stored,
            McpTrustedServer {
                server_hash: "hash-a".to_string(),
                first_trusted_at: "2026-12-01T00:00:00Z".to_string(),
                last_connected_at: "2026-12-01T00:00:00Z".to_string(),
                trust_level: 1,
            }
        );

        db.touch_mcp_trusted_server("hash-a", "2026-12-02T00:00:00Z")
            .expect("touch");
        let touched = db
            .get_mcp_trusted_server("hash-a")
            .expect("get")
            .expect("trusted");
        assert_eq!(touched.first_trusted_at, "2026-12-01T00:00:00Z");
        assert_eq!(touched.last_connected_at, "2026-12-02T00:00:00Z");

        db.upsert_mcp_trusted_server("hash-a", "2026-12-03T00:00:00Z", 2)
            .expect("re-upsert");
        let updated = db
            .get_mcp_trusted_server("hash-a")
            .expect("get")
            .expect("trusted");
        assert_eq!(updated.first_trusted_at, "2026-12-01T00:00:00Z");
        assert_eq!(updated.last_connected_at, "2026-12-03T00:00:00Z");
        assert_eq!(updated.trust_level, 2);
    }

    #[test]
    fn trusted_server_list_and_delete() {
        let db = Database::new_test().expect("db");
        db.upsert_mcp_trusted_server("hash-a", "2026-12-01T00:00:00Z", 1)
            .expect("upsert a");
        db.upsert_mcp_trusted_server("hash-b", "2026-12-02T00:00:00Z", 2)
            .expect("upsert b");
        let listed = db.list_mcp_trusted_servers().expect("list");
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].server_hash, "hash-b");
        assert_eq!(listed[1].server_hash, "hash-a");

        let removed = db.delete_mcp_trusted_server("hash-a").expect("delete a");
        assert_eq!(removed, 1);
        assert!(db
            .get_mcp_trusted_server("hash-a")
            .expect("get a")
            .is_none());
        let remaining = db.list_mcp_trusted_servers().expect("list remaining");
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].server_hash, "hash-b");
    }

    #[test]
    fn market_cache_round_trip_and_expiry_cleanup() {
        let db = Database::new_test().expect("db");
        assert!(db
            .get_mcp_market_cache("smithery", "github")
            .expect("get empty")
            .is_none());
        db.put_mcp_market_cache(
            "smithery",
            "github",
            r#"{"id":"github"}"#,
            "2026-12-01T00:00:00Z",
        )
        .expect("put");
        let (json, expires) = db
            .get_mcp_market_cache("smithery", "github")
            .expect("get")
            .expect("cached");
        assert_eq!(json, r#"{"id":"github"}"#);
        assert_eq!(expires, "2026-12-01T00:00:00Z");
        db.put_mcp_market_cache(
            "smithery",
            "github",
            r#"{"id":"github-v2"}"#,
            "2026-12-02T00:00:00Z",
        )
        .expect("upsert");
        let (json, _) = db
            .get_mcp_market_cache("smithery", "github")
            .expect("get updated")
            .expect("cached");
        assert_eq!(json, r#"{"id":"github-v2"}"#);
        let cleared = db
            .clear_expired_mcp_market_cache("2026-12-01T12:00:00Z")
            .expect("clear expired");
        assert_eq!(cleared, 0);
        let cleared = db
            .clear_expired_mcp_market_cache("2026-12-03T00:00:00Z")
            .expect("clear all");
        assert_eq!(cleared, 1);
        assert!(db
            .get_mcp_market_cache("smithery", "github")
            .expect("get cleared")
            .is_none());
    }
}
