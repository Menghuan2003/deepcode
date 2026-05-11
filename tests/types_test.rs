use retrace::tools::{ToolResult, ToolStatus};

#[test]
fn completed_returns_success_true_with_content() {
    let result = ToolResult::completed("hello world");
    assert!(result.success);
    assert_eq!(result.status, ToolStatus::Completed);
    assert_eq!(result.content.as_deref(), Some("hello world"));
    assert!(result.task_id.is_none());
}

#[test]
fn pending_returns_success_false_with_task_id() {
    let result = ToolResult::pending("task-456");
    assert!(!result.success);
    assert_eq!(result.status, ToolStatus::Pending);
    assert!(result.content.is_none());
    assert_eq!(result.task_id.as_deref(), Some("task-456"));
}

#[test]
fn error_returns_success_false_with_content() {
    let result = ToolResult::error("oops");
    assert!(!result.success);
    assert_eq!(result.status, ToolStatus::Error);
    assert_eq!(result.content.as_deref(), Some("oops"));
    assert!(result.task_id.is_none());
}

#[test]
fn format_for_llm_produces_readable_output() {
    let completed = ToolResult::completed("all good");
    let output = completed.format_for_llm();
    assert!(output.contains("Completed"));
    assert!(output.contains("all good"));

    let pending = ToolResult::pending("task-789");
    let output = pending.format_for_llm();
    assert!(output.contains("Pending"));
    assert!(output.contains("task-789"));

    let err = ToolResult::error("failed");
    let output = err.format_for_llm();
    assert!(output.contains("Error"));
    assert!(output.contains("failed"));
}

#[test]
fn tool_result_serializes_to_json() {
    let result = ToolResult::completed("done");
    let json = serde_json::to_string(&result).unwrap();
    assert!(json.contains("\"success\":true"));
    assert!(json.contains("\"status\":\"completed\""));
    assert!(json.contains("\"content\":\"done\""));
}

#[test]
fn tool_status_display() {
    assert_eq!(ToolStatus::Completed.to_string(), "completed");
    assert_eq!(ToolStatus::Pending.to_string(), "pending");
    assert_eq!(ToolStatus::Error.to_string(), "error");
}

#[test]
fn tool_result_display_delegates_to_format_for_llm() {
    let result = ToolResult::completed("test");
    let display = result.to_string();
    assert_eq!(display, result.format_for_llm());
}

#[test]
fn completed_with_empty_content() {
    let result = ToolResult::completed("");
    assert!(result.success);
    assert_eq!(result.status, ToolStatus::Completed);
    assert_eq!(result.content.as_deref(), Some(""));
}

#[test]
fn error_with_empty_message() {
    let result = ToolResult::error("");
    assert!(!result.success);
    assert_eq!(result.status, ToolStatus::Error);
    assert_eq!(result.content.as_deref(), Some(""));
}

#[test]
fn pending_task_id_roundtrip() {
    let task_id = "async-job-42";
    let result = ToolResult::pending(task_id);
    assert_eq!(result.task_id.as_deref(), Some(task_id));
    let json = serde_json::to_string(&result).unwrap();
    let deserialized: ToolResult = serde_json::from_str(&json).unwrap();
    assert_eq!(deserialized, result);
}
