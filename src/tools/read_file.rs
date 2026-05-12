//! `ReadFile` 工具：读取文件内容并以行号格式输出。
//!
//! 支持 BOM 剥离、行结尾归一化、二进制检测、偏移量定位和三段截断。

use anyhow::{Result, anyhow};
use async_trait::async_trait;
use serde_json::json;
use std::io;
use std::path::Path;
use tokio::fs;

use crate::tools::{Tool, ToolResult, encoding, truncate};

// ── Constants ──────────────────────────────────────────────────────────────────

/// 最大显示行数。
const MAX_LINES: usize = 2000;
/// 每行最大字符数。
const MAX_CHARS_PER_LINE: usize = 2000;
/// 最大总字节数（100KB）。
const MAX_BYTES: usize = 100 * 1024;
/// 最大输入文件字节数（10MB）。
const MAX_INPUT_BYTES: usize = 10 * 1024 * 1024;
/// 二进制检测读取的字节数。
const BINARY_CHECK_BYTES: usize = 8192;
/// 二进制检测的 null 字节阈值（超过此比例则判定为二进制文件）。
const BINARY_NULL_THRESHOLD: f64 = 0.1;

// ── ReadFile ───────────────────────────────────────────────────────────────────

/// `ReadFile` 工具：读取文件内容并以 `LINE_NUM|CONTENT` 格式返回。
///
/// 支持 BOM 剥离、行结尾归一化、二进制检测、偏移量定位和三段截断。
///
/// # Output
/// 每行以 `行号|内容` 格式展示，行号从 1 开始。
///
/// # Truncation
/// - 最多显示 2000 行
/// - 每行最多 2000 个字符
/// - 总输出最多 100KB
/// - 二进制文件（超过 10% null 字节）会报错
/// - UTF-8 BOM 会自动剥离
/// - 非 UTF-8 内容会使用 lossy 转换
pub struct ReadFile;

#[async_trait]
impl Tool for ReadFile {
    fn name(&self) -> &'static str {
        "read_file"
    }

    fn description(&self) -> &'static str {
        "Reads a file and returns its contents with line numbers.\n\
         Parameters:\n\
         - `path` (required): Path to the file to read\n\
         - `offset` (optional, default 1): Starting line number (1-based)\n\n\
         Output format: Each line is prefixed with `LINE_NUM|CONTENT`.\n\n\
         Truncation:\n\
         - Maximum 2000 lines displayed\n\
         - Maximum 2000 characters per line\n\
         - Maximum total output size of 100KB\n\
         - Binary files (more than 10% null bytes) are rejected\n\
         - UTF-8 BOM is automatically stripped\n\
         - Non-UTF-8 content is converted with lossy fallback"
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "File path to read"
                },
                "offset": {
                    "type": "integer",
                    "minimum": 1,
                    "default": 1,
                    "description": "Starting line number (1-based, default: 1)"
                }
            },
            "required": ["path"]
        })
    }

    fn parallel_safe(&self) -> bool {
        true
    }

    /// # Safety
    ///
    /// This function is safe to call. No unsafe code is used.
    /// All file system operations are delegated to the async runtime.
    ///
    /// # Errors
    ///
    /// Returns `Err` for I/O errors. Returns `Ok(ToolResult::error(...))` for
    /// user-facing errors such as file not found, binary file detection, or
    /// invalid parameters. Always returns `ToolResult::completed()` on success.
    ///
    /// # Panics
    ///
    /// Does not panic.
    #[allow(clippy::too_many_lines)]
    async fn execute(&self, args: serde_json::Value) -> Result<ToolResult> {
        // ── 1. 参数验证 ──────────────────────────────────────────────────────

        let Some(path_str) = args["path"].as_str() else {
            return Ok(ToolResult::error(
                "'path' parameter is required and must be a string",
            ));
        };

        if path_str.is_empty() {
            return Ok(ToolResult::error("path must not be empty"));
        }

        let offset = match args.get("offset") {
            None => 1,
            Some(v) => match v.as_i64() {
                Some(n) => n,
                None => {
                    return Ok(ToolResult::error("offset must be an integer"));
                }
            },
        };

        if offset < 1 {
            return Ok(ToolResult::error(
                "offset must be >= 1 (1-based convention)",
            ));
        }

        let path = Path::new(path_str);

        // ── 2. 路径检查 ──────────────────────────────────────────────────────

        let metadata = match fs::metadata(path).await {
            Ok(m) => m,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Ok(ToolResult::error(format!(
                    "file not found: {}",
                    path.display()
                )));
            }
            Err(e) => {
                return Err(anyhow!("failed to access file '{}': {e}", path.display()));
            }
        };

        if !metadata.is_file() {
            return Ok(ToolResult::error(format!("not a file: {}", path.display())));
        }

        if metadata.len() > MAX_INPUT_BYTES as u64 {
            return Ok(ToolResult::error(format!(
                "file too large: {} bytes (max {MAX_INPUT_BYTES} bytes)",
                metadata.len(),
            )));
        }

        // ── 3. 读取原始字节 ──────────────────────────────────────────────────

        let bytes = fs::read(path).await?;

        // 空文件直接返回空内容
        if bytes.is_empty() {
            return Ok(ToolResult::completed(""));
        }

        // ── 4. 二进制检测（检查前 8KB 中的 null 字节比例）───────────────────
        #[allow(clippy::cast_precision_loss, clippy::naive_bytecount)]
        {
            let check_len = bytes.len().min(BINARY_CHECK_BYTES);
            let null_count = bytes[..check_len].iter().filter(|&&b| b == 0).count();
            if null_count as f64 / check_len as f64 > BINARY_NULL_THRESHOLD {
                // 如果 BINARY_CHECK_BYTES < 8KB（文件较小），用实际检查长度报告
                return Ok(ToolResult::error(format!(
                    "binary file detected: {:.1}% null bytes in first {check_len} bytes",
                    null_count as f64 / check_len as f64 * 100.0
                )));
            }
        }

        // ── 5. 字符串转换 ────────────────────────────────────────────────────

        // 检查是否为有效 UTF-8
        let had_lossy = std::str::from_utf8(&bytes).is_err();

        // 使用 lossy 转换（如有必要）
        let content_cow = String::from_utf8_lossy(&bytes);

        if had_lossy {
            tracing::warn!(
                "read_file: non-UTF-8 content in {}, used lossy conversion",
                path.display()
            );
        }

        // ── 6. BOM 剥离 ──────────────────────────────────────────────────────

        let content = encoding::strip_bom(content_cow.as_ref());

        // ── 7. 行结尾归一化 ──────────────────────────────────────────────────

        let content = encoding::normalize_line_endings(content);

        // ── 8. 按偏移量定位行 ────────────────────────────────────────────────

        let all_lines: Vec<&str> = content.lines().collect();
        let total_lines = all_lines.len();
        let offset_idx = usize::try_from(offset - 1).expect("offset >= 1 guaranteed");

        if offset_idx >= total_lines {
            return Ok(ToolResult::completed(format!(
                "... (file has {total_lines} lines, offset={offset} is beyond EOF)"
            )));
        }

        let selected_lines = &all_lines[offset_idx..];

        // ── 9. 格式化输出（LINE_NUM|CONTENT）并应用截断 ──────────────────────

        let mut hints: Vec<String> = Vec::new();

        // a) 对每行内容进行字符数截断（在添加行号之前）
        let mut formatted: Vec<String> = Vec::new();
        for (i, line) in selected_lines.iter().enumerate() {
            let line_num = offset_idx + i + 1; // 1-based 行号
            // 截断每行内容到 MAX_CHARS_PER_LINE 字符
            let truncated_line: String = line.chars().take(MAX_CHARS_PER_LINE).collect();
            formatted.push(format!("{line_num}|{truncated_line}"));
        }

        // b) 行数截断
        if formatted.len() > MAX_LINES {
            let truncated = formatted.len() - MAX_LINES;
            formatted.truncate(MAX_LINES);
            let next_offset = offset + i64::try_from(MAX_LINES).expect("MAX_LINES fits in i64");
            hints.push(format!(
                "... {truncated} lines not shown (continue reading from offset={next_offset})"
            ));
        }

        // c) 连接所有行
        let mut output = formatted.join("\n");

        // d) 总字节数截断
        if output.len() > MAX_BYTES {
            let (truncated, remaining) = truncate::truncate_bytes(&output, MAX_BYTES);
            output = truncated;
            hints.push(truncate::format_continuation_hint_bytes(remaining));
        }

        // ── 10. 附加继续阅读提示 ─────────────────────────────────────────────

        if !hints.is_empty() {
            output.push('\n');
            output.push_str(&hints.join("\n"));
        }

        Ok(ToolResult::completed(output))
    }
}
