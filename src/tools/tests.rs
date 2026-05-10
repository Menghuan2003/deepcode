use super::*;
use anyhow::Result;
use async_trait::async_trait;
use serde_json::json;

struct EchoTool;

#[async_trait]
impl Tool for EchoTool {
    fn name(&self) -> &str {
        "echo"
    }

    fn description(&self) -> &str {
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

    async fn execute(&self, args: serde_json::Value) -> Result<String> {
        Ok(args["message"].as_str().unwrap_or("no message").to_string())
    }
}

#[tokio::test]
async fn tool_trait_can_be_implemented() {
    let tool = EchoTool;
    assert_eq!(tool.name(), "echo");
    assert!(tool.description().len() > 0);

    let result = tool.execute(json!({"message": "hello"})).await.unwrap();
    assert_eq!(result, "hello");
}

#[test]
fn tool_parameters_returns_valid_json_schema() {
    let tool = EchoTool;
    let params = tool.parameters();
    assert_eq!(params["type"], "object");
    assert!(params["properties"]["message"]["type"] == "string");
}
