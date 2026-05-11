//! EditFile 工具：编辑文件内容（基于搜索替换）。
//!
//! 使用 4 级匹配引擎定位要替换的文本，并生成统一 diff 输出。
//! 支持 BOM 保留、CRLF 保留、多匹配检查、auto_await 忽略。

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

// ── Types ──────────────────────────────────────────────────────────────────────

/// 匹配级别，表示在 4 级匹配引擎中使用的匹配策略。
#[derive(Debug, Clone, PartialEq)]
pub enum MatchLevel {
    /// 精确子串匹配（第 1 级）。
    Exact,
    /// 去除内容/搜索字符串首尾空白后匹配（第 2 级）。
    Trim,
    /// 将所有水平空白序列归一化为单个空格后匹配（第 3 级，保留换行）。
    WhitespaceNormalized,
    /// 去除每行前导空白后匹配（第 4 级）。
    IndentationFlexible,
}

/// 匹配结果，包含行号、匹配文本和匹配级别。
#[derive(Debug, Clone, PartialEq)]
pub struct MatchResult {
    /// 1-based 行号。
    pub line_no: usize,
    /// 匹配到的文本（根据匹配级别变换后的形式）。
    pub matched_text: String,
    /// 匹配级别。
    pub match_level: MatchLevel,
}

// ── Helper functions ──────────────────────────────────────────────────────────

/// 去除每行首尾的空白字符。
///
/// 将输入按换行符分割，对每一行调用 `str::trim()`，然后用换行符重新连接。
pub fn trim_lines(s: &str) -> String {
    s.lines()
        .map(|line| line.trim())
        .collect::<Vec<_>>()
        .join("\n")
}

/// 将所有水平空白字符（空格、制表符等）序列替换为单个空格。
///
/// 换行符（`\n`）和回车符（`\r`）不会被替换，仅水平空白被归一化。
/// 这确保换行的语义被保留，而连续的空格/制表符被折叠为单个空格。
pub fn normalize_whitespace(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    let mut prev_was_horizontal_ws = false;

    for c in s.chars() {
        if c == '\n' || c == '\r' {
            // 换行和回车被保留（不视为"可归一化的空白"）
            result.push(c);
            prev_was_horizontal_ws = false;
        } else if c.is_whitespace() {
            // 水平空白：将连续序列折叠为单个空格
            if !prev_was_horizontal_ws {
                result.push(' ');
                prev_was_horizontal_ws = true;
            }
        } else {
            result.push(c);
            prev_was_horizontal_ws = false;
        }
    }

    result
}

/// 去除每行的前导空白字符。
///
/// 按换行符分割输入，对每一行调用 `str::trim_start()`，然后用换行符重新连接。
pub fn strip_indentation(s: &str) -> String {
    s.lines()
        .map(|line| line.trim_start())
        .collect::<Vec<_>>()
        .join("\n")
}

// ── Matching engine ────────────────────────────────────────────────────────────

/// 在 `content` 中查找 `search`，使用 4 级匹配引擎。
///
/// 匹配级别（按顺序尝试）：
/// 1. **Exact**：精确子串匹配
/// 2. **Trim**：去除内容/搜索字符串首尾空白后匹配
/// 3. **WhitespaceNormalized**：将所有水平空白序列归一化为单个空格后匹配
/// 4. **IndentationFlexible**：去除每行前导空白后匹配
///
/// 如果 `replace_all` 为 `false` 且匹配结果出现多次，返回错误（含上下文）。
///
/// # Errors
/// - 搜索字符串为空
/// - 所有级别均未找到匹配
/// - `replace_all` 为 `false` 且存在多个匹配
pub fn find_match(content: &str, search: &str, replace_all: bool) -> Result<MatchResult> {
    if search.is_empty() {
        return Err(anyhow!("Search string must not be empty"));
    }

    // ── Level 1: Exact match ────────────────────────────────────────────────
    if let Some(pos) = content.find(search) {
        if !replace_all {
            let count = count_occurrences(content, search);
            if count > 1 {
                return Err(build_multiple_match_error(content, search, count));
            }
        }
        return Ok(MatchResult {
            line_no: content[..pos].matches('\n').count() + 1,
            matched_text: search.to_string(),
            match_level: MatchLevel::Exact,
        });
    }

    // ── Level 2: Trim match ─────────────────────────────────────────────────
    // 去除内容/搜索字符串首尾空白后匹配
    let trimmed_content = content.trim();
    let trimmed_search = search.trim();
    if !trimmed_search.is_empty()
        && let Some(pos) = trimmed_content.find(trimmed_search)
    {
        if !replace_all {
            let count = count_occurrences(trimmed_content, trimmed_search);
            if count > 1 {
                return Err(build_multiple_match_error(
                    trimmed_content,
                    trimmed_search,
                    count,
                ));
            }
        }
        // 将位置映射回原始内容
        let leading_offset = content.len() - content.trim_start().len();
        let original_pos = leading_offset + pos;
        let line_no = content[..original_pos].matches('\n').count() + 1;
        let matched_text = &content[original_pos..original_pos + trimmed_search.len()];
        return Ok(MatchResult {
            line_no,
            matched_text: matched_text.to_string(),
            match_level: MatchLevel::Trim,
        });
    }

    // ── Level 3: Whitespace normalized match ────────────────────────────────
    // 将所有水平空白序列归一化后匹配（保留换行）
    let norm_content = normalize_whitespace(content);
    let norm_search = normalize_whitespace(search);
    if !norm_search.is_empty()
        && let Some(pos) = find_normalized_span(&norm_content, &norm_search)
    {
        if !replace_all {
            let count = count_normalized_occurrences(&norm_content, &norm_search);
            if count > 1 {
                return Err(build_multiple_match_error(
                    &norm_content,
                    &norm_search,
                    count,
                ));
            }
        }
        let line_no = norm_content[..pos].matches('\n').count() + 1;
        return Ok(MatchResult {
            line_no,
            matched_text: norm_search.to_string(),
            match_level: MatchLevel::WhitespaceNormalized,
        });
    }

    // ── Level 4: Indentation-flexible match ──────────────────────────────────
    // 去除每行前导空白后匹配
    if level4_match(content, search, replace_all) {
        // find_match at level 4 - actually find and return result
        let strip_content = strip_indentation(content);
        let strip_search = strip_indentation(search);

        // count occurrences
        if !replace_all {
            let count = count_occurrences(&strip_content, &strip_search);
            if count > 1 {
                return Err(build_multiple_match_error(
                    &strip_content,
                    &strip_search,
                    count,
                ));
            }
        }

        if let Some(pos) = strip_content.find(&strip_search) {
            let line_no = strip_content[..pos].matches('\n').count() + 1;
            return Ok(MatchResult {
                line_no,
                matched_text: strip_search,
                match_level: MatchLevel::IndentationFlexible,
            });
        }
    }

    Err(anyhow!("Search string not found"))
}

/// 检查 Level 4 是否能匹配（辅助函数用于延迟处理）。
fn level4_match(content: &str, search: &str, _replace_all: bool) -> bool {
    let strip_content = strip_indentation(content);
    let strip_search = strip_indentation(search);
    if strip_search.is_empty() {
        return false;
    }
    strip_content.find(&strip_search).is_some()
}

/// 计算 `search` 在 `content` 中出现的次数。
fn count_occurrences(content: &str, search: &str) -> usize {
    if search.is_empty() {
        return 0;
    }
    content.matches(search).count()
}

/// 计算归一化搜索字符串在归一化内容中出现的次数。
fn count_normalized_occurrences(norm_content: &str, norm_search: &str) -> usize {
    if norm_search.is_empty() {
        return 0;
    }
    let mut count = 0;
    let mut remaining = norm_content;
    while let Some(pos) = find_normalized_span(remaining, norm_search) {
        count += 1;
        let end = pos + norm_search.len();
        if end >= remaining.len() {
            break;
        }
        remaining = &remaining[end..];
    }
    count
}

/// 在归一化后的内容中查找归一化搜索字符串的起始位置。
///
/// 遍历内容的每个位置，检查以该位置开始的文本经归一化后是否与
/// `norm_search` 匹配（仅水平空白被折叠，换行符必须精确匹配）。
fn find_normalized_span(content: &str, norm_search: &str) -> Option<usize> {
    let s_chars: Vec<char> = norm_search.chars().collect();
    if s_chars.is_empty() {
        return None;
    }

    let c_chars: Vec<(usize, char)> = content.char_indices().collect();

    for start in 0..c_chars.len() {
        let mut si = 0;
        let mut ci = start;

        while si < s_chars.len() && ci < c_chars.len() {
            let sc = s_chars[si];
            let (_, cc) = c_chars[ci];

            match sc {
                '\n' | '\r' => {
                    // 换行符必须精确匹配
                    if cc != sc {
                        break;
                    }
                    si += 1;
                    ci += 1;
                }
                ' ' => {
                    // 归一化搜索中的空格匹配内容中的一个或多个水平空白
                    if !cc.is_whitespace() || cc == '\n' || cc == '\r' {
                        break;
                    }
                    si += 1;
                    // 跳过内容中所有连续的水平空白
                    while ci < c_chars.len()
                        && c_chars[ci].1.is_whitespace()
                        && c_chars[ci].1 != '\n'
                        && c_chars[ci].1 != '\r'
                    {
                        ci += 1;
                    }
                }
                _ => {
                    // 非空白字符必须精确匹配
                    if sc != cc {
                        break;
                    }
                    si += 1;
                    ci += 1;
                }
            }
        }

        if si == s_chars.len() {
            return Some(c_chars[start].0);
        }
    }

    None
}

/// 构建多匹配错误消息，包含每个匹配的行号和上下文。
fn build_multiple_match_error(content: &str, search: &str, count: usize) -> anyhow::Error {
    let mut msg = format!(
        "Search string found {} times. Use replace_all=true to replace all occurrences, or make the search string more specific:",
        count,
    );

    let mut remaining = content;
    let mut total_offset = 0;
    let mut occurrence = 0;

    while let Some(pos) = remaining.find(search) {
        occurrence += 1;
        if occurrence > 10 {
            msg.push_str(&format!(
                "\n  ... and {} more occurrence(s)",
                count - occurrence + 1
            ));
            break;
        }

        // 计算行号
        let line_no = content[..total_offset + pos].matches('\n').count() + 1;

        // 获取上下文
        let before_end = total_offset + pos;
        let before_start = before_end.saturating_sub(20);
        let context_before = escape_context(&content[before_start..before_end]);
        let context_after_start = total_offset + pos + search.len();
        let context_after_end = (context_after_start + 20).min(content.len());
        let context_after = escape_context(&content[context_after_start..context_after_end]);

        msg.push_str(&format!(
            "\n  Occurrence {}: line {}, \"{}»{}«{}\"",
            occurrence,
            line_no,
            context_before,
            escape_context(search),
            context_after,
        ));

        let end = pos + search.len();
        total_offset += end;
        if total_offset >= content.len() {
            break;
        }
        remaining = &content[total_offset..];
    }

    anyhow!(msg)
}

/// 转义文本中的控制字符（换行、回车、制表符）为可见形式。
fn escape_context(s: &str) -> String {
    s.replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t")
}

// ── Span finding ──────────────────────────────────────────────────────────────

/// 根据匹配级别在内容中定位匹配文本的字节范围。
fn find_span(content: &str, old: &str, level: &MatchLevel) -> Option<(usize, usize)> {
    match level {
        MatchLevel::Exact => {
            let pos = content.find(old)?;
            Some((pos, pos + old.len()))
        }
        MatchLevel::Trim => {
            let trimmed = old.trim();
            if trimmed.is_empty() {
                return None;
            }
            let pos = content.find(trimmed)?;
            Some((pos, pos + trimmed.len()))
        }
        MatchLevel::WhitespaceNormalized => {
            let norm_search = normalize_whitespace(old);
            let pos = find_normalized_span(content, &norm_search)?;
            // 计算匹配结束位置：从 pos 开始，在 content 中找到非空白字符序列
            let end = find_normalized_end(content, pos, &norm_search)?;
            Some((pos, end))
        }
        MatchLevel::IndentationFlexible => find_indentation_span(content, old),
    }
}

/// 查找归一化匹配的结束位置。
fn find_normalized_end(content: &str, start: usize, norm_search: &str) -> Option<usize> {
    let s_chars: Vec<char> = norm_search.chars().collect();
    if s_chars.is_empty() {
        return None;
    }

    let c_chars: Vec<(usize, char)> = content.char_indices().collect();
    let mut start_ci = None;
    for (i, (offset, _)) in c_chars.iter().enumerate() {
        if *offset == start {
            start_ci = Some(i);
            break;
        }
    }
    let start_ci = start_ci?;

    let mut si = 0;
    let mut ci = start_ci;

    while si < s_chars.len() && ci < c_chars.len() {
        let sc = s_chars[si];
        let (_, cc) = c_chars[ci];

        match sc {
            '\n' | '\r' => {
                if cc != sc {
                    return None;
                }
                si += 1;
                ci += 1;
            }
            ' ' => {
                if !cc.is_whitespace() || cc == '\n' || cc == '\r' {
                    return None;
                }
                si += 1;
                while ci < c_chars.len()
                    && c_chars[ci].1.is_whitespace()
                    && c_chars[ci].1 != '\n'
                    && c_chars[ci].1 != '\r'
                {
                    ci += 1;
                }
            }
            _ => {
                if sc != cc {
                    return None;
                }
                si += 1;
                ci += 1;
            }
        }
    }

    if si == s_chars.len() {
        Some(if ci < c_chars.len() {
            c_chars[ci].0
        } else {
            content.len()
        })
    } else {
        None
    }
}

/// 查找缩进弹性匹配的字节范围（行级匹配）。
fn find_indentation_span(content: &str, search: &str) -> Option<(usize, usize)> {
    let stripped_search = strip_indentation(search);
    let search_lines: Vec<&str> = stripped_search.lines().collect();
    if search_lines.is_empty() {
        return None;
    }

    let content_lines: Vec<&str> = content.lines().collect();
    let search_line_count = search_lines.len();
    let total_lines = content_lines.len();

    if search_line_count > total_lines {
        return None;
    }

    // 构建每行的字节偏移范围
    let mut line_boundaries: Vec<(usize, usize)> = Vec::with_capacity(total_lines);
    let bytes = content.as_bytes();
    let mut pos = 0;
    for line in &content_lines {
        let start = pos;
        let end = pos + line.len();
        line_boundaries.push((start, end));
        if end < bytes.len() && bytes[end] == b'\n' {
            pos = end + 1;
        } else {
            pos = end;
        }
    }

    // 逐行匹配：检查连续行序列的去除前导空白后是否与搜索行匹配
    for start_idx in 0..=total_lines - search_line_count {
        let mut all_match = true;
        for (i, s_line) in search_lines.iter().enumerate() {
            let (c_start, c_end) = line_boundaries[start_idx + i];
            let c_line = &content[c_start..c_end];
            if c_line.trim_start() != *s_line {
                all_match = false;
                break;
            }
        }

        if all_match {
            let start_byte = line_boundaries[start_idx].0;
            let end_byte = line_boundaries[start_idx + search_line_count - 1].1;
            return Some((start_byte, end_byte));
        }
    }

    None
}

// ── Replacement ───────────────────────────────────────────────────────────────

/// 根据匹配级别执行替换操作。
///
/// 如果 `replace_all` 为 `true`，替换所有匹配项；否则只替换第一个。
fn perform_replacement(
    content: &str,
    old: &str,
    new: &str,
    level: &MatchLevel,
    replace_all: bool,
) -> Result<String> {
    let mut result = String::new();
    let mut remaining = content;
    let mut count = 0;

    while let Some((start, end)) = find_span(remaining, old, level) {
        count += 1;
        if !replace_all && count > 1 {
            break;
        }
        result.push_str(&remaining[..start]);
        result.push_str(new);
        remaining = &remaining[end..];
    }

    result.push_str(remaining);

    if count == 0 {
        return Err(anyhow!("No match found"));
    }

    Ok(result)
}

// ── Diff generation ───────────────────────────────────────────────────────────

/// 生成两个字符串之间的统一 diff。
///
/// 使用 `similar::TextDiff` 生成行级 diff，最多显示 `MAX_DIFF_CHANGE_LINES` 行变化。
/// 如果内容完全相同，返回 `"(no changes)"`。
pub fn generate_diff(old: &str, new: &str) -> String {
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

// ── EditFile ───────────────────────────────────────────────────────────────────

/// EditFile 工具：编辑文件内容（基于搜索替换）。
///
/// 使用 4 级匹配引擎定位要替换的文本：
/// 1. 精确匹配 → 2. Trim 匹配 → 3. 空白归一化匹配 → 4. 缩进弹性匹配
///
/// # Output
/// 成功时返回 `Edited {path}` + 统一 diff；
/// 失败时返回错误信息（文件不存在、搜索文本未找到、多匹配等）。
pub struct EditFile;

#[async_trait]
impl Tool for EditFile {
    fn name(&self) -> &str {
        "edit_file"
    }

    fn description(&self) -> &str {
        "Edits a file by searching for text and replacing it.\n\
         Parameters:\n\
         - `path` (required): File path to edit\n\
         - `old_string` (required): Text to search for\n\
         - `new_string` (required): Replacement text\n\
         - `replace_all` (optional, default false): Replace all occurrences\n\n\
         Uses a 4-level matching engine:\n\
         1. Exact match\n\
         2. Trim match (strip surrounding whitespace)\n\
         3. Whitespace normalized match (collapse horizontal whitespace)\n\
         4. Indentation-flexible match (strip leading whitespace per line)\n\n\
         If `replace_all` is false and multiple matches are found, returns\n\
         an error with context for each occurrence."
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "File path to edit"
                },
                "old_string": {
                    "type": "string",
                    "description": "Text to search for (with 4-level fuzzy matching)"
                },
                "new_string": {
                    "type": "string",
                    "description": "Replacement text"
                },
                "replace_all": {
                    "type": "boolean",
                    "default": false,
                    "description": "Replace all occurrences (default: false)"
                }
            },
            "required": ["path", "old_string", "new_string"]
        })
    }

    fn parallel_safe(&self) -> bool {
        false
    }

    /// # Safety
    ///
    /// 本函数不包含 unsafe 代码。所有文件系统操作委托给异步运行时。
    ///
    /// # Errors
    ///
    /// 返回 `Err` 以传播 I/O 错误。
    /// 返回 `Ok(ToolResult::error(...))` 以处理面向用户的错误：
    /// - 参数缺失或为空
    /// - `old_string` 与 `new_string` 相同
    /// - 文件不存在
    /// - 搜索文本未找到
    /// - `replace_all` 为 `false` 但存在多个匹配
    ///
    /// # Panics
    ///
    /// 不会 panic。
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

        let old_string = match args["old_string"].as_str() {
            Some(s) => s,
            None => {
                return Ok(ToolResult::error(
                    "'old_string' parameter is required and must be a string",
                ));
            }
        };

        if old_string.is_empty() {
            return Ok(ToolResult::error("old_string must not be empty"));
        }

        let new_string = match args["new_string"].as_str() {
            Some(s) => s,
            None => {
                return Ok(ToolResult::error(
                    "'new_string' parameter is required and must be a string",
                ));
            }
        };

        let replace_all = args
            .get("replace_all")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        // 检查 old 和 new 是否相同
        if old_string == new_string {
            return Ok(ToolResult::error(
                "old_string and new_string must be different",
            ));
        }

        let path = Path::new(path_str);

        // ── 2. 读取文件 ──────────────────────────────────────────────────────

        let bytes = match fs::read(path).await {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Ok(ToolResult::error(format!(
                    "file not found: {}",
                    path.display()
                )));
            }
            Err(e) => {
                return Err(anyhow!("failed to read file '{}': {e}", path.display()));
            }
        };

        // 检查是否为有效 UTF-8
        let had_lossy = std::str::from_utf8(&bytes).is_err();
        let content_str = String::from_utf8_lossy(&bytes).to_string();

        if had_lossy {
            tracing::warn!(
                "edit_file: non-UTF-8 content in {}, using lossy conversion",
                path.display()
            );
        }

        // ── 3. BOM 与行结尾处理 ──────────────────────────────────────────────

        let has_bom_flag = encoding::has_bom(&content_str);
        let content_no_bom = encoding::strip_bom(&content_str);
        let original_ending = encoding::detect_line_ending(content_no_bom).to_string();

        // 归一化文件内容到 \n
        let content_normalized = encoding::normalize_line_endings(content_no_bom);

        // 归一化搜索/替换字符串的行结尾
        let old_normalized = encoding::normalize_line_endings(old_string);
        let new_normalized = encoding::normalize_line_endings(new_string);

        // ── 4. 执行匹配 ──────────────────────────────────────────────────────

        let match_result = match find_match(&content_normalized, &old_normalized, replace_all) {
            Ok(r) => r,
            Err(e) => {
                return Ok(ToolResult::error(format!(
                    "Failed to edit {}: {}",
                    path.display(),
                    e
                )));
            }
        };

        // ── 5. 执行替换 ──────────────────────────────────────────────────────

        let new_content = perform_replacement(
            &content_normalized,
            &old_normalized,
            &new_normalized,
            &match_result.match_level,
            replace_all,
        )
        .map_err(|e| anyhow!("replacement failed for '{}': {e}", path.display()))?;

        // ── 6. 恢复行结尾 ────────────────────────────────────────────────────

        let with_endings = encoding::restore_line_endings(&new_content, &original_ending);
        let mut write_content = String::new();
        if has_bom_flag {
            write_content.push('\u{FEFF}');
        }
        write_content.push_str(&with_endings);

        // ── 7. 写入文件 ──────────────────────────────────────────────────────

        fs::write(path, &write_content).await?;

        // ── 8. 生成 diff ─────────────────────────────────────────────────────

        let diff = generate_diff(&content_normalized, &new_content);

        Ok(ToolResult::completed(format!(
            "Edited {}\n{}",
            path.display(),
            diff
        )))
    }
}
