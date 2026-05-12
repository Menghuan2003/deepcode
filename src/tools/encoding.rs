//! 编码工具函数集合。
//!
//! 提供 BOM 检测与剥离、行结尾检测与转换、以及安全的字符边界截断功能。

/// 去除 UTF-8 BOM（字节顺序标记，`\u{FEFF}`）。
///
/// 如果内容以 BOM 开头，则返回去除 BOM 后的切片；否则返回原内容。
///
/// # Examples
/// ```
/// use retrace::tools::encoding::strip_bom;
/// assert_eq!(strip_bom("\u{FEFF}hello"), "hello");
/// assert_eq!(strip_bom("hello"), "hello");
/// ```
#[must_use]
pub fn strip_bom(content: &str) -> &str {
    content.strip_prefix('\u{FEFF}').unwrap_or(content)
}

/// 检查内容是否以 UTF-8 BOM（`\u{FEFF}`）开头。
///
/// # Examples
/// ```
/// use retrace::tools::encoding::has_bom;
/// assert!(has_bom("\u{FEFF}hello"));
/// assert!(!has_bom("hello"));
/// ```
#[must_use]
pub fn has_bom(content: &str) -> bool {
    content.starts_with('\u{FEFF}')
}

/// 检测内容的行结尾风格。
///
/// 扫描内容，如果包含 `\r\n` 则返回 `"\r\n"`，否则返回 `"\n"`。
///
/// # Examples
/// ```
/// use retrace::tools::encoding::detect_line_ending;
/// assert_eq!(detect_line_ending("hello\r\nworld"), "\r\n");
/// assert_eq!(detect_line_ending("hello\nworld"), "\n");
/// ```
#[must_use]
pub fn detect_line_ending(content: &str) -> &str {
    if content.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    }
}

/// 将所有行结尾归一化为 LF（`\n`）。
///
/// 将 `\r\n` 替换为 `\n`。如果内容中只有 `\n`，则不发生改变。
///
/// # Examples
/// ```
/// use retrace::tools::encoding::normalize_line_endings;
/// assert_eq!(normalize_line_endings("hello\r\nworld"), "hello\nworld");
/// ```
#[must_use]
pub fn normalize_line_endings(content: &str) -> String {
    content.replace("\r\n", "\n")
}

/// 根据原始行结尾风格恢复行结尾。
///
/// **前置条件：** 内容**必须**已通过 [`normalize_line_endings`] 归一化
/// （即所有行结尾都是 `\n`）。如果内容仍包含 `\r\n`，每个已有的 `\r\n`
/// 会被错误转换为 `\r\r\n`。
///
/// 如果 `original_ending` 为 `"\r\n"`，则将 `\n` 替换回 `\r\n`；
/// 否则保持内容不变。
///
/// # Examples
/// ```
/// use retrace::tools::encoding::restore_line_endings;
/// assert_eq!(restore_line_endings("hello\nworld", "\r\n"), "hello\r\nworld");
/// assert_eq!(restore_line_endings("hello\nworld", "\n"), "hello\nworld");
/// ```
#[must_use]
pub fn restore_line_endings(content: &str, original_ending: &str) -> String {
    if original_ending == "\r\n" {
        content.replace('\n', "\r\n")
    } else {
        content.to_string()
    }
}

/// 在安全的字符边界处截断字符串。
///
/// 使用 `str::floor_char_boundary` 确保不会在 UTF-8 字符中间截断。
///
/// # Examples
/// ```
/// use retrace::tools::encoding::truncate_at_char_boundary;
/// assert_eq!(truncate_at_char_boundary("hello world", 5), "hello");
/// assert_eq!(truncate_at_char_boundary("你好世界", 2), "");
/// ```
#[must_use]
pub fn truncate_at_char_boundary(s: &str, max_bytes: usize) -> &str {
    let boundary = s.floor_char_boundary(max_bytes);
    &s[..boundary]
}
