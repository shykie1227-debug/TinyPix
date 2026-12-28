//! SQLite job history — paths, parameters, status and output only.
//! Never stores copies of user media, using mature bundled `rusqlite`.

use std::{path::Path, sync::Mutex};

use rusqlite::{Connection, OptionalExtension, params};
use tinypix_core::{JobRecord, JobRequest, JobStatus, PortablePaths, Result, TinyPixError};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS jobs (
    id TEXT PRIMARY KEY,
    tool_id TEXT NOT NULL,
    inputs TEXT NOT NULL,
    output_dir TEXT NOT NULL,
    params TEXT NOT NULL,
    status TEXT NOT NULL,
    output_path TEXT,
    error TEXT,
    created_at_secs INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_jobs_created ON jobs(created_at_secs DESC);
";

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

pub struct HistoryRepository {
    conn: Mutex<Connection>,
}

impl HistoryRepository {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)
            .map_err(|err| TinyPixError::Database(format!("打开 {}: {err}", path.display())))?;
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")
            .map_err(|err| TinyPixError::Database(format!("设置 SQLite pragma: {err}")))?;
        conn.execute_batch(SCHEMA)
            .map_err(|err| TinyPixError::Database(format!("创建历史表: {err}")))?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn open_portable(paths: &PortablePaths) -> Result<Self> {
        let path = paths.ensure_within_allowed(paths.database_path())?;
        Self::open(path)
    }

    pub fn upsert(&self, record: &JobRecord) -> Result<()> {
        let conn = self.lock()?;
        let inputs = serde_json::to_string(&record.request.inputs)?;
        let params = serde_json::to_string(&record.request.params)?;
        conn.execute(
            "INSERT INTO jobs (id, tool_id, inputs, output_dir, params, status, output_path, error, created_at_secs)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET
                status=excluded.status,
                output_path=excluded.output_path,
                error=excluded.error",
            params![
                record.request.id,
                record.request.tool_id,
                inputs,
                record.request.output_dir,
                params,
                status_as_str(record.status),
                record.output_path,
                record.error,
                record.created_at_secs as i64,
            ],
        )
        .map_err(|err| TinyPixError::Database(format!("写入任务历史: {err}")))?;
        Ok(())
    }

    pub fn get(&self, id: &str) -> Result<Option<JobRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn
            .prepare("SELECT id, tool_id, inputs, output_dir, params, status, output_path, error, created_at_secs FROM jobs WHERE id = ?1")
            .map_err(|err| TinyPixError::Database(format!("查询任务历史: {err}")))?;
        stmt.query_row(params![id], |row| {
            let inputs_json: String = row.get(2)?;
            let params_json: String = row.get(4)?;
            let status: String = row.get(5)?;
            Ok(JobRecord {
                request: JobRequest {
                    id: row.get(0)?,
                    tool_id: row.get(1)?,
                    inputs: serde_json::from_str(&inputs_json).unwrap_or_default(),
                    output_dir: row.get(3)?,
                    params: serde_json::from_str(&params_json).unwrap_or_default(),
                },
                status: status_from_str(&status),
                output_path: row.get(6)?,
                error: row.get(7)?,
                created_at_secs: row.get::<_, i64>(8)? as u64,
            })
        })
        .optional()
        .map_err(|err| TinyPixError::Database(format!("读取任务历史: {err}")))
    }

    pub fn list_recent(&self, limit: usize) -> Result<Vec<JobRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn
            .prepare("SELECT id, tool_id, inputs, output_dir, params, status, output_path, error, created_at_secs FROM jobs ORDER BY created_at_secs DESC LIMIT ?1")
            .map_err(|err| TinyPixError::Database(format!("列出任务历史: {err}")))?;
        let rows = stmt
            .query_map(params![limit as i64], |row| {
                let inputs_json: String = row.get(2)?;
                let params_json: String = row.get(4)?;
                let status: String = row.get(5)?;
                Ok(JobRecord {
                    request: JobRequest {
                        id: row.get(0)?,
                        tool_id: row.get(1)?,
                        inputs: serde_json::from_str(&inputs_json).unwrap_or_default(),
                        output_dir: row.get(3)?,
                        params: serde_json::from_str(&params_json).unwrap_or_default(),
                    },
                    status: status_from_str(&status),
                    output_path: row.get(6)?,
                    error: row.get(7)?,
                    created_at_secs: row.get::<_, i64>(8)? as u64,
                })
            })
            .map_err(|err| TinyPixError::Database(format!("遍历任务历史: {err}")))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|err| TinyPixError::Database(format!("解析任务历史: {err}")))?);
        }
        Ok(out)
    }

    /// Jobs interrupted mid-run are persisted as Running/Queued and resumed on restart.
    pub fn pending(&self) -> Result<Vec<JobRequest>> {
        Ok(self
            .list_recent(1000)?
            .into_iter()
            .filter(|r| matches!(r.status, JobStatus::Queued | JobStatus::Running))
            .map(|r| r.request)
            .collect())
    }

    pub fn new_record(request: JobRequest, status: JobStatus) -> JobRecord {
        JobRecord {
            request,
            status,
            output_path: None,
            error: None,
            created_at_secs: now_secs(),
        }
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|_| TinyPixError::Database("SQLite 连接锁已污染".into()))
    }
}

fn status_as_str(status: JobStatus) -> &'static str {
    match status {
        JobStatus::Queued => "queued",
        JobStatus::Running => "running",
        JobStatus::Succeeded => "succeeded",
        JobStatus::Failed => "failed",
        JobStatus::Canceled => "canceled",
    }
}

fn status_from_str(value: &str) -> JobStatus {
    match value {
        "running" => JobStatus::Running,
        "succeeded" => JobStatus::Succeeded,
        "failed" => JobStatus::Failed,
        "canceled" => JobStatus::Canceled,
        _ => JobStatus::Queued,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persists_and_resumes_pending_jobs_without_media_copies() {
        let dir = tempfile::tempdir().expect("tempdir");
        let repo = HistoryRepository::open(dir.path().join("Data/tinypix.db")).expect("repo");
        let request = JobRequest::new(
            "video.trim",
            vec!["source.mp4".into()],
            "output",
            serde_json::json!({"start": 1}),
        )
        .expect("request");
        let record = HistoryRepository::new_record(request.clone(), JobStatus::Running);
        repo.upsert(&record).expect("upsert");
        assert_eq!(
            repo.get(&request.id).expect("get").expect("record").status,
            JobStatus::Running
        );
        assert_eq!(repo.pending().expect("pending"), vec![request.clone()]);
        let mut done = record;
        done.status = JobStatus::Succeeded;
        done.output_path = Some("output/trimmed.mp4".into());
        repo.upsert(&done).expect("update");
        assert!(repo.pending().expect("pending").is_empty());
        assert_eq!(repo.list_recent(10).expect("recent").len(), 1);
        assert!(!dir.path().join("source.mp4").exists());
    }
}
