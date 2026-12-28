//! Bounded async job queue with per-job cancellation, failure isolation and resume.
//! Built on mature `tokio` + `tokio-util::CancellationToken`; no hand-rolled runtime.

use std::{
    collections::{HashMap, HashSet},
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex},
};

use serde::{Deserialize, Serialize};
use tokio::{sync::mpsc, task::JoinSet};
use tokio_util::sync::CancellationToken;
use tracing::{error, info, warn};
use ts_rs::TS;
use uuid::Uuid;

use crate::{
    error::{Result, TinyPixError},
    tools,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum JobStatus {
    Queued,
    Running,
    Succeeded,
    Failed,
    Canceled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct JobRequest {
    pub id: String,
    pub tool_id: String,
    pub inputs: Vec<String>,
    pub output_dir: String,
    pub params: serde_json::Value,
}

impl JobRequest {
    pub fn new(
        tool_id: impl Into<String>,
        inputs: Vec<String>,
        output_dir: impl Into<String>,
        params: serde_json::Value,
    ) -> Result<Self> {
        let tool_id = tool_id.into();
        let output_dir = output_dir.into();
        tools::get(&tool_id)?;
        // Frozen catalog exemption: code.generate (manual content / TXT batch)
        // and capture.record (screen/window/region target) legitimately have no
        // file inputs. All other tools still require at least one source file.
        const EMPTY_INPUT_TOOLS: [&str; 2] = ["code.generate", "capture.record"];
        if inputs.is_empty() && !EMPTY_INPUT_TOOLS.contains(&tool_id.as_str()) {
            return Err(TinyPixError::Validation("至少需要一个输入文件".into()));
        }
        if output_dir.trim().is_empty() {
            return Err(TinyPixError::Validation("输出目录不能为空".into()));
        }
        Ok(Self {
            id: Uuid::new_v4().to_string(),
            tool_id,
            inputs,
            output_dir,
            params,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct JobProgress {
    pub job_id: String,
    pub status: JobStatus,
    pub percent: u8,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct JobRecord {
    pub request: JobRequest,
    pub status: JobStatus,
    pub output_path: Option<String>,
    pub error: Option<String>,
    pub created_at_secs: u64,
}

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send + 'static>>;

pub trait JobExecutor: Send + Sync + 'static {
    fn execute(
        &self,
        request: &JobRequest,
        cancel: CancellationToken,
        progress: mpsc::Sender<JobProgress>,
    ) -> BoxFuture<Result<Option<String>>>;
}

struct QueueState {
    tx: mpsc::Sender<(String, JobRequest, CancellationToken)>,
    tokens: Mutex<HashMap<String, CancellationToken>>,
    known: Mutex<HashSet<String>>,
}

#[derive(Clone)]
pub struct JobQueueHandle {
    state: Arc<QueueState>,
}

impl JobQueueHandle {
    /// Enqueue a job idempotently; returns `false` when the id was already known.
    pub fn enqueue(&self, request: JobRequest) -> Result<bool> {
        tools::get(&request.tool_id)?;
        let mut known = self
            .state
            .known
            .lock()
            .map_err(|_| TinyPixError::Config("任务状态锁已污染".into()))?;
        if !known.insert(request.id.clone()) {
            return Ok(false);
        }
        let token = CancellationToken::new();
        {
            let mut tokens = self
                .state
                .tokens
                .lock()
                .map_err(|_| TinyPixError::Config("任务取消令牌锁已污染".into()))?;
            tokens.insert(request.id.clone(), token.clone());
        }
        let id = request.id.clone();
        self.state
            .tx
            .try_send((id, request, token))
            .map_err(|err| TinyPixError::JobFailed(format!("任务队列已满或已关闭: {err}")))?;
        Ok(true)
    }

    /// Cancel a queued or running job; never touches source files.
    pub fn cancel(&self, job_id: &str) -> Result<bool> {
        let tokens = self
            .state
            .tokens
            .lock()
            .map_err(|_| TinyPixError::Config("任务取消令牌锁已污染".into()))?;
        match tokens.get(job_id) {
            Some(token) => {
                token.cancel();
                Ok(true)
            }
            None => Ok(false),
        }
    }

    pub fn cancel_all(&self) -> Result<()> {
        let tokens = self
            .state
            .tokens
            .lock()
            .map_err(|_| TinyPixError::Config("任务取消令牌锁已污染".into()))?;
        for token in tokens.values() {
            token.cancel();
        }
        Ok(())
    }

    /// Re-enqueue persisted Queued/Running jobs after restart.
    pub fn resume(&self, pending: impl IntoIterator<Item = JobRequest>) -> Result<usize> {
        let mut count = 0;
        for request in pending {
            if self.enqueue(request)? {
                count += 1;
            }
        }
        Ok(count)
    }

    pub fn is_known(&self, job_id: &str) -> Result<bool> {
        let known = self
            .state
            .known
            .lock()
            .map_err(|_| TinyPixError::Config("任务状态锁已污染".into()))?;
        Ok(known.contains(job_id))
    }
}

/// Spawn the bounded worker loop. Returns a handle and the progress event receiver
/// for the Tauri shell to stream forward (single-direction push, no local server).
pub fn start_queue(
    max_concurrent: usize,
    executor: Arc<dyn JobExecutor>,
    capacity: usize,
) -> Result<(JobQueueHandle, mpsc::Receiver<JobProgress>)> {
    if !(1..=8).contains(&max_concurrent) {
        return Err(TinyPixError::Config(format!(
            "并发数必须在 1..=8 之间: {max_concurrent}"
        )));
    }
    let (tx, mut rx) = mpsc::channel(capacity.max(max_concurrent));
    let (progress_tx, progress_rx) = mpsc::channel(capacity.max(max_concurrent) * 4);
    let state = Arc::new(QueueState {
        tx,
        tokens: Mutex::new(HashMap::new()),
        known: Mutex::new(HashSet::new()),
    });

    let worker_state = Arc::clone(&state);
    tokio::spawn(async move {
        let mut tasks = JoinSet::new();
        loop {
            tokio::select! {
                maybe_job = rx.recv(), if tasks.len() < max_concurrent => {
                    match maybe_job {
                        Some((id, request, token)) => {
                            if token.is_cancelled() {
                                let _ = progress_tx.send(JobProgress {
                                    job_id: id,
                                    status: JobStatus::Canceled,
                                    percent: 0,
                                    message: "任务已取消".into(),
                                }).await;
                                continue;
                            }
                            let executor = Arc::clone(&executor);
                            let progress = progress_tx.clone();
                            let cleanup = Arc::clone(&worker_state);
                            tasks.spawn(async move {
                                let _ = progress.send(JobProgress {
                                    job_id: id.clone(),
                                    status: JobStatus::Running,
                                    percent: 0,
                                    message: "任务开始".into(),
                                }).await;
                                let outcome = tokio::select! {
                                    _ = token.cancelled() => Err(TinyPixError::JobCanceled(id.clone())),
                                    result = executor.execute(&request, token.clone(), progress.clone()) => result,
                                };
                                let (status, message) = match &outcome {
                                    Ok(_) => (JobStatus::Succeeded, "完成".to_owned()),
                                    Err(TinyPixError::JobCanceled(_)) => (JobStatus::Canceled, "任务已取消".to_owned()),
                                    Err(err) => (JobStatus::Failed, err.to_string()),
                                };
                                let _ = progress.send(JobProgress {
                                    job_id: id.clone(),
                                    status,
                                    percent: u8::from(status == JobStatus::Succeeded) * 100,
                                    message,
                                }).await;
                                if let Ok(mut tokens) = cleanup.tokens.lock() {
                                    tokens.remove(&id);
                                }
                                outcome
                            });
                        }
                        None => break,
                    }
                }
                Some(finished) = tasks.join_next(), if !tasks.is_empty() => {
                    match finished {
                        Ok(Ok(output)) => info!(?output, "job finished"),
                        Ok(Err(err)) => warn!(%err, "job failed in isolation"),
                        Err(err) => error!(%err, "job task panicked in isolation"),
                    }
                }
            }
        }
        // Drain remaining tasks if the input channel closes.
        while let Some(finished) = tasks.join_next().await {
            match finished {
                Ok(Ok(_)) => info!("job drained"),
                Ok(Err(err)) => warn!(%err, "drained job failed"),
                Err(err) => error!(%err, "drained job panicked"),
            }
        }
    });

    Ok((JobQueueHandle { state }, progress_rx))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct EchoExecutor;

    impl JobExecutor for EchoExecutor {
        fn execute(
            &self,
            _request: &JobRequest,
            cancel: CancellationToken,
            _progress: mpsc::Sender<JobProgress>,
        ) -> BoxFuture<Result<Option<String>>> {
            Box::pin(async move {
                tokio::select! {
                    _ = cancel.cancelled() => Err(TinyPixError::JobCanceled("canceled".into())),
                    _ = tokio::time::sleep(std::time::Duration::from_millis(30)) => Ok(Some("out.mp4".into())),
                }
            })
        }
    }

    #[tokio::test]
    async fn enqueues_and_reports_progress() {
        let (queue, mut progress) = start_queue(2, Arc::new(EchoExecutor), 8).expect("queue");
        let req = JobRequest::new(
            "video.convert",
            vec!["in.mp4".into()],
            "out",
            serde_json::json!({"format": "mp4"}),
        )
        .expect("request");
        let id = req.id.clone();
        assert!(queue.enqueue(req).expect("enqueue"));
        let mut saw_running = false;
        let mut saw_succeeded = false;
        for _ in 0..8 {
            match tokio::time::timeout(std::time::Duration::from_secs(2), progress.recv()).await {
                Ok(Some(item)) if item.job_id == id => {
                    saw_running |= item.status == JobStatus::Running;
                    saw_succeeded |= item.status == JobStatus::Succeeded;
                    if saw_succeeded {
                        break;
                    }
                }
                _ => break,
            }
        }
        assert!(saw_running);
        assert!(saw_succeeded);
    }

    #[tokio::test]
    async fn cancel_and_resume_are_idempotent() {
        let (queue, mut progress) = start_queue(1, Arc::new(EchoExecutor), 8).expect("queue");
        let req = JobRequest::new(
            "image.resize",
            vec!["a.png".into()],
            "out",
            serde_json::json!({}),
        )
        .expect("request");
        let id = req.id.clone();
        assert!(queue.enqueue(req.clone()).expect("enqueue"));
        assert!(!queue.enqueue(req.clone()).expect("idempotent"));
        assert!(queue.cancel(&id).expect("cancel"));
        let mut saw_canceled = false;
        for _ in 0..6 {
            if let Ok(Some(item)) =
                tokio::time::timeout(std::time::Duration::from_secs(2), progress.recv()).await
            {
                if item.status == JobStatus::Canceled {
                    saw_canceled = true;
                    break;
                }
            }
        }
        assert!(saw_canceled);
        assert_eq!(queue.resume(vec![req]).expect("resume"), 0);
    }

    #[test]
    fn request_validates_tool_and_inputs() {
        assert!(
            JobRequest::new(
                "unknown.tool",
                vec!["a".into()],
                "out",
                serde_json::json!({})
            )
            .is_err()
        );
        assert!(JobRequest::new("video.convert", vec![], "out", serde_json::json!({})).is_err());
        assert!(
            JobRequest::new("video.convert", vec!["a".into()], "", serde_json::json!({})).is_err()
        );
        // Frozen catalog: these two tools take no file inputs (manual content
        // / UTF-8 TXT batch for code.generate; screen target for capture.record).
        assert!(
            JobRequest::new(
                "code.generate",
                vec![],
                "out",
                serde_json::json!({"content": "abc"})
            )
            .is_ok()
        );
        assert!(JobRequest::new("capture.record", vec![], "out", serde_json::json!({})).is_ok());
    }
}
