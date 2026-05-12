use retrace::tools::truncate::*;

// ── truncate_lines ─────────────────────────────────────────────────────────────

#[test]
fn truncate_lines_short_content_unchanged() {
    let result = truncate_lines("line1\nline2\nline3", 5, false, 0);
    assert_eq!(result.truncated, "line1\nline2\nline3");
    assert_eq!(result.truncated_lines, 0);
    assert!(result.continuation_hint.is_empty());
}

#[test]
fn truncate_lines_short_content_preserves_whitespace() {
    // 不截断时应保持内容原样，不应该 trim
    let result = truncate_lines("  line1\n  line2\n  line3", 5, false, 0);
    assert_eq!(result.truncated, "  line1\n  line2\n  line3");
    assert_eq!(result.truncated_lines, 0);
    assert!(result.continuation_hint.is_empty());
}

#[test]
fn truncate_lines_long_content_truncated() {
    let result = truncate_lines("line1\nline2\nline3\nline4\nline5", 3, false, 0);
    assert_eq!(result.truncated, "line1\nline2\nline3");
    assert_eq!(result.truncated_lines, 2);
    assert_eq!(
        result.continuation_hint,
        "... 2 lines not shown (continue reading from offset=3)"
    );
}

#[test]
fn truncate_lines_tail_preserves_last_n_lines() {
    let result = truncate_lines("line1\nline2\nline3\nline4\nline5", 3, true, 0);
    assert_eq!(result.truncated, "line3\nline4\nline5");
    assert_eq!(result.truncated_lines, 2);
    assert_eq!(
        result.continuation_hint,
        "... 2 lines not shown (continue reading from offset=0)"
    );
}

#[test]
fn truncate_lines_trims_leading_whitespace() {
    let result = truncate_lines("  line1\n  line2\n  line3", 2, false, 0);
    assert_eq!(result.truncated, "line1\nline2");
}

// ── truncate_chars_in_lines ────────────────────────────────────────────────────

#[test]
fn truncate_chars_long_line_truncated() {
    let result = truncate_chars_in_lines("a long line here", 6);
    assert_eq!(result, "a long");
}

// ── format_continuation_hint ───────────────────────────────────────────────────

#[test]
fn format_continuation_hint_offset() {
    let hint = retrace::tools::truncate::format_continuation_hint_offset(5, 10);
    assert_eq!(
        hint,
        "... 5 lines not shown (continue reading from offset=10)"
    );
}

#[test]
fn format_continuation_hint_bytes() {
    let hint = retrace::tools::truncate::format_continuation_hint_bytes(42);
    assert_eq!(hint, "... 42 bytes not shown");
}

// ── truncate_bytes ─────────────────────────────────────────────────────────────

#[test]
fn truncate_bytes_over_limit_truncated() {
    let (truncated, remaining) = truncate_bytes("hello world", 5);
    assert_eq!(truncated, "hello");
    assert_eq!(remaining, 6);
}

#[test]
fn truncate_bytes_multibyte_safe() {
    // "你好世界" = 你(3) + 好(3) + 世(3) + 界(3) = 12 bytes
    // max_bytes = 4 -> floor_char_boundary(4) = 3, so "你" is returned
    let (truncated, remaining) = truncate_bytes("你好世界", 4);
    assert_eq!(truncated, "你");
    assert_eq!(remaining, 9);
}

// ── edge cases ────────────────────────────────────────────────────────────────

#[test]
fn truncate_lines_empty_content() {
    let result = truncate_lines("", 5, false, 0);
    assert_eq!(result.truncated, "");
    assert_eq!(result.truncated_lines, 0);
    assert!(result.continuation_hint.is_empty());
}

#[test]
fn truncate_chars_in_lines_empty_content() {
    let result = truncate_chars_in_lines("", 10);
    assert_eq!(result, "");
}

#[test]
fn truncate_bytes_empty_content() {
    let (truncated, remaining) = truncate_bytes("", 10);
    assert_eq!(truncated, "");
    assert_eq!(remaining, 0);
}

#[test]
fn truncate_lines_max_lines_zero_head() {
    let result = truncate_lines("line1\nline2\nline3", 0, false, 0);
    assert_eq!(result.truncated, "");
    assert_eq!(result.truncated_lines, 3);
    assert_eq!(
        result.continuation_hint,
        "... 3 lines not shown (continue reading from offset=0)"
    );
}

#[test]
fn truncate_lines_max_lines_zero_tail() {
    let result = truncate_lines("line1\nline2\nline3", 0, true, 0);
    assert_eq!(result.truncated, "");
    assert_eq!(result.truncated_lines, 3);
    assert_eq!(
        result.continuation_hint,
        "... 3 lines not shown (continue reading from offset=0)"
    );
}

#[test]
fn truncate_chars_in_lines_max_chars_zero() {
    let result = truncate_chars_in_lines("hello\nworld", 0);
    assert_eq!(result, "\n");
}

#[test]
fn truncate_bytes_max_bytes_zero() {
    let (truncated, remaining) = truncate_bytes("hello world", 0);
    assert_eq!(truncated, "");
    assert_eq!(remaining, 11);
}
