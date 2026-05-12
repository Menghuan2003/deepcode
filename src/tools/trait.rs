use anyhow::Result;
use async_trait::async_trait;

use super::ToolResult;

/// Tool 是所有工具必须实现的接口。
///
/// # Safety
/// 实现者必须保证 `execute` 方法不会 panic。
#[async_trait]
pub trait Tool: Send + Sync {
    /// 工具名称，用于 LLM 识别和调度。
    fn name(&self) -> &str;

    /// 工具描述，供 LLM 理解工具用途。
    fn description(&self) -> &str;

    /// 参数 JSON Schema。
    fn parameters(&self) -> serde_json::Value;

    /// 执行工具，传入 JSON 参数，返回 `ToolResult`。
    ///
    /// # Errors
    /// 参数解析失败或工具执行失败时返回错误。
    async fn execute(&self, args: serde_json::Value) -> Result<ToolResult>;

    /// 工具是否支持并行执行。
    /// 默认返回 `false`，表示不支持并行执行。
    fn parallel_safe(&self) -> bool {
        false
    }

    /// 工具元数据，返回 JSON 字符串。
    /// 默认返回 `"{}"`，表示无元数据。
    fn metadata(&self) -> &'static str {
        "{}"
    }
}
