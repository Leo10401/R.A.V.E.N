use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UndoCheckpoint {
    pub id: Uuid,
    pub label: String,
    pub original_path: PathBuf,
    pub backup_path: Option<PathBuf>,
    pub existed_before: bool,
    pub created_at: DateTime<Utc>,
}

/// Snapshots files before destructive/write operations so saying "Undo!" restores them immediately.
pub struct UndoManager {
    backup_dir: PathBuf,
    stack: Vec<UndoCheckpoint>,
}

impl UndoManager {
    pub fn new(backup_dir: impl Into<PathBuf>) -> Result<Self> {
        let backup_dir = backup_dir.into();
        std::fs::create_dir_all(&backup_dir)?;
        Ok(Self {
            backup_dir,
            stack: Vec::new(),
        })
    }

    pub fn snapshot_file(&mut self, path: &Path, label: impl Into<String>) -> Result<UndoCheckpoint> {
        let id = Uuid::new_v4();
        let existed_before = path.exists();
        let backup_path = if existed_before && path.is_file() {
            let dst = self.backup_dir.join(format!("{}.bak", id));
            std::fs::copy(path, &dst).with_context(|| {
                format!("Failed creating undo snapshot for {}", path.display())
            })?;
            Some(dst)
        } else {
            None
        };

        let cp = UndoCheckpoint {
            id,
            label: label.into(),
            original_path: path.to_path_buf(),
            backup_path,
            existed_before,
            created_at: Utc::now(),
        };
        self.stack.push(cp.clone());
        Ok(cp)
    }

    pub fn undo_last(&mut self) -> Result<Option<UndoCheckpoint>> {
        let Some(cp) = self.stack.pop() else {
            return Ok(None);
        };
        if cp.existed_before {
            if let Some(bak) = &cp.backup_path {
                std::fs::copy(bak, &cp.original_path)?;
                let _ = std::fs::remove_file(bak);
            }
        } else if cp.original_path.exists() {
            let _ = std::fs::remove_file(&cp.original_path);
        }
        Ok(Some(cp))
    }

    pub fn len(&self) -> usize {
        self.stack.len()
    }

    pub fn is_empty(&self) -> bool {
        self.stack.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_restores_modified_file() {
        let tmp = std::env::temp_dir().join(format!("voice_os_undo_{}", Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();
        let target = tmp.join("notes.txt");
        std::fs::write(&target, "original content").unwrap();

        let mut mgr = UndoManager::new(tmp.join("backups")).unwrap();
        mgr.snapshot_file(&target, "edit notes").unwrap();
        std::fs::write(&target, "bad ai edit").unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "bad ai edit");

        mgr.undo_last().unwrap();
        assert_eq!(
            std::fs::read_to_string(&target).unwrap(),
            "original content"
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
