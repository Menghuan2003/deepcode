use retrace::tools::encoding::*;

// ── BOM ──────────────────────────────────────────────────────────────────────

#[test]
fn strip_bom_utf8_with_bom() {
    let result = strip_bom("\u{FEFF}hello");
    assert_eq!(result, "hello");
    assert!(!result.contains('\u{FEFF}'));
}

#[test]
fn strip_bom_no_bom() {
    assert_eq!(strip_bom("hello"), "hello");
}

#[test]
fn strip_bom_empty_file() {
    assert_eq!(strip_bom(""), "");
}

#[test]
fn has_bom_positive() {
    assert!(has_bom("\u{FEFF}content"));
}

#[test]
fn has_bom_negative() {
    assert!(!has_bom("no bom"));
}

#[test]
fn has_bom_empty_file() {
    assert!(!has_bom(""));
}

// ── Line endings ─────────────────────────────────────────────────────────────

#[test]
fn detect_line_ending_lf() {
    assert_eq!(detect_line_ending("hello\nworld"), "\n");
}

#[test]
fn detect_line_ending_crlf() {
    assert_eq!(detect_line_ending("hello\r\nworld"), "\r\n");
}

#[test]
fn detect_line_ending_mixed_returns_crlf() {
    assert_eq!(detect_line_ending("hello\r\nworld\n"), "\r\n");
}

#[test]
fn normalize_to_lf() {
    let result = normalize_line_endings("hello\r\nworld\r\n");
    assert_eq!(result, "hello\nworld\n");
}

#[test]
fn restore_from_lf_to_crlf() {
    let result = restore_line_endings("hello\nworld\n", "\r\n");
    assert_eq!(result, "hello\r\nworld\r\n");
}

#[test]
fn restore_from_lf_to_lf() {
    let result = restore_line_endings("hello\nworld\n", "\n");
    assert_eq!(result, "hello\nworld\n");
}

// ── Char boundary safe truncation ────────────────────────────────────────────

#[test]
fn truncate_at_char_boundary_ascii() {
    assert_eq!(truncate_at_char_boundary("hello world", 5), "hello");
}

#[test]
fn truncate_at_char_boundary_multibyte() {
    // "你" is 3 bytes in UTF-8, "你好世界" = 你(3) + 好(3) + 世(3) + 界(3) = 12 bytes
    // Truncating at byte 3 should give just "你" (3 bytes, exactly at boundary)
    assert_eq!(truncate_at_char_boundary("你好世界", 3), "你");
    // Truncating at byte 2 should give "" (byte 2 is inside "你", floor to 0)
    assert_eq!(truncate_at_char_boundary("你好世界", 2), "");
}

#[test]
fn truncate_at_char_boundary_emoji() {
    // "😀" is 4 bytes (U+1F600), so "a😀b" = a(1) + 😀(4) + b(1) = 6 bytes
    // Truncating at byte 2 would cut mid-emoji, so floor to 1 → "a"
    assert_eq!(truncate_at_char_boundary("a😀b", 2), "a");
    // Truncating at byte 5 is exactly at boundary after 😀: 1 + 4 = 5
    assert_eq!(truncate_at_char_boundary("a😀b", 5), "a😀");
}

#[test]
fn truncate_zero_bytes_returns_empty() {
    assert_eq!(truncate_at_char_boundary("hello", 0), "");
}

#[test]
fn truncate_beyond_len_returns_full() {
    assert_eq!(truncate_at_char_boundary("hello", 999), "hello");
}
