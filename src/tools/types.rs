use serde::{Deserialize, Serialize};
use std::fmt;

/// 工具执行状态。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ToolStatus {
    /// 执行完成。
    #[serde(rename = "completed")]
    Completed,
    /// 执行中（用于异步任务）。
    #[serde(rename = "pending")]
    Pending,
    /// 执行出错。
    #[serde(rename = "error")]
    Error,
}

impl fmt::Display for ToolStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ToolStatus::Completed => write!(f, "completed"),
            ToolStatus::Pending => write!(f, "pending"),
            ToolStatus::Error => write!(f, "error"),
        }
    }
}

/// 工具执行结果。
///
/// 包含执行状态、结果内容和异步任务信息。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ToolResult {
    /// 是否成功。
    pub success: bool,
    /// 执行状态。
    pub status: ToolStatus,
    /// 执行结果内容。
    pub content: Option<String>,
    /// 异步任务 ID（仅 `Pending` 状态时存在）。
    pub task_id: Option<String>,
}

impl ToolResult {
    /// 创建一个已完成的成功结果。
    ///
    /// # Examples
    /// ```
    /// use retrace::tools::ToolResult;
    /// let result = ToolResult::completed("done");
    /// assert!(result.success);
    /// assert_eq!(result.status, retrace::tools::ToolStatus::Completed);
    /// ```
    pub fn completed(content: impl Into<String>) -> Self {
        Self {
            success: true,
            status: ToolStatus::Completed,
            content: Some(content.into()),
            task_id: None,
        }
    }

    /// 创建一个待执行结果（异步任务）。
    ///
    /// # Examples
    /// ```
    /// use retrace::tools::ToolResult;
    /// let result = ToolResult::pending("task-123");
    /// assert!(!result.success);
    /// assert_eq!(result.status, retrace::tools::ToolStatus::Pending);
    /// ```
    pub fn pending(task_id: impl Into<String>) -> Self {
        Self {
            success: false,
            status: ToolStatus::Pending,
            content: None,
            task_id: Some(task_id.into()),
        }
    }

    /// 创建一个错误结果。
    ///
    /// # Examples
    /// ```
    /// use retrace::tools::ToolResult;
    /// let result = ToolResult::error("something went wrong");
    /// assert!(!result.success);
    /// assert_eq!(result.status, retrace::tools::ToolStatus::Error);
    /// ```
    pub fn error(msg: impl Into<String>) -> Self {
        Self {
            success: false,
            status: ToolStatus::Error,
            content: Some(msg.into()),
            task_id: None,
        }
    }

    /// 格式化输出为 LLM 可读的字符串。
    ///
    /// 根据不同状态生成对人类友好的描述文本。
    pub fn format_for_llm(&self) -> String {
        match self.status {
            ToolStatus::Completed => {
                format!(
                    "[Completed]\n{}",
                    self.content.as_deref().unwrap_or("(empty)")
                )
            }
            ToolStatus::Pending => {
                format!(
                    "[Pending] task_id: {}\n\nThe task has been submitted. Query the result later.",
                    self.task_id.as_deref().unwrap_or("unknown")
                )
            }
            ToolStatus::Error => {
                format!(
                    "[Error]\n{}",
                    self.content.as_deref().unwrap_or("(no error message)")
                )
            }
        }
    }
}

impl fmt::Display for ToolResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.format_for_llm())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
