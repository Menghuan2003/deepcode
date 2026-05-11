use std::sync::Arc;
use std::time::Duration;

use retrace::tools::task::{AwaitTool, CancelTool, ListTool, TaskRegistry, TaskStatus};
use retrace::tools::{Tool, ToolStatus};
use serde_json::json;
use tokio::time::sleep;

// ── TaskRegistry Tests ─────────────────────────────────────────────────────

#[tokio::test]
async fn register_task_returns_unique_id() {
    let registry = TaskRegistry::new();
    let (id1, _) = registry.register().await;
    let (id2, _) = registry.register().await;
    assert_ne!(id1, id2);
    assert!(id1.starts_with("task-"));
    assert!(id2.starts_with("task-"));
}

#[tokio::test]
async fn get_task_returns_correct_status() {
    let registry = TaskRegistry::new();
    let (id, _) = registry.register().await;
    let handle = registry.get(&id).await;
    assert!(handle.is_some());
    assert_eq!(handle.unwrap().status, TaskStatus::Running);
}

#[tokio::test]
async fn list_tasks_shows_all() {
    let registry = TaskRegistry::new();
    let (id1, _) = registry.register().await;
    let (id2, _) = registry.register().await;
    let (id3, _) = registry.register().await;

    let all = registry.list().await;
    assert_eq!(all.len(), 3);

    let ids: Vec<&str> = all.iter().map(|h| h.id.as_str()).collect();
    assert!(ids.contains(&id1.as_str()));
    assert!(ids.contains(&id2.as_str()));
    assert!(ids.contains(&id3.as_str()));
}

#[tokio::test]
async fn cancel_task_kills_and_marks() {
    let registry = TaskRegistry::new();
    let (id, _) = registry.register().await;
    assert!(registry.cancel(&id).await);

    let handle = registry.get(&id).await.unwrap();
    assert_eq!(handle.status, TaskStatus::Cancelled);
}

#[tokio::test]
async fn cancel_completed_task_noop() {
    let registry = TaskRegistry::new();
    let (id, _) = registry.register().await;
    registry.mark_completed(&id).await;

    // cancel() returns false because the task was already completed
    assert!(!registry.cancel(&id).await);

    // Status remains Completed
    let handle = registry.get(&id).await.unwrap();
    assert_eq!(handle.status, TaskStatus::Completed);
}

#[tokio::test]
async fn multiple_tasks_independent() {
    let registry = TaskRegistry::new();
    let (id1, _) = registry.register().await;
    let (id2, _) = registry.register().await;
    let (id3, _) = registry.register().await;

    // Cancel the middle one
    assert!(registry.cancel(&id2).await);

    // id2 should be Cancelled
    assert_eq!(
        registry.get(&id2).await.unwrap().status,
        TaskStatus::Cancelled
    );

    // id1 and id3 should still be Running
    assert_eq!(
        registry.get(&id1).await.unwrap().status,
        TaskStatus::Running
    );
    assert_eq!(
        registry.get(&id3).await.unwrap().status,
        TaskStatus::Running
    );

    // Total count should still be 3
    assert_eq!(registry.list().await.len(), 3);
}

#[tokio::test]
async fn task_registry_thread_safe() {
    let registry = Arc::new(TaskRegistry::new());
    let mut handles = Vec::new();

    for _ in 0..10 {
        let reg = Arc::clone(&registry);
        handles.push(tokio::spawn(async move {
            let (id, _) = reg.register().await;
            let handle = reg.get(&id).await;
            assert!(handle.is_some());
            assert_eq!(handle.unwrap().status, TaskStatus::Running);
        }));
    }

    for h in handles {
        h.await.expect("concurrent task should not panic");
    }

    assert_eq!(registry.list().await.len(), 10);
}

// ── AwaitTool Tests ────────────────────────────────────────────────────────

#[tokio::test]
async fn await_tool_waits_for_completion() {
    let registry = Arc::new(TaskRegistry::new());
    let tool = AwaitTool::new(Arc::clone(&registry));
    let (task_id, _) = registry.register().await;

    let reg_clone = Arc::clone(&registry);
    let tid = task_id.clone();
    tokio::spawn(async move {
        sleep(Duration::from_millis(50)).await;
        reg_clone.mark_completed(&tid).await;
    });

    let result = tool
        .execute(json!({"task_id": task_id, "timeout_secs": 5}))
        .await
        .expect("await tool should succeed");

    assert!(result.success);
    assert_eq!(result.status, ToolStatus::Completed);
}

#[tokio::test]
async fn await_tool_timeout() {
    let registry = Arc::new(TaskRegistry::new());
    let tool = AwaitTool::new(Arc::clone(&registry));
    let (task_id, _) = registry.register().await;

    // Don't mark completed — the tool should time out
    let result = tool
        .execute(json!({"task_id": task_id, "timeout_secs": 1}))
        .await
        .expect("await tool should return a result even on timeout");

    assert!(!result.success);
    assert_eq!(result.status, ToolStatus::Error);
    assert!(
        result
            .content
            .as_deref()
            .unwrap_or("")
            .contains("timed out")
    );
}

#[tokio::test]
async fn await_tool_invalid_id() {
    let registry = Arc::new(TaskRegistry::new());
    let tool = AwaitTool::new(Arc::clone(&registry));

    let result = tool
        .execute(json!({"task_id": "nonexistent", "timeout_secs": 1}))
        .await
        .expect("await tool should return a result for invalid id");

    assert!(!result.success);
    assert_eq!(result.status, ToolStatus::Error);
    assert!(
        result
            .content
            .as_deref()
            .unwrap_or("")
            .contains("invalid task id")
    );
}

// ── ListTool Tests ─────────────────────────────────────────────────────────

#[tokio::test]
async fn list_tool_empty() {
    let registry = Arc::new(TaskRegistry::new());
    let tool = ListTool::new(Arc::clone(&registry));

    let result = tool
        .execute(json!({}))
        .await
        .expect("list tool should succeed");

    assert!(result.success);
    let content = result.content.unwrap_or_default();
    let tasks: Vec<serde_json::Value> =
        serde_json::from_str(&content).expect("list output should be valid JSON");
    assert!(tasks.is_empty());
}

#[tokio::test]
async fn list_tool_with_tasks() {
    let registry = Arc::new(TaskRegistry::new());
    let tool = ListTool::new(Arc::clone(&registry));

    let (id1, _) = registry.register().await;
    let (_id2, _) = registry.register().await;
    registry.mark_completed(&id1).await;

    let result = tool
        .execute(json!({}))
        .await
        .expect("list tool should succeed");

    assert!(result.success);
    let content = result.content.unwrap_or_default();
    let tasks: Vec<serde_json::Value> =
        serde_json::from_str(&content).expect("list output should be valid JSON");
    assert_eq!(tasks.len(), 2);

    let statuses: Vec<&str> = tasks
        .iter()
        .map(|t| t["status"].as_str().unwrap_or(""))
        .collect();
    assert!(statuses.contains(&"completed"));
    assert!(statuses.contains(&"running"));
}

// ── CancelTool Tests ───────────────────────────────────────────────────────

#[tokio::test]
async fn cancel_tool_kills_task() {
    let registry = Arc::new(TaskRegistry::new());
    let tool = CancelTool::new(Arc::clone(&registry));
    let (task_id, _) = registry.register().await;

    let result = tool
        .execute(json!({"task_id": task_id}))
        .await
        .expect("cancel tool should succeed");

    assert!(result.success);
    assert_eq!(result.content.as_deref(), Some("task cancelled"));

    // Verify the task is actually cancelled in the registry
    let handle = registry.get(&task_id).await.unwrap();
    assert_eq!(handle.status, TaskStatus::Cancelled);
}

#[tokio::test]
async fn cancel_tool_invalid_id() {
    let registry = Arc::new(TaskRegistry::new());
    let tool = CancelTool::new(Arc::clone(&registry));

    let result = tool
        .execute(json!({"task_id": "nonexistent"}))
        .await
        .expect("cancel tool should return a result for invalid id");

    assert!(!result.success);
    assert_eq!(result.status, ToolStatus::Error);
    assert_eq!(result.content.as_deref(), Some("invalid task id"));
}
