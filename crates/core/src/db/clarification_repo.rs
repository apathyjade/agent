use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use uuid::Uuid;

use crate::db::repository::Database;
use crate::error::Result;

pub const PHASE_CLARIFYING: &str = "clarifying";
pub const PHASE_RESOLVED: &str = "resolved";
pub const PHASE_CANCELLED: &str = "cancelled";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClarificationSession {
    pub id: String,
    pub session_id: String,
    pub turn_id: String,
    pub original_content: String,
    pub phase: String,
    pub round: u32,
    pub max_rounds: u32,
    pub candidates_json: String,
    pub answers_json: String,
    pub resolved_json: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

pub struct NewClarification<'a> {
    pub session_id: &'a str,
    pub turn_id: &'a str,
    pub original_content: &'a str,
    pub max_rounds: u32,
    pub candidates_json: &'a str,
}

impl Database {
    pub fn create_clarification(&self, new: NewClarification<'_>) -> Result<ClarificationSession> {
        let now = Utc::now().to_rfc3339();
        let session = ClarificationSession {
            id: Uuid::new_v4().to_string(),
            session_id: new.session_id.to_string(),
            turn_id: new.turn_id.to_string(),
            original_content: new.original_content.to_string(),
            phase: PHASE_CLARIFYING.to_string(),
            round: 0,
            max_rounds: new.max_rounds,
            candidates_json: new.candidates_json.to_string(),
            answers_json: "[]".to_string(),
            resolved_json: None,
            created_at: now.clone(),
            updated_at: now,
        };
        self.conn.execute(
            "INSERT INTO clarification_sessions
                (id, session_id, turn_id, original_content, phase, round, max_rounds,
                 candidates_json, answers_json, resolved_json, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                session.id,
                session.session_id,
                session.turn_id,
                session.original_content,
                session.phase,
                session.round,
                session.max_rounds,
                session.candidates_json,
                session.answers_json,
                session.resolved_json,
                session.created_at,
                session.updated_at,
            ],
        )?;
        Ok(session)
    }

    pub fn get_clarification(&self, id: &str) -> Result<Option<ClarificationSession>> {
        let session = self
            .conn
            .query_row(
                "SELECT id, session_id, turn_id, original_content, phase, round, max_rounds,
                        candidates_json, answers_json, resolved_json, created_at, updated_at
                 FROM clarification_sessions WHERE id = ?1",
                params![id],
                row_to_clarification,
            )
            .optional()?;
        Ok(session)
    }

    pub fn latest_pending_clarification(
        &self,
        session_id: &str,
    ) -> Result<Option<ClarificationSession>> {
        let session = self
            .conn
            .query_row(
                "SELECT id, session_id, turn_id, original_content, phase, round, max_rounds,
                        candidates_json, answers_json, resolved_json, created_at, updated_at
                 FROM clarification_sessions
                 WHERE session_id = ?1 AND phase = ?2
                 ORDER BY updated_at DESC LIMIT 1",
                params![session_id, PHASE_CLARIFYING],
                row_to_clarification,
            )
            .optional()?;
        Ok(session)
    }

    pub fn push_clarification_round(
        &self,
        id: &str,
        question: &str,
        answer: Option<&str>,
    ) -> Result<ClarificationSession> {
        let Some(mut session) = self.get_clarification(id)? else {
            return Err(crate::error::AppError::NotFound(format!(
                "clarification '{id}' not found"
            )));
        };

        let mut answers: Vec<serde_json::Value> =
            serde_json::from_str(&session.answers_json).unwrap_or_default();
        answers.push(serde_json::json!({
            "question": question,
            "answer": answer.unwrap_or_default(),
        }));
        session.answers_json = serde_json::to_string(&answers).unwrap_or_else(|_| "[]".to_string());
        session.round += 1;
        session.updated_at = Utc::now().to_rfc3339();

        self.conn.execute(
            "UPDATE clarification_sessions
             SET round = ?2, answers_json = ?3, updated_at = ?4
             WHERE id = ?1",
            params![
                session.id,
                session.round,
                session.answers_json,
                session.updated_at
            ],
        )?;
        Ok(session)
    }

    pub fn record_clarification_answer(&self, id: &str, answer: &str) -> Result<()> {
        let Some(mut session) = self.get_clarification(id)? else {
            return Err(crate::error::AppError::NotFound(format!(
                "clarification '{id}' not found"
            )));
        };
        let mut answers: Vec<serde_json::Value> =
            serde_json::from_str(&session.answers_json).unwrap_or_default();
        match answers.last_mut() {
            Some(last) => {
                last["answer"] = serde_json::Value::String(answer.to_string());
            }
            None => {
                answers.push(serde_json::json!({ "question": "", "answer": answer }));
            }
        }
        session.answers_json = serde_json::to_string(&answers).unwrap_or_else(|_| "[]".to_string());
        session.updated_at = Utc::now().to_rfc3339();
        self.conn.execute(
            "UPDATE clarification_sessions SET answers_json = ?2, updated_at = ?3 WHERE id = ?1",
            params![session.id, session.answers_json, session.updated_at],
        )?;
        Ok(())
    }

    pub fn finish_clarification(
        &self,
        id: &str,
        phase: &str,
        resolved_json: Option<&str>,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE clarification_sessions
             SET phase = ?2, resolved_json = ?3, updated_at = ?4
             WHERE id = ?1",
            params![id, phase, resolved_json, Utc::now().to_rfc3339()],
        )?;
        Ok(())
    }

    pub fn cancel_stale_clarifications(&self, older_than_hours: u32) -> Result<usize> {
        let cutoff = Utc::now() - chrono::Duration::hours(i64::from(older_than_hours));
        let cutoff = cutoff.to_rfc3339();
        let updated = self.conn.execute(
            "UPDATE clarification_sessions
             SET phase = ?2, updated_at = ?3
             WHERE phase = ?1 AND updated_at < ?3",
            params![PHASE_CLARIFYING, PHASE_CANCELLED, cutoff],
        )?;
        Ok(updated)
    }
}

fn row_to_clarification(row: &rusqlite::Row<'_>) -> rusqlite::Result<ClarificationSession> {
    Ok(ClarificationSession {
        id: row.get(0)?,
        session_id: row.get(1)?,
        turn_id: row.get(2)?,
        original_content: row.get(3)?,
        phase: row.get(4)?,
        round: row.get(5)?,
        max_rounds: row.get(6)?,
        candidates_json: row.get(7)?,
        answers_json: row.get(8)?,
        resolved_json: row.get(9)?,
        created_at: row.get(10)?,
        updated_at: row.get(11)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Database {
        Database::new_test().expect("in-memory db")
    }

    fn seed_session(db: &Database, id: &str) {
        let session = crate::db::session_repo::test_session_fixture(id);
        db.create_session(&session).expect("seed session");
    }

    fn new_session<'a>(session_id: &'a str, content: &'a str) -> NewClarification<'a> {
        NewClarification {
            session_id,
            turn_id: "turn-1",
            original_content: content,
            max_rounds: 3,
            candidates_json: "[]",
        }
    }

    #[test]
    fn push_round_increments_and_persists_answer() {
        let db = db();
        seed_session(&db, "s1");
        let created = db
            .create_clarification(new_session("s1", "帮我弄一下"))
            .expect("create");
        assert_eq!(created.round, 0);
        assert_eq!(created.phase, PHASE_CLARIFYING);

        let pushed = db
            .push_clarification_round(&created.id, "想改哪个模块？", Some("路由"))
            .expect("push");

        assert_eq!(pushed.round, 1);
        assert!(pushed.answers_json.contains("路由"));
        assert!(pushed.answers_json.contains("想改哪个模块？"));
        assert_eq!(
            db.latest_pending_clarification("s1")
                .expect("query")
                .expect("some")
                .id,
            pushed.id
        );
    }

    #[test]
    fn finish_clears_pending_lookup() {
        let db = db();
        seed_session(&db, "s2");
        let created = db
            .create_clarification(new_session("s2", "x"))
            .expect("create");

        db.finish_clarification(&created.id, PHASE_RESOLVED, None)
            .expect("finish");

        assert!(db
            .latest_pending_clarification("s2")
            .expect("query")
            .is_none());
        let stored = db
            .get_clarification(&created.id)
            .expect("get")
            .expect("some");
        assert_eq!(stored.phase, PHASE_RESOLVED);
    }

    #[test]
    fn cancel_stale_only_touches_old_pending_sessions() {
        let db = db();
        seed_session(&db, "s3");
        seed_session(&db, "s4");
        let stale = db
            .create_clarification(new_session("s3", "旧"))
            .expect("create stale");
        let fresh = db
            .create_clarification(new_session("s4", "新"))
            .expect("create fresh");

        db.conn
            .execute(
                "UPDATE clarification_sessions SET updated_at = ?2 WHERE id = ?1",
                params![
                    stale.id,
                    (Utc::now() - chrono::Duration::hours(48)).to_rfc3339()
                ],
            )
            .expect("backdate");

        let cancelled = db.cancel_stale_clarifications(24).expect("cancel stale");

        assert_eq!(cancelled, 1);
        assert_eq!(
            db.get_clarification(&stale.id)
                .expect("get stale")
                .expect("some")
                .phase,
            PHASE_CANCELLED
        );
        assert_eq!(
            db.get_clarification(&fresh.id)
                .expect("get fresh")
                .expect("some")
                .phase,
            PHASE_CLARIFYING
        );
    }

    #[test]
    fn recording_an_answer_fills_the_last_round_without_bumping_it() {
        let db = db();
        seed_session(&db, "s5");
        let created = db
            .create_clarification(new_session("s5", "帮我弄一下"))
            .expect("create");
        let asked = db
            .push_clarification_round(&created.id, "想改哪个模块？", None)
            .expect("ask");
        assert_eq!(asked.round, 1);

        db.record_clarification_answer(&asked.id, "路由")
            .expect("answer");

        let stored = db.get_clarification(&asked.id).expect("get").expect("some");
        assert_eq!(stored.round, 1, "回答不新增轮次");
        assert!(stored.answers_json.contains("想改哪个模块？"));
        assert!(stored.answers_json.contains("路由"));
    }
}
