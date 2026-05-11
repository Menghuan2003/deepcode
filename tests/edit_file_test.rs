use retrace::tools::edit_file::{
    EditFile, MatchLevel, find_match, generate_diff, strip_indentation,
};
use retrace::tools::{Tool, ToolStatus};
use serde_json::json;
use tempfile::tempdir;

// ═══════════════════════════════════════════════════════════════════════════════
// A) Matching Engine Tests
// ═══════════════════════════════════════════════════════════════════════════════

#[test]
fn exact_match_found() {
    let content = "line1\nline2\nline3";
    let search = "line2";
    let result = find_match(content, search, false).unwrap();
    assert_eq!(result.line_no, 2);
    assert_eq!(result.matched_text, "line2");
    assert_eq!(result.match_level, MatchLevel::Exact);
}

#[test]
fn exact_match_multiple_no_replace_all() {
    let content = "abc\nabc\nabc";
    let search = "abc";
    let result = find_match(content, search, false);
    assert!(result.is_err());
    let err = result.unwrap_err().to_string();
    assert!(
        err.contains("3 times") || err.contains("3"),
        "error should mention 3 occurrences, got: {err}"
    );
}

#[test]
fn trim_match_fallback() {
    // Level 1 (exact) fails because search has leading/trailing whitespace.
    // Level 2 (trim) succeeds because trimmed search is found in content.
    let content = "hello world";
    let search = "  hello world  ";
    let result = find_match(content, search, false).unwrap();
    assert_eq!(result.match_level, MatchLevel::Trim);
    assert_eq!(result.matched_text, "hello world");
    assert_eq!(result.line_no, 1);
}

#[test]
fn whitespace_normalized_match() {
    // Levels 1-2 fail because of internal whitespace differences.
    // Level 3 (whitespace normalized) succeeds.
    let content = "hello   world"; // triple space between words
    let search = "hello world"; // single space
    let result = find_match(content, search, false).unwrap();
    assert_eq!(result.match_level, MatchLevel::WhitespaceNormalized);
    // matched_text should be the normalized form
    assert_eq!(result.matched_text, "hello world");
}

#[test]
fn indentation_flexible_match() {
    // Levels 1-3 fail because:
    // - Exact fails (different leading whitespace)
    // - Trim only removes global leading/trailing, not per-line indentation
    // - Normalize preserves newlines, can't match across indented lines
    // Level 4 (strip_indentation) succeeds.
    let content = "  hello\n  world";
    let search = "hello\nworld";
    let result = find_match(content, search, false).unwrap();
    assert_eq!(result.match_level, MatchLevel::IndentationFlexible);
    assert_eq!(result.matched_text, "hello\nworld");
    assert_eq!(result.line_no, 1);
}

#[test]
fn all_fallbacks_exhausted() {
    let content = "some content here";
    let search = "does not exist";
    let result = find_match(content, search, false);
    assert!(result.is_err());
    let err = result.unwrap_err().to_string();
    assert!(
        err.contains("not found"),
        "error should indicate search not found, got: {err}"
    );
}

#[tokio::test]
async fn old_equals_new_rejected() {
    // This test verifies the EditFile tool (not find_match) rejects old==new.
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("same.txt");
    std::fs::write(&file_path, "content").unwrap();

    let tool = EditFile;
    let result = tool
        .execute(json!({
            "path": file_path.to_str().unwrap(),
            "old_string": "hello",
            "new_string": "hello",
        }))
        .await
        .unwrap();

    assert!(!result.success);
    assert_eq!(result.status, ToolStatus::Error);
    let msg = result.content.unwrap();
    assert!(
        msg.contains("different"),
        "error should mention old and new must be different, got: {msg}"
    );
}

#[test]
fn empty_search_rejected() {
    // find_match rejects empty search
    let result = find_match("content", "", false);
    assert!(result.is_err());
    let err = result.unwrap_err().to_string();
    assert!(
        err.contains("empty"),
        "error should mention empty, got: {err}"
    );
}

#[test]
fn replace_all_multiple_occurrences() {
    let content = "abc\nabc\nabc";
    let search = "abc";
    // With replace_all=true, should succeed and return first match info
    let result = find_match(content, search, true).unwrap();
    assert_eq!(result.match_level, MatchLevel::Exact);
    assert_eq!(result.matched_text, "abc");
    assert_eq!(result.line_no, 1);
}

#[test]
fn fuzzy_match_unicode() {
    // Chinese + emoji in content
    let content = "  你好世界\n  😀emoji🎉";
    let search = "你好世界\n😀emoji🎉";

    // Exact fails (different whitespace), trim only handles global,
    // normalize preserves newlines → trim succeeds only for per-line
    // Let's verify strip_indentation (level 4) can handle it.
    let stripped = strip_indentation(content);
    assert_eq!(stripped, "你好世界\n😀emoji🎉");

    let result = find_match(content, search, false).unwrap();
    assert_eq!(result.match_level, MatchLevel::IndentationFlexible);
    assert_eq!(result.matched_text, "你好世界\n😀emoji🎉");
}

#[test]
fn fuzzy_match_whitespace_only_differs() {
    // Content and search differ only in whitespace amount.
    // Level 3 (normalize) should catch this.
    let content = "a    b"; // 4 spaces between a and b
    let search = "a b"; // 1 space
    let result = find_match(content, search, false).unwrap();
    assert_eq!(result.match_level, MatchLevel::WhitespaceNormalized);
    assert_eq!(result.matched_text, "a b");
}

// ═══════════════════════════════════════════════════════════════════════════════
// B) Line Ending + BOM Tests
// ═══════════════════════════════════════════════════════════════════════════════

#[tokio::test]
async fn crlf_preserved_after_edit() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("crlf.txt");
    // Write CRLF content
    std::fs::write(&file_path, "hello\r\nworld\r\nfoo").unwrap();

    let tool = EditFile;
    let result = tool
        .execute(json!({
            "path": file_path.to_str().unwrap(),
            "old_string": "world",
            "new_string": "earth",
        }))
        .await
        .unwrap();

    assert!(result.success);
    assert_eq!(result.status, ToolStatus::Completed);

    // Read raw bytes to verify CRLF is preserved
    let bytes = std::fs::read(&file_path).unwrap();
    assert_eq!(
        bytes, b"hello\r\nearth\r\nfoo",
        "CRLF should be preserved after edit"
    );
}

#[tokio::test]
async fn bom_preserved_after_edit() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("bom_edit.txt");
    // Write BOM + content
    let mut original = vec![0xEFu8, 0xBB, 0xBF];
    original.extend_from_slice(b"hello\nworld");
    std::fs::write(&file_path, &original).unwrap();

    let tool = EditFile;
    let result = tool
        .execute(json!({
            "path": file_path.to_str().unwrap(),
            "old_string": "world",
            "new_string": "earth",
        }))
        .await
        .unwrap();

    assert!(result.success);
    assert_eq!(result.status, ToolStatus::Completed);

    // Read raw bytes: BOM should be preserved
    let bytes = std::fs::read(&file_path).unwrap();
    assert_eq!(
        &bytes[..3],
        &[0xEFu8, 0xBB, 0xBF],
        "BOM should be preserved"
    );
    assert_eq!(&bytes[3..], b"hello\nearth", "content should be updated");
}

// ═══════════════════════════════════════════════════════════════════════════════
// C) Diff Generation Tests
// ═══════════════════════════════════════════════════════════════════════════════

#[test]
fn diff_single_line_change() {
    let old = "hello world";
    let new = "hello earth";
    let diff = generate_diff(old, new);
    assert!(
        diff.contains("-hello world"),
        "diff should show removed line"
    );
    assert!(diff.contains("+hello earth"), "diff should show added line");
}

#[test]
fn diff_multi_line_change() {
    let old = "line1\nline2\nline3";
    let new = "line1\nmodified\nline3";
    let diff = generate_diff(old, new);
    assert!(diff.contains("-line2"), "diff should show removed line2");
    assert!(diff.contains("+modified"), "diff should show added line");
    // line1 and line3 should be in context
    assert!(diff.contains("line1"), "diff context should include line1");
    assert!(diff.contains("line3"), "diff context should include line3");
}

#[test]
fn diff_addition_only() {
    let old = "hello";
    let new = "hello\nnew line\nworld";
    let diff = generate_diff(old, new);
    assert!(diff.contains("+new line"), "diff should show added line");
    assert!(diff.contains("+world"), "diff should show added world line");
}

#[test]
fn diff_deletion_only() {
    let old = "line1\nremove_me\nline3";
    let new = "line1\nline3";
    let diff = generate_diff(old, new);
    assert!(diff.contains("-remove_me"), "diff should show removed line");
    assert!(diff.contains("line1"), "diff context should include line1");
    assert!(diff.contains("line3"), "diff context should include line3");
}

// ═══════════════════════════════════════════════════════════════════════════════
// D) Tool Integration Tests
// ═══════════════════════════════════════════════════════════════════════════════

#[tokio::test]
async fn edit_file_replace_single_occurrence() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("replace_single.txt");
    std::fs::write(&file_path, "hello world").unwrap();

    let tool = EditFile;
    let result = tool
        .execute(json!({
            "path": file_path.to_str().unwrap(),
            "old_string": "world",
            "new_string": "earth",
        }))
        .await
        .unwrap();

    assert!(result.success);
    assert_eq!(result.status, ToolStatus::Completed);
    let content = result.content.unwrap();
    assert!(
        content.contains("Edited"),
        "should report Edited, got: {content}"
    );

    // Verify file content
    let actual = std::fs::read_to_string(&file_path).unwrap();
    assert_eq!(actual, "hello earth");
}

#[tokio::test]
async fn edit_file_replace_all() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("replace_all.txt");
    std::fs::write(&file_path, "abc\nabc\nabc").unwrap();

    let tool = EditFile;
    let result = tool
        .execute(json!({
            "path": file_path.to_str().unwrap(),
            "old_string": "abc",
            "new_string": "xyz",
            "replace_all": true,
        }))
        .await
        .unwrap();

    assert!(result.success);
    assert_eq!(result.status, ToolStatus::Completed);

    let actual = std::fs::read_to_string(&file_path).unwrap();
    assert_eq!(actual, "xyz\nxyz\nxyz");
}

#[tokio::test]
async fn edit_file_multiple_no_flag_returns_error_with_context() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("multiple.txt");
    std::fs::write(&file_path, "abc\nabc\nabc").unwrap();

    let tool = EditFile;
    let result = tool
        .execute(json!({
            "path": file_path.to_str().unwrap(),
            "old_string": "abc",
            "new_string": "xyz",
        }))
        .await
        .unwrap();

    assert!(!result.success);
    assert_eq!(result.status, ToolStatus::Error);
    let msg = result.content.unwrap();
    assert!(
        msg.contains("3 times") || msg.contains("3"),
        "error should mention 3 occurrences, got: {msg}"
    );
}

#[tokio::test]
async fn edit_file_not_found_returns_error() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("nonexistent.txt");

    let tool = EditFile;
    let result = tool
        .execute(json!({
            "path": file_path.to_str().unwrap(),
            "old_string": "hello",
            "new_string": "world",
        }))
        .await
        .unwrap();

    assert!(!result.success);
    assert_eq!(result.status, ToolStatus::Error);
    let msg = result.content.unwrap();
    assert!(
        msg.contains("not found"),
        "error should mention not found, got: {msg}"
    );
}

#[tokio::test]
async fn edit_file_unicode_roundtrip() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("unicode_edit.txt");
    std::fs::write(&file_path, "你好世界 😀 emoji🎉").unwrap();

    let tool = EditFile;
    let result = tool
        .execute(json!({
            "path": file_path.to_str().unwrap(),
            "old_string": "😀",
            "new_string": "😁",
        }))
        .await
        .unwrap();

    assert!(result.success);
    assert_eq!(result.status, ToolStatus::Completed);

    let actual = std::fs::read_to_string(&file_path).unwrap();
    assert_eq!(actual, "你好世界 😁 emoji🎉");
}

#[tokio::test]
async fn edit_file_auto_await_forced_true() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("auto_await_edit.txt");
    std::fs::write(&file_path, "hello world").unwrap();

    let tool = EditFile;
    let result = tool
        .execute(json!({
            "path": file_path.to_str().unwrap(),
            "old_string": "world",
            "new_string": "earth",
            "auto_await": false,
        }))
        .await
        .unwrap();

    assert!(result.success, "should succeed even with auto_await: false");
    assert_eq!(
        result.status,
        ToolStatus::Completed,
        "EditFile always returns Completed, never Pending"
    );

    let actual = std::fs::read_to_string(&file_path).unwrap();
    assert_eq!(actual, "hello earth");
}
