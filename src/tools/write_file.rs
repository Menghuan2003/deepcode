//! WriteFile 工具：写入文件内容。
//!
//! 支持创建新文件和覆盖已有文件，自动创建父目录，保留 BOM，生成统一 diff。

use anyhow::{Result, anyhow};
use async_trait::async_trait;
use serde_json::json;
use similar::{ChangeTag, TextDiff};
use std::io;
use std::path::Path;
use tokio::fs;

use crate::tools::*;

// ── Constants ──────────────────────────────────────────────────────────────────

/// 最大 diff 变化行数。
const MAX_DIFF_CHANGE_LINES: usize = 20;

/// 新文件预览行数。
const PREVIEW_LINES: usize = 6;

// ── WriteFile ───────────────────────────────────────────────────────────────────

/// WriteFile 工具：写入文件内容。
///
/// 支持创建新文件和覆盖已有文件，自动创建父目录，保留 BOM，生成统一 diff。
///
/// # Output
/// - 新文件：`Created {path}` + 前 6 行预览
/// - 覆盖文件：`Updated {path}` + 统一 diff
pub struct WriteFile;

#[async_trait]
impl Tool for WriteFile {
    fn name(&self) -> &str {
        "write_file"
    }

    fn description(&self) -> &str {
        "Writes content to a file. Creates parent directories automatically.\n\
         Parameters:\n\
         - `path` (required): File path to write\n\
         - `content` (required): Content to write\n\n\
         If the file already exists, only the content portion is overwritten.\n\
         The response includes a diff of changes. If the file is new, a preview\n\
         of the first 6 lines is shown."
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "File path to write"
                },
                "content": {
                    "type": "string",
                    "description": "Content to write to the file"
                }
            },
            "required": ["path", "content"]
        })
    }

    fn parallel_safe(&self) -> bool {
        false
    }

    /// # Safety
    ///
    /// This function is safe to call. No unsafe code is used.
    /// All file system operations are delegated to the async runtime.
    ///
    /// # Errors
    ///
    /// Returns `Err` for I/O errors (propagated via `?`).
    /// Returns `Ok(ToolResult::error(...))` for user-facing validation errors
    /// such as empty path.
    ///
    /// # Panics
    ///
    /// Does not panic.
    async fn execute(&self, args: serde_json::Value) -> Result<ToolResult> {
        // ── 1. 参数验证 ──────────────────────────────────────────────────────

        let path_str = match args["path"].as_str() {
            Some(s) => s,
            None => {
                return Ok(ToolResult::error(
                    "'path' parameter is required and must be a string",
                ));
            }
        };

        if path_str.is_empty() {
            return Ok(ToolResult::error("path must not be empty"));
        }

        let new_content = match args["content"].as_str() {
            Some(s) => s.to_string(),
            None => {
                return Ok(ToolResult::error(
                    "'content' parameter is required and must be a string",
                ));
            }
        };

        let path = Path::new(path_str);

        // ── 2. 读取原始文件（如不存在则为空） ──────────────────────────────

        let file_exists = match fs::metadata(path).await {
            Ok(_) => true,
            Err(e) if e.kind() == io::ErrorKind::NotFound => false,
            Err(e) => {
                return Err(anyhow!("failed to access file '{}': {e}", path.display()));
            }
        };

        let (old_content, has_bom, original_line_ending) = if file_exists {
            let bytes = fs::read(path).await?;

            // 检查是否为有效 UTF-8
            let had_lossy = std::str::from_utf8(&bytes).is_err();
            let content_str = String::from_utf8_lossy(&bytes).to_string();

            if had_lossy {
                tracing::warn!(
                    "write_file: non-UTF-8 content in {}, diff may be inaccurate",
                    path.display()
                );
            }

            let detected_bom = encoding::has_bom(&content_str);
            let cleaned = encoding::strip_bom(&content_str).to_string();
            let ending = encoding::detect_line_ending(&content_str).to_string();
            (cleaned, detected_bom, ending)
        } else {
            (String::new(), false, "\n".to_string())
        };

        // ── 3. 创建父目录 ──────────────────────────────────────────────────

        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).await?;
        }

        // ── 4. 写入文件 ──────────────────────────────────────────────────────

        let mut write_content = String::new();
        if has_bom {
            write_content.push('\u{FEFF}');
        }
        write_content.push_str(&new_content);

        // 保留原始文件的行结尾风格
        if original_line_ending == "\r\n" {
            let normalized = encoding::normalize_line_endings(&write_content);
            write_content = encoding::restore_line_endings(&normalized, "\r\n");
        }

        fs::write(path, &write_content).await?;

        // ── 5. 生成响应 ──────────────────────────────────────────────────────

        if file_exists {
            let diff = generate_diff(&old_content, &new_content);
            Ok(ToolResult::completed(format!(
                "Updated {}\n{}",
                path.display(),
                diff
            )))
        } else {
            let preview = preview_first_lines(&new_content, PREVIEW_LINES);
            if preview.is_empty() {
                Ok(ToolResult::completed(format!("Created {}", path.display())))
            } else {
                Ok(ToolResult::completed(format!(
                    "Created {}\n{}",
                    path.display(),
                    preview
                )))
            }
        }
    }
}

// ── Helper functions ────────────────────────────────────────────────────────────

/// 生成两个字符串之间的统一 diff。
///
/// 使用 `similar::TextDiff` 生成行级 diff，最多显示 `MAX_DIFF_CHANGE_LINES` 行变化。
/// 如果内容完全相同，返回 `"(no changes)"`。
fn generate_diff(old: &str, new: &str) -> String {
    if old == new {
        return "(no changes)".to_string();
    }

    let diff = TextDiff::from_lines(old, new);
    let mut output = String::new();
    let mut change_count = 0;
    let mut truncated = false;

    for change in diff.iter_all_changes() {
        if change_count >= MAX_DIFF_CHANGE_LINES {
            truncated = true;
            break;
        }

        let sign = match change.tag() {
            ChangeTag::Delete => "-",
            ChangeTag::Insert => "+",
            ChangeTag::Equal => " ",
        };

        let value = change.value();

        // Skip empty values
        if value.is_empty() {
            continue;
        }

        match change.tag() {
            ChangeTag::Delete | ChangeTag::Insert => {
                change_count += 1;
            }
            ChangeTag::Equal => {}
        }

        output.push_str(&format!("{sign}{value}"));
    }

    if truncated {
        output.push_str("... (diff truncated)\n");
    }

    output
}

/// 生成文件前 N 行的预览（带行号）。
fn preview_first_lines(content: &str, n: usize) -> String {
    content
        .lines()
        .take(n)
        .enumerate()
        .map(|(i, line)| format!("{}|{}", i + 1, line))
        .collect::<Vec<_>>()
        .join("\n")
}
