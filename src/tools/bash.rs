//! Bash tool — 执行 Shell 命令。
//!
//! 支持同步（`auto_await=true`）和异步（`auto_await=false`）两种执行模式。
//! 输出超过 50 KB 时会被截断，完整输出保存到 `~/.retrace/retrace/bash/<ts>.txt`。

use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use async_trait::async_trait;
use serde_json::json;
use tokio::process::Command;
use tokio::time::{Duration, timeout};

use crate::tools::task::TaskRegistry;
use crate::tools::truncate::format_continuation_hint_bytes;
use crate::tools::{Tool, ToolResult};

/// 最大输出字节数（50 KB），超过此值会被截断。
const MAX_OUTPUT_BYTES: usize = 50 * 1024;

/// Bash 工具 —— 执行 Shell 命令并返回输出。
pub struct Bash {
    registry: Arc<TaskRegistry>,
}

impl Bash {
    /// 创建一个新的 `Bash` 工具。
    ///
    /// # Safety
    /// 无额外安全约束。
    ///
    /// # Errors
    /// 从不返回错误。
    ///
    /// # Panics
    /// 从不 panic。
    #[must_use]
    pub fn new(registry: Arc<TaskRegistry>) -> Self {
        Self { registry }
    }

    /// 同步执行命令：阻塞直到完成或超时。
    async fn execute_sync(
        &self,
        command: &str,
        timeout_secs: u64,
        workdir: Option<String>,
    ) -> Result<ToolResult> {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", command])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        if let Some(dir) = &workdir {
            cmd.current_dir(dir);
        }

        let output = match timeout(Duration::from_secs(timeout_secs), cmd.output()).await {
            Ok(Ok(output)) => output,
            Ok(Err(e)) => {
                tracing::debug!("bash command failed to spawn: {e}");
                return Ok(ToolResult::error(format!("failed to spawn command: {e}")));
            }
            Err(_) => {
                tracing::debug!("bash command timed out after {timeout_secs}s");
                return Ok(ToolResult::error(format!(
                    "command timed out after {timeout_secs}s"
                )));
            }
        };

        let raw = [&output.stdout[..], &output.stderr[..]].concat();
        let output_str = String::from_utf8_lossy(&raw);
        let exit_code = output.status.code().unwrap_or(-1);
        let content = Self::format_output(&output_str, exit_code, output.status.success());

        if output.status.success() {
            Ok(ToolResult::completed(content))
        } else {
            Ok(ToolResult::error(content))
        }
    }

    /// 异步执行命令：立即返回 `Pending`，后台等待完成。
    async fn execute_async(
        &self,
        command: &str,
        timeout_secs: u64,
        workdir: Option<String>,
    ) -> Result<ToolResult> {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", command])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        if let Some(dir) = &workdir {
            cmd.current_dir(dir);
        }

        let child = match cmd.spawn() {
            Ok(child) => child,
            Err(e) => {
                tracing::debug!("bash command failed to spawn: {e}");
                return Ok(ToolResult::error(format!("failed to spawn command: {e}")));
            }
        };

        let (task_id, cancel_token) = self.registry.register().await;
        let registry_clone = Arc::clone(&self.registry);
        let tid = task_id.clone();
        let timeout_dur = Duration::from_secs(timeout_secs);

        tokio::spawn(async move {
            tokio::select! {
                () = cancel_token.cancelled() => {
                    // CancelTool 已更新 registry 状态为 Cancelled，
                    // child 被 drop 时 kill_on_drop 会杀死进程。
                }
                () = tokio::time::sleep(timeout_dur) => {
                    // child 被 drop 时 kill_on_drop 会杀死进程。
                    registry_clone.mark_failed(
                        &tid,
                        format!("command timed out after {}s", timeout_dur.as_secs()),
                    ).await;
                }
                output = child.wait_with_output() => {
                    match output {
                        Ok(output) => {
                            let raw = [&output.stdout[..], &output.stderr[..]].concat();
                            let output_str = String::from_utf8_lossy(&raw);
                            let exit_code = output.status.code().unwrap_or(-1);
                            let content = Self::format_output(
                                &output_str,
                                exit_code,
                                output.status.success(),
                            );

                            if output.status.success() {
                                registry_clone.mark_completed(&tid).await;
                            } else {
                                registry_clone.mark_failed(&tid, content).await;
                            }
                        }
                        Err(e) => {
                            registry_clone.mark_failed(
                                &tid,
                                format!("process error: {e}"),
                            ).await;
                        }
                    }
                }
            }
        });

        Ok(ToolResult::pending(task_id))
    }

    /// 格式化输出字符串：包含退出码和截断信息。
    fn format_output(output_str: &str, exit_code: i32, success: bool) -> String {
        let is_large = output_str.len() > MAX_OUTPUT_BYTES;

        let content = if is_large {
            let path = save_output_to_file(output_str);
            format_tail_preview(output_str, &path)
        } else {
            output_str.to_string()
        };

        if success {
            content
        } else {
            format!("Exit code: {exit_code}\n{content}")
        }
    }
}

#[async_trait]
impl Tool for Bash {
    fn name(&self) -> &'static str {
        "bash"
    }

    fn description(&self) -> &'static str {
        "Execute a shell command and return the output."
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "command": {
                    "type": "string",
                    "description": "Shell command to execute"
                },
                "timeout": {
                    "type": "integer",
                    "default": 120,
                    "description": "Timeout in seconds"
                },
                "workdir": {
                    "type": "string",
                    "description": "Working directory"
                },
                "auto_await": {
                    "type": "boolean",
                    "default": false,
                    "description": "Wait for completion"
                },
                "sandbox": {
                    "type": "boolean",
                    "default": false,
                    "description": "Enable sandbox (reserved)"
                }
            },
            "required": ["command"]
        })
    }

    fn parallel_safe(&self) -> bool {
        false
    }

    /// 执行 Shell 命令。
    ///
    /// # Safety
    /// 实现保证 `execute` 方法不会 panic。
    ///
    /// # Errors
    /// - 如果 `command` 参数缺失或为空，返回错误。
    /// - 如果命令无法启动（例如 `sh` 不存在），返回错误。
    /// - 如果命令超时，返回错误。
    /// - 对于 `auto_await=true`，如果命令退出码非零，返回 `error` 结果。
    ///
    /// # Panics
    /// 从不 panic。
    async fn execute(&self, args: serde_json::Value) -> Result<ToolResult> {
        let command = args["command"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("missing required parameter: command"))?;

        if command.trim().is_empty() {
            return Ok(ToolResult::error("command must not be empty"));
        }

        let timeout_secs = args
            .get("timeout")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(120);
        // 避免 timeout=0 导致立即超时，0 视为使用默认值
        let timeout_secs = if timeout_secs == 0 { 120 } else { timeout_secs };

        let workdir = args
            .get("workdir")
            .and_then(|v| v.as_str())
            .map(std::string::ToString::to_string);

        let auto_await = args
            .get("auto_await")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);

        // TODO: sandbox integration
        let _sandbox = args
            .get("sandbox")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);

        if auto_await {
            self.execute_sync(command, timeout_secs, workdir).await
        } else {
            self.execute_async(command, timeout_secs, workdir).await
        }
    }
}

/// 获取输出目录，按需创建。
fn output_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    let dir = PathBuf::from(home).join(".retrace/retrace/bash");
    std::fs::create_dir_all(&dir).ok();
    dir
}

/// 将完整输出保存到文件，返回文件路径。
fn save_output_to_file(output: &str) -> PathBuf {
    let dir = output_dir();
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let path = dir.join(format!("{ts}.txt"));
    if let Err(e) = std::fs::write(&path, output) {
        tracing::warn!("failed to save bash output to {}: {e}", path.display());
    }
    path
}

/// 生成尾部预览及截断提示，附完整文件路径。
fn format_tail_preview(output: &str, saved_path: &std::path::Path) -> String {
    let total = output.len();
    let tail_start = total.saturating_sub(MAX_OUTPUT_BYTES);
    let boundary = output.floor_char_boundary(tail_start);
    let tail = &output[boundary..];
    let not_shown = boundary;
    let hint = format_continuation_hint_bytes(not_shown);
    format!(
        "{tail}\n{hint}\n(full output saved to {})",
        saved_path.display()
    )
}
