//! Task registry and await/list/cancel tools.
//!
//! Provides a `TaskRegistry` for managing async tasks and three tools:
//! - `AwaitTool`: wait for a task to complete
//! - `ListTool`: list all tasks with their status
//! - `CancelTool`: cancel a running task

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use anyhow::Result;
use async_trait::async_trait;
use serde_json::json;
use tokio::sync::Mutex;
use tokio::time::{Duration, sleep};
use tokio_util::sync::CancellationToken;

use super::{Tool, ToolResult};

// ── TaskStatus ──────────────────────────────────────────────────────────────

/// Status of a registered task.
#[derive(Debug, Clone, PartialEq)]
pub enum TaskStatus {
    /// Task is currently running.
    Running,
    /// Task completed successfully.
    Completed,
    /// Task was cancelled.
    Cancelled,
    /// Task failed with an error message.
    Failed(String),
}

impl fmt::Display for TaskStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TaskStatus::Running => write!(f, "running"),
            TaskStatus::Completed => write!(f, "completed"),
            TaskStatus::Cancelled => write!(f, "cancelled"),
            TaskStatus::Failed(_) => write!(f, "failed"),
        }
    }
}

// ── TaskHandle ─────────────────────────────────────────────────────────────

/// Handle to a registered task.
#[derive(Debug, Clone)]
pub struct TaskHandle {
    /// Unique task identifier.
    pub id: String,
    /// Current status of the task.
    pub status: TaskStatus,
    /// Timestamp when the task was registered.
    pub started_at: Instant,
    /// Cancellation token for the task.
    pub cancel_token: CancellationToken,
}

// ── TaskRegistry ───────────────────────────────────────────────────────────

/// Registry for managing async tasks.
///
/// Thread-safe via `Arc<tokio::sync::Mutex<HashMap>>`.  All public async
/// methods are safe to call concurrently from multiple tasks.
pub struct TaskRegistry {
    inner: Arc<Mutex<HashMap<String, TaskHandle>>>,
    next_id: AtomicU64,
}

impl TaskRegistry {
    /// Create a new empty registry.
    ///
    /// The first registered task will be assigned ID `task-1`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            next_id: AtomicU64::new(1),
        }
    }

    /// Register a new task and return its ID and cancellation token.
    ///
    /// The task starts in `Running` status.  The caller should use the
    /// returned `CancellationToken` to cooperatively check for cancellation.
    ///
    /// # Safety
    /// No additional safety concerns beyond the general tool safety guarantee.
    ///
    /// # Errors
    /// This method never errors.
    ///
    /// # Panics
    /// Never panics.
    pub async fn register(&self) -> (String, CancellationToken) {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let id_str = format!("task-{id}");
        let cancel_token = CancellationToken::new();
        let handle = TaskHandle {
            id: id_str.clone(),
            status: TaskStatus::Running,
            started_at: Instant::now(),
            cancel_token: cancel_token.clone(),
        };
        self.inner.lock().await.insert(id_str.clone(), handle);
        (id_str, cancel_token)
    }

    /// Get a handle by task ID.
    ///
    /// Returns `None` if no task with the given ID exists.
    ///
    /// # Safety
    /// No additional safety concerns beyond the general tool safety guarantee.
    ///
    /// # Errors
    /// This method never errors.
    ///
    /// # Panics
    /// Never panics.
    pub async fn get(&self, id: &str) -> Option<TaskHandle> {
        self.inner.lock().await.get(id).cloned()
    }

    /// List all registered task handles.
    ///
    /// Returns a `Vec` containing both active and completed tasks.
    ///
    /// # Safety
    /// No additional safety concerns beyond the general tool safety guarantee.
    ///
    /// # Errors
    /// This method never errors.
    ///
    /// # Panics
    /// Never panics.
    pub async fn list(&self) -> Vec<TaskHandle> {
        self.inner.lock().await.values().cloned().collect()
    }

    /// Cancel a running task.
    ///
    /// Triggers the task's `CancellationToken` and marks its status as
    /// `Cancelled`.
    ///
    /// Returns `true` if the task was found and was actually running.
    /// Returns `false` if the task was not found or was already in a
    /// terminal state (Completed, Cancelled, or Failed).
    ///
    /// # Safety
    /// No additional safety concerns beyond the general tool safety guarantee.
    ///
    /// # Errors
    /// This method never errors.
    ///
    /// # Panics
    /// Never panics.
    pub async fn cancel(&self, id: &str) -> bool {
        let mut map = self.inner.lock().await;
        if let Some(handle) = map.get_mut(id) {
            if handle.status == TaskStatus::Running {
                handle.cancel_token.cancel();
                handle.status = TaskStatus::Cancelled;
                true
            } else {
                false
            }
        } else {
            false
        }
    }

    /// Mark a task as completed.
    ///
    /// This is a no-op if no task with the given ID exists.
    ///
    /// # Safety
    /// No additional safety concerns beyond the general tool safety guarantee.
    ///
    /// # Errors
    /// This method never errors.
    ///
    /// # Panics
    /// Never panics.
    pub async fn mark_completed(&self, id: &str) {
        let mut map = self.inner.lock().await;
        if let Some(handle) = map.get_mut(id) {
            handle.status = TaskStatus::Completed;
        }
    }

    /// Mark a task as failed with an error message.
    ///
    /// This is a no-op if no task with the given ID exists.
    ///
    /// # Safety
    /// No additional safety concerns beyond the general tool safety guarantee.
    ///
    /// # Errors
    /// This method never errors.
    ///
    /// # Panics
    /// Never panics.
    pub async fn mark_failed(&self, id: &str, error: String) {
        let mut map = self.inner.lock().await;
        if let Some(handle) = map.get_mut(id) {
            handle.status = TaskStatus::Failed(error);
        }
    }
}

impl Default for TaskRegistry {
    fn default() -> Self {
        Self::new()
    }
}

// ── AwaitTool ──────────────────────────────────────────────────────────────

/// Tool to wait for a task to complete.
///
/// Polls the task registry until the task reaches a terminal state or the
/// configured timeout elapses.
pub struct AwaitTool {
    registry: Arc<TaskRegistry>,
}

impl AwaitTool {
    /// Create a new `AwaitTool` with a shared registry.
    #[must_use]
    pub fn new(registry: Arc<TaskRegistry>) -> Self {
        Self { registry }
    }
}

#[async_trait]
impl Tool for AwaitTool {
    fn name(&self) -> &'static str {
        "await"
    }

    fn description(&self) -> &'static str {
        "Wait for a task to complete. Polls the task status until it finishes or times out."
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "task_id": {
                    "type": "string",
                    "description": "Task ID to wait for"
                },
                "timeout_secs": {
                    "type": "integer",
                    "description": "Timeout in seconds",
                    "default": 30
                }
            },
            "required": ["task_id"]
        })
    }

    fn parallel_safe(&self) -> bool {
        false
    }

    /// Wait for a task to finish.
    ///
    /// # Safety
    /// Implementor guarantees the `execute` method will not panic.
    ///
    /// # Errors
    /// - Returns `ToolResult::Error` if the `task_id` is invalid.
    /// - Returns `ToolResult::Error` if the task times out.
    /// - Returns `ToolResult::Error` if the task was cancelled or failed.
    ///
    /// # Panics
    /// Never panics.
    async fn execute(&self, args: serde_json::Value) -> Result<ToolResult> {
        let task_id = args["task_id"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("missing required parameter: task_id"))?
            .to_string();
        let timeout_secs = args
            .get("timeout_secs")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(30);

        // Validate task exists
        if self.registry.get(&task_id).await.is_none() {
            return Ok(ToolResult::error(format!("invalid task id: {task_id}")));
        }

        let start = Instant::now();
        let timeout = Duration::from_secs(timeout_secs);
        let poll_interval = Duration::from_millis(100);

        loop {
            if start.elapsed() >= timeout {
                return Ok(ToolResult::error(format!(
                    "task {task_id} timed out after {timeout_secs}s"
                )));
            }

            // Reload handle to get the latest status
            match self.registry.get(&task_id).await {
                Some(h) => match h.status {
                    TaskStatus::Running => {
                        sleep(poll_interval).await;
                    }
                    TaskStatus::Completed => {
                        return Ok(ToolResult::completed(format!("task {task_id} completed")));
                    }
                    TaskStatus::Cancelled => {
                        return Ok(ToolResult::error(format!("task {task_id} was cancelled")));
                    }
                    TaskStatus::Failed(ref e) => {
                        return Ok(ToolResult::error(format!("task {task_id} failed: {e}")));
                    }
                },
                None => {
                    return Ok(ToolResult::error(format!("task {task_id} not found")));
                }
            }
        }
    }
}

// ── ListTool ───────────────────────────────────────────────────────────────

/// Tool to list all registered tasks.
///
/// Returns a JSON array of `{id, status, started_at_secs}` for every task.
pub struct ListTool {
    registry: Arc<TaskRegistry>,
}

impl ListTool {
    /// Create a new `ListTool` with a shared registry.
    #[must_use]
    pub fn new(registry: Arc<TaskRegistry>) -> Self {
        Self { registry }
    }
}

#[async_trait]
impl Tool for ListTool {
    fn name(&self) -> &'static str {
        "list"
    }

    fn description(&self) -> &'static str {
        "List all registered tasks with their status and elapsed time."
    }

    fn parameters(&self) -> serde_json::Value {
        json!({"type": "object", "properties": {}})
    }

    fn parallel_safe(&self) -> bool {
        true
    }

    /// List all tasks.
    ///
    /// # Safety
    /// Implementor guarantees the `execute` method will not panic.
    ///
    /// # Errors
    /// Returns `ToolResult::Error` if JSON serialization of the task list
    /// fails (e.g. due to a system time anomaly).
    ///
    /// # Panics
    /// Never panics.
    async fn execute(&self, _args: serde_json::Value) -> Result<ToolResult> {
        let tasks = self.registry.list().await;
        let task_list: Vec<serde_json::Value> = tasks
            .iter()
            .map(|t| {
                json!({
                    "id": t.id,
                    "status": t.status.to_string(),
                    "started_at_secs": t.started_at.elapsed().as_secs_f64(),
                })
            })
            .collect();
        let json_str = serde_json::to_string(&task_list)?;
        Ok(ToolResult::completed(json_str))
    }
}

// ── CancelTool ─────────────────────────────────────────────────────────────

/// Tool to cancel a running task.
///
/// Triggers the task's `CancellationToken` and marks it as `Cancelled`.
pub struct CancelTool {
    registry: Arc<TaskRegistry>,
}

impl CancelTool {
    /// Create a new `CancelTool` with a shared registry.
    #[must_use]
    pub fn new(registry: Arc<TaskRegistry>) -> Self {
        Self { registry }
    }
}

#[async_trait]
impl Tool for CancelTool {
    fn name(&self) -> &'static str {
        "cancel"
    }

    fn description(&self) -> &'static str {
        "Cancel a running task by its task ID."
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "task_id": {
                    "type": "string",
                    "description": "Task ID to cancel"
                }
            },
            "required": ["task_id"]
        })
    }

    fn parallel_safe(&self) -> bool {
        false
    }

    /// Cancel a running task.
    ///
    /// # Safety
    /// Implementor guarantees the `execute` method will not panic.
    ///
    /// # Errors
    /// Returns `ToolResult::Error` if the `task_id` is invalid or the task
    /// is already in a terminal state.
    ///
    /// # Panics
    /// Never panics.
    async fn execute(&self, args: serde_json::Value) -> Result<ToolResult> {
        let task_id = args["task_id"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("missing required parameter: task_id"))?;

        if self.registry.cancel(task_id).await {
            Ok(ToolResult::completed("task cancelled"))
        } else {
            Ok(ToolResult::error("invalid task id"))
        }
    }
}
