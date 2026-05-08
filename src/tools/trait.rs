use anyhow::Result;
use async_trait::async_trait;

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

    /// 执行工具，传入 JSON 参数，返回结果字符串。
    ///
    /// # Errors
    /// 参数解析失败或工具执行失败时返回错误。
    async fn execute(&self, args: serde_json::Value) -> Result<String>;
}
