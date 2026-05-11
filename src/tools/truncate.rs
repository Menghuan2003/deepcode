//! 输出截断工具函数。
//!
//! 提供按行数、按每行字符数、按总字节数截断文本内容的函数，
//! 以及生成继续阅读提示的辅助函数。

use crate::tools::encoding;

/// 截断结果。
///
/// 包含截断后的内容、被截断的行数以及继续阅读提示。
#[derive(Debug, Clone, PartialEq)]
pub struct TruncateResult {
    /// 截断后的内容。
    pub truncated: String,
    /// 被截断的行数（未截断时为 0）。
    pub truncated_lines: usize,
    /// 继续阅读的提示信息（未截断时为空字符串）。
    pub continuation_hint: String,
}

/// 按行数截断内容。
///
/// 将内容按行分割，每行经过 `trim_start()` 处理后，根据 `max_lines` 和 `tail` 模式
/// 保留指定数量的行。如果内容超出限制，返回截断后的结果和继续阅读提示。
///
/// # Arguments
/// * `content` - 原始内容。
/// * `max_lines` - 最大行数。
/// * `tail` - 如果为 `true`，保留最后 `max_lines` 行；否则保留前 `max_lines` 行。
/// * `current_offset` - 当前偏移量，用于生成继续阅读提示中的 offset。
///
/// # Returns
/// 包含截断后内容、被截断行数和提示信息的 `TruncateResult`。
///
/// # Examples
/// ```
/// use retrace::tools::truncate::truncate_lines;
/// let result = truncate_lines("line1\nline2\nline3", 2, false, 0);
/// assert_eq!(result.truncated, "line1\nline2");
/// ```
pub fn truncate_lines(
    content: &str,
    max_lines: usize,
    tail: bool,
    current_offset: usize,
) -> TruncateResult {
    let lines: Vec<&str> = content.lines().collect();
    let total_lines = lines.len();

    if total_lines <= max_lines {
        let trimmed: String = lines
            .iter()
            .map(|line| line.trim_start())
            .collect::<Vec<_>>()
            .join("\n");
        return TruncateResult {
            truncated: trimmed,
            truncated_lines: 0,
            continuation_hint: String::new(),
        };
    }

    let truncated_lines = total_lines - max_lines;

    let selected_lines: Vec<&str> = if tail {
        lines[truncated_lines..].to_vec()
    } else {
        lines[..max_lines].to_vec()
    };

    // 对每行应用 trim_start
    let trimmed: Vec<&str> = selected_lines
        .iter()
        .map(|line| line.trim_start())
        .collect();

    let truncated = trimmed.join("\n");
    let hint = if tail {
        format_continuation_hint_offset(truncated_lines, 0)
    } else {
        format_continuation_hint_offset(truncated_lines, current_offset + max_lines)
    };

    TruncateResult {
        truncated,
        truncated_lines,
        continuation_hint: hint,
    }
}

/// 按每行最大字符数截断内容。
///
/// 将内容按行分割，对每行检查字符数。如果某行超过 `max_chars_per_line`，
/// 则在该字符边界处截断该行。
///
/// # Arguments
/// * `content` - 原始内容。
/// * `max_chars_per_line` - 每行最大字符数。
///
/// # Returns
/// 截断后的字符串，各行以 `\n` 连接。
///
/// # Examples
/// ```
/// use retrace::tools::truncate::truncate_chars_in_lines;
/// let result = truncate_chars_in_lines("a long line here", 6);
/// assert_eq!(result, "a long");
/// ```
pub fn truncate_chars_in_lines(content: &str, max_chars_per_line: usize) -> String {
    content
        .lines()
        .map(|line| {
            if line.chars().count() > max_chars_per_line {
                line.chars().take(max_chars_per_line).collect::<String>()
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// 按总字节数截断内容。
///
/// 使用 [`encoding::truncate_at_char_boundary`] 在安全的字符边界处截断。
/// 返回一个元组 `(truncated_content, remaining_bytes)`，其中 `remaining_bytes`
/// 是未包含在截断结果中的原始字节数。
///
/// # Arguments
/// * `content` - 原始内容。
/// * `max_bytes` - 最大字节数。
///
/// # Returns
/// `(String, usize)` — 截断后的内容和剩余字节数。
///
/// # Examples
/// ```
/// use retrace::tools::truncate::truncate_bytes;
/// let (truncated, remaining) = truncate_bytes("hello world", 5);
/// assert_eq!(truncated, "hello");
/// assert_eq!(remaining, 6);
/// ```
pub fn truncate_bytes(content: &str, max_bytes: usize) -> (String, usize) {
    let truncated = encoding::truncate_at_char_boundary(content, max_bytes);
    let remaining = content.len() - truncated.len();
    (truncated.to_string(), remaining)
}

/// 生成行截断的继续阅读提示。
///
/// # Arguments
/// * `truncated_lines` - 被截断的行数。
/// * `offset` - 继续阅读的起始偏移量。
///
/// # Returns
/// 格式如 `"... N lines not shown (continue reading from offset=X)"` 的提示字符串。
///
/// # Examples
/// ```
/// use retrace::tools::truncate::format_continuation_hint_offset;
/// let hint = format_continuation_hint_offset(5, 10);
/// assert_eq!(hint, "... 5 lines not shown (continue reading from offset=10)");
/// ```
pub fn format_continuation_hint_offset(truncated_lines: usize, offset: usize) -> String {
    format!("... {truncated_lines} lines not shown (continue reading from offset={offset})")
}

/// 生成字节截断的继续阅读提示。
///
/// # Arguments
/// * `truncated_bytes` - 被截断的字节数。
///
/// # Returns
/// 格式如 `"... N bytes not shown"` 的提示字符串。
///
/// # Examples
/// ```
/// use retrace::tools::truncate::format_continuation_hint_bytes;
/// let hint = format_continuation_hint_bytes(42);
/// assert_eq!(hint, "... 42 bytes not shown");
/// ```
pub fn format_continuation_hint_bytes(truncated_bytes: usize) -> String {
    format!("... {truncated_bytes} bytes not shown")
}
