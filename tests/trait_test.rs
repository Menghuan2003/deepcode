use anyhow::Result;
use async_trait::async_trait;
use retrace::tools::{Tool, ToolResult};
use serde_json::json;

struct EchoTool;

#[async_trait]
impl Tool for EchoTool {
    fn name(&self) -> &'static str {
        "echo"
    }

    fn description(&self) -> &'static str {
        "Echoes back the input"
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "message": {"type": "string"}
            }
        })
    }

    async fn execute(&self, args: serde_json::Value) -> Result<ToolResult> {
        Ok(ToolResult::completed(
            args["message"].as_str().unwrap_or("no message"),
        ))
    }

    fn parallel_safe(&self) -> bool {
        true
    }

    fn metadata(&self) -> &'static str {
        r#"{"version":1}"#
    }
}

struct DefaultTool;

#[async_trait]
impl Tool for DefaultTool {
    fn name(&self) -> &'static str {
        "default"
    }

    fn description(&self) -> &'static str {
        "Default tool for testing default trait methods"
    }

    fn parameters(&self) -> serde_json::Value {
        json!({"type": "object", "properties": {}})
    }

    async fn execute(&self, _args: serde_json::Value) -> Result<ToolResult> {
        Ok(ToolResult::completed("default"))
    }
}

#[tokio::test]
async fn tool_trait_can_be_implemented() {
    let tool = EchoTool;
    assert_eq!(tool.name(), "echo");
    assert!(!tool.description().is_empty());

    let result = tool.execute(json!({"message": "hello"})).await.unwrap();
    assert!(result.success);
    assert_eq!(result.content.as_deref(), Some("hello"));
}

#[test]
fn tool_parameters_returns_valid_json_schema() {
    let tool = EchoTool;
    let params = tool.parameters();
    assert_eq!(params["type"], "object");
    assert!(params["properties"]["message"]["type"] == "string");
}

#[test]
fn tool_parallel_safe_defaults_to_false() {
    let tool = DefaultTool;
    assert!(!tool.parallel_safe());
}

#[test]
fn tool_metadata_defaults_to_empty_json() {
    let tool = DefaultTool;
    assert_eq!(tool.metadata(), "{}");
}

#[test]
fn echo_tool_parallel_safe_returns_true() {
    let tool = EchoTool;
    assert!(tool.parallel_safe());
}

#[test]
fn echo_tool_metadata_returns_version_json() {
    let tool = EchoTool;
    assert_eq!(tool.metadata(), r#"{"version":1}"#);
}
