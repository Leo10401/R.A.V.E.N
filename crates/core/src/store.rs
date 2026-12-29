use anyhow::Result;
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::path::Path;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Pending,
    Running,
    PausedForApproval,
    Completed,
    Aborted,
    Failed,
}

impl TaskStatus {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Running => "running",
            Self::PausedForApproval => "paused_for_approval",
            Self::Completed => "completed",
            Self::Aborted => "aborted",
            Self::Failed => "failed",
        }
    }

    fn parse(s: &str) -> Self {
        match s {
            "running" => Self::Running,
            "paused_for_approval" => Self::PausedForApproval,
            "completed" => Self::Completed,
            "aborted" => Self::Aborted,
            "failed" => Self::Failed,
            _ => Self::Pending,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskRecord {
    pub id: Uuid,
    pub goal: String,
    pub status: TaskStatus,
    pub checkpoint_json: String,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LearnedMacro {
    pub trigger_phrase: String,
    pub steps_json: String,
    pub run_count: u64,
    pub verified: bool,
}

/// Shared cross-model conversation memory entry (persisted in SQLite so switching models/providers
/// never loses prior conversation context!).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryEntry {
    pub id: i64,
    pub role: String,
    pub content: String,
    pub provider_id: String,
    pub model: String,
    pub created_at: String,
}

/// SQLite-backed NOCA task checkpoint store + 0-token learned workflow macro cache.
pub struct TaskStore {
    conn: Connection,
}

impl TaskStore {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        let store = Self { conn };
        store.init_schema()?;
        Ok(store)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let store = Self { conn };
        store.init_schema()?;
        Ok(store)
    }

    fn init_schema(&self) -> Result<()> {
        self.conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS tasks (
                id TEXT PRIMARY KEY,
                goal TEXT NOT NULL,
                status TEXT NOT NULL,
                checkpoint_json TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS learned_macros (
                trigger_phrase TEXT PRIMARY KEY,
                steps_json TEXT NOT NULL,
                run_count INTEGER NOT NULL DEFAULT 0,
                verified INTEGER NOT NULL DEFAULT 1
            );
            CREATE TABLE IF NOT EXISTS conversation_memory (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                role TEXT NOT NULL,
                content TEXT NOT NULL,
                provider_id TEXT NOT NULL,
                model TEXT NOT NULL,
                created_at TEXT NOT NULL
            );
            ",
        )?;
        Ok(())
    }

    pub fn upsert_task(&self, task: &TaskRecord) -> Result<()> {
        self.conn.execute(
            "INSERT INTO tasks (id, goal, status, checkpoint_json, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET
               status = excluded.status,
               checkpoint_json = excluded.checkpoint_json,
               updated_at = excluded.updated_at",
            params![
                task.id.to_string(),
                task.goal,
                task.status.as_str(),
                task.checkpoint_json,
                task.updated_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    pub fn list_resumable_tasks(&self) -> Result<Vec<TaskRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, goal, status, checkpoint_json, updated_at
             FROM tasks WHERE status IN ('running', 'paused_for_approval')
             ORDER BY updated_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            let id_str: String = row.get(0)?;
            let status_str: String = row.get(2)?;
            let ts_str: String = row.get(4)?;
            Ok(TaskRecord {
                id: Uuid::parse_str(&id_str).unwrap_or_else(|_| Uuid::nil()),
                goal: row.get(1)?,
                status: TaskStatus::parse(&status_str),
                checkpoint_json: row.get(3)?,
                updated_at: DateTime::parse_from_rfc3339(&ts_str)
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn save_macro(&self, trigger_phrase: &str, steps_json: &str) -> Result<()> {
        let normalized = trigger_phrase.trim().to_lowercase();
        self.conn.execute(
            "INSERT INTO learned_macros (trigger_phrase, steps_json, run_count, verified)
             VALUES (?1, ?2, 1, 1)
             ON CONFLICT(trigger_phrase) DO UPDATE SET
               steps_json = excluded.steps_json,
               run_count = learned_macros.run_count + 1",
            params![normalized, steps_json],
        )?;
        Ok(())
    }

    pub fn find_macro(&self, utterance: &str) -> Result<Option<LearnedMacro>> {
        let normalized = utterance.trim().to_lowercase();
        let mut stmt = self.conn.prepare(
            "SELECT trigger_phrase, steps_json, run_count, verified
             FROM learned_macros WHERE trigger_phrase = ?1 AND verified = 1",
        )?;
        let mut rows = stmt.query(params![normalized])?;
        if let Some(row) = rows.next()? {
            Ok(Some(LearnedMacro {
                trigger_phrase: row.get(0)?,
                steps_json: row.get(1)?,
                run_count: row.get::<_, i64>(2)? as u64,
                verified: row.get::<_, i64>(3)? != 0,
            }))
        } else {
            Ok(None)
        }
    }

    /// Appends a user or assistant turn to shared cross-model persistent memory.
    pub fn append_memory(
        &self,
        role: &str,
        content: &str,
        provider_id: &str,
        model: &str,
    ) -> Result<()> {
        let trimmed = content.trim();
        if trimmed.is_empty() {
            return Ok(());
        }
        self.conn.execute(
            "INSERT INTO conversation_memory (role, content, provider_id, model, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![role, trimmed, provider_id, model, Utc::now().to_rfc3339()],
        )?;
        // Cap rolling SQLite memory at 200 recent entries so DB stays tiny and fast.
        self.conn.execute(
            "DELETE FROM conversation_memory
             WHERE id NOT IN (SELECT id FROM conversation_memory ORDER BY id DESC LIMIT 200)",
            [],
        )?;
        Ok(())
    }

    /// Returns the most recent `limit` turns in chronological order (oldest -> newest) for prompt injection.
    pub fn recent_memory(&self, limit: usize) -> Result<Vec<MemoryEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, role, content, provider_id, model, created_at
             FROM conversation_memory
             ORDER BY id DESC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |row| {
            Ok(MemoryEntry {
                id: row.get(0)?,
                role: row.get(1)?,
                content: row.get(2)?,
                provider_id: row.get(3)?,
                model: row.get(4)?,
                created_at: row.get(5)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        out.reverse();
        Ok(out)
    }

    pub fn memory_count(&self) -> Result<usize> {
        let count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM conversation_memory",
            [],
            |row| row.get(0),
        )?;
        Ok(count.max(0) as usize)
    }

    pub fn clear_memory(&self) -> Result<()> {
        self.conn.execute("DELETE FROM conversation_memory", [])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_task_and_macro() {
        let store = TaskStore::open_in_memory().unwrap();
        let task = TaskRecord {
            id: Uuid::new_v4(),
            goal: "Optimize startup apps".into(),
            status: TaskStatus::PausedForApproval,
            checkpoint_json: r#"{"step":2}"#.into(),
            updated_at: Utc::now(),
        };
        store.upsert_task(&task).unwrap();
        let resumable = store.list_resumable_tasks().unwrap();
        assert_eq!(resumable.len(), 1);
        assert_eq!(resumable[0].goal, "Optimize startup apps");

        store
            .save_macro("Prep Morning Workspace", r#"[{"action":"launch_app"}]"#)
            .unwrap();
        let found = store.find_macro("  prep morning workspace ").unwrap();
        assert!(found.is_some());
    }

    #[test]
    fn shared_memory_persists_across_model_switches() {
        let store = TaskStore::open_in_memory().unwrap();
        store
            .append_memory("user", "My project is called Voice-OS", "opencode", "opencode/muse")
            .unwrap();
        store
            .append_memory("assistant", "Got it, Voice-OS.", "opencode", "opencode/muse")
            .unwrap();
        store
            .append_memory("user", "What is my project called?", "antigravity", "Gemini 4 Neon")
            .unwrap();

        let recent = store.recent_memory(10).unwrap();
        assert_eq!(recent.len(), 3);
        assert_eq!(recent[0].provider_id, "opencode");
        assert_eq!(recent[2].provider_id, "antigravity");
        assert_eq!(store.memory_count().unwrap(), 3);

        store.clear_memory().unwrap();
        assert_eq!(store.memory_count().unwrap(), 0);
    }
}
