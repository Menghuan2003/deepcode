use std::sync::Arc;

use retrace::tools::bash::Bash;
use retrace::tools::task::{AwaitTool, CancelTool, TaskRegistry};
use retrace::tools::{Tool, ToolStatus};
use serde_json::json;
use tempfile::tempdir;

// ═══════════════════════════════════════════════════════════════════════════════
// A) Basic Execution Tests
// ═══════════════════════════════════════════════════════════════════════════════

#[tokio::test]
async fn bash_simple_echo() {
    let registry = Arc::new(TaskRegistry::new());
    let tool = Bash::new(Arc::clone(&registry));

    let result = tool
        .execute(json!({"command": "echo hello", "auto_await": true}))
        .await
        .expect("bash execute should succeed");

    assert!(result.success);
    assert_eq!(result.status, ToolStatus::Completed);
    let content = result.content.unwrap_or_default();
    assert!(
        content.contains("hello"),
        "output should contain 'hello', got: {content:?}"
    );
}

#[tokio::test]
async fn bash_stderr_captured() {
    let registry = Arc::new(TaskRegistry::new());
    let tool = Bash::new(Arc::clone(&registry));

    let result = tool
        .execute(json!({"command": "echo error >&2", "auto_await": true}))
        .await
        .expect("bash execute should succeed");

    assert!(result.success);
    let content = result.content.unwrap_or_default();
    assert!(
        content.contains("error"),
        "stderr output should be merged, got: {content:?}"
    );
}

#[tokio::test]
async fn bash_exit_code_nonzero() {
    let registry = Arc::new(TaskRegistry::new());
    let tool = Bash::new(Arc::clone(&registry));

    let result = tool
        .execute(json!({"command": "exit 1", "auto_await": true}))
        .await
        .expect("bash execute should return a result");

    assert!(!result.success, "non-zero exit should be success=false");
    let content = result.content.unwrap_or_default();
    assert!(
        content.contains("Exit code"),
        "should mention exit code, got: {content:?}"
    );
    assert!(
        content.contains("1"),
        "should contain exit code 1, got: {content:?}"
    );
}

#[tokio::test]
async fn bash_command_not_found() {
    let registry = Arc::new(TaskRegistry::new());
    let tool = Bash::new(Arc::clone(&registry));

    let result = tool
        .execute(json!({"command": "nonexistent_cmd_xyz789", "auto_await": true}))
        .await
        .expect("bash execute should return a result");

    assert!(!result.success);
    let content = result.content.unwrap_or_default();
    assert!(
        content.contains("not found")
            || content.contains("not_found")
            || content.contains("未找到"),
        "should mention 'not found', got: {content:?}"
    );
}

#[tokio::test]
async fn bash_empty_command() {
    let registry = Arc::new(TaskRegistry::new());
    let tool = Bash::new(Arc::clone(&registry));

    let result = tool
        .execute(json!({"command": ""}))
        .await
        .expect("bash execute should return a result");

    assert!(!result.success);
    assert_eq!(result.status, ToolStatus::Error);
}

#[tokio::test]
async fn bash_timeout() {
    let registry = Arc::new(TaskRegistry::new());
    let tool = Bash::new(Arc::clone(&registry));

    let result = tool
        .execute(json!({"command": "sleep 10", "timeout": 1, "auto_await": true}))
        .await
        .expect("bash execute should return a result on timeout");

    assert!(!result.success);
    let content = result.content.unwrap_or_default();
    assert!(
        content.contains("timed out") || content.contains("timeout"),
        "should mention timeout, got: {content:?}"
    );
}

// ═══════════════════════════════════════════════════════════════════════════════
// B) Async / auto_await Tests
// ═══════════════════════════════════════════════════════════════════════════════

#[tokio::test]
async fn bash_auto_await_true() {
    let registry = Arc::new(TaskRegistry::new());
    let tool = Bash::new(Arc::clone(&registry));

    let result = tool
        .execute(json!({"command": "echo hello", "auto_await": true}))
        .await
        .expect("bash execute should succeed");

    assert!(result.success);
    assert_eq!(result.status, ToolStatus::Completed);
    let content = result.content.unwrap_or_default();
    assert!(
        content.contains("hello"),
        "output should contain 'hello', got: {content:?}"
    );
}

#[tokio::test]
async fn bash_auto_await_false() {
    let registry = Arc::new(TaskRegistry::new());
    let tool = Bash::new(Arc::clone(&registry));

    let result = tool
        .execute(json!({"command": "echo hello", "auto_await": false}))
        .await
        .expect("bash execute should succeed");

    assert!(!result.success);
    assert_eq!(result.status, ToolStatus::Pending);
    let task_id = result
        .task_id
        .as_deref()
        .expect("pending result should have task_id")
        .to_string();

    // Verify completion via AwaitTool
    let await_tool = AwaitTool::new(Arc::clone(&registry));
    let await_result = await_tool
        .execute(json!({"task_id": task_id, "timeout_secs": 10}))
        .await
        .expect("await tool should succeed");

    assert!(await_result.success);
    assert_eq!(await_result.status, ToolStatus::Completed);
}

#[tokio::test]
async fn bash_cancel_via_cancel_tool() {
    let registry = Arc::new(TaskRegistry::new());
    let tool = Bash::new(Arc::clone(&registry));

    let result = tool
        .execute(json!({"command": "sleep 30", "auto_await": false, "timeout": 60}))
        .await
        .expect("bash execute should succeed");

    assert_eq!(result.status, ToolStatus::Pending);
    let task_id = result
        .task_id
        .as_deref()
        .expect("pending result should have task_id")
        .to_string();

    // Cancel via CancelTool
    let cancel_tool = CancelTool::new(Arc::clone(&registry));
    let cancel_result = cancel_tool
        .execute(json!({"task_id": task_id}))
        .await
        .expect("cancel tool should succeed");

    assert!(cancel_result.success);
    assert_eq!(cancel_result.content.as_deref(), Some("task cancelled"));

    // Verify cancellation via AwaitTool
    let await_tool = AwaitTool::new(Arc::clone(&registry));
    let await_result = await_tool
        .execute(json!({"task_id": task_id, "timeout_secs": 5}))
        .await
        .expect("await tool should return a result");

    assert!(!await_result.success);
    assert_eq!(await_result.status, ToolStatus::Error);
    let content = await_result.content.unwrap_or_default();
    assert!(
        content.contains("cancelled"),
        "should mention cancellation, got: {content:?}"
    );
}

// ═══════════════════════════════════════════════════════════════════════════════
// C) Output Truncation Tests
// ═══════════════════════════════════════════════════════════════════════════════

#[tokio::test]
async fn bash_large_output_truncation() {
    let registry = Arc::new(TaskRegistry::new());
    let tool = Bash::new(Arc::clone(&registry));

    // Generate > 50KB of output
    let result = tool
        .execute(json!({"command": "yes x | head -c 60000", "timeout": 30, "auto_await": true}))
        .await
        .expect("bash execute should succeed");

    assert!(result.success, "large output command should succeed");
    let content = result.content.unwrap_or_default();

    // Should contain truncation info and file path
    assert!(
        content.contains("full output saved to"),
        "should mention saved file, got: {content:?}"
    );
    assert!(
        content.contains(".retrace/retrace/bash/"),
        "should mention output directory, got: {content:?}"
    );
}

#[tokio::test]
async fn bash_non_utf8_output_handled() {
    let registry = Arc::new(TaskRegistry::new());
    let tool = Bash::new(Arc::clone(&registry));

    // Output non-UTF-8 bytes; from_utf8_lossy should not panic
    let result = tool
        .execute(json!({"command": "printf '\\200\\201\\202'", "auto_await": true}))
        .await
        .expect("bash execute should not panic on non-utf8 output");

    let content = result.content.unwrap_or_default();
    // The lossy conversion should handle invalid bytes gracefully
    // The printf command produces bytes 0x80 0x81 0x82 (invalid UTF-8)
    // which get replaced with U+FFFD by from_utf8_lossy
    assert!(
        !content.is_empty() || !result.success,
        "should have content or a handled error, got content: {content:?}"
    );
}

// ═══════════════════════════════════════════════════════════════════════════════
// D) Workdir and Parameter Tests
// ═══════════════════════════════════════════════════════════════════════════════

#[tokio::test]
async fn bash_workdir() {
    let registry = Arc::new(TaskRegistry::new());
    let tool = Bash::new(Arc::clone(&registry));

    let dir = tempdir().expect("tempdir should succeed");
    let dir_str = dir.path().to_string_lossy().to_string();

    let result = tool
        .execute(json!({"command": "pwd", "workdir": dir_str, "auto_await": true}))
        .await
        .expect("bash execute should succeed");

    assert!(result.success);
    let content = result.content.unwrap_or_default();
    assert!(
        content.contains(&dir_str),
        "pwd should return working directory, got: {content:?}"
    );
}

#[tokio::test]
async fn bash_sandbox_disabled_default() {
    let registry = Arc::new(TaskRegistry::new());
    let tool = Bash::new(Arc::clone(&registry));

    // Verify parameters schema has sandbox defaulting to false
    let params = tool.parameters();
    assert_eq!(
        params["properties"]["sandbox"]["default"], false,
        "sandbox should default to false"
    );

    // Execute without sandbox param — should work fine
    let result = tool
        .execute(json!({"command": "echo ok", "auto_await": true}))
        .await
        .expect("bash execute should succeed without sandbox param");

    assert!(result.success);
    let content = result.content.unwrap_or_default();
    assert!(
        content.contains("ok"),
        "output should contain 'ok', got: {content:?}"
    );
}
