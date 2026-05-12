use retrace::tools::write_file::WriteFile;
use retrace::tools::{Tool, ToolStatus};
use serde_json::json;
use tempfile::tempdir;

// ── Basic write operations ──────────────────────────────────────────────────────

#[tokio::test]
async fn write_new_file() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("new_file.txt");

    let tool = WriteFile;
    let result = tool
        .execute(json!({
            "path": file_path.to_str().unwrap(),
            "content": "line1\nline2\nline3\nline4\nline5\nline6\nline7"
        }))
        .await
        .unwrap();

    assert!(result.success);
    assert_eq!(result.status, ToolStatus::Completed);
    let content = result.content.unwrap();
    assert!(
        content.contains("Created"),
        "new file should say Created, got: {content}"
    );
    assert!(
        content.contains(file_path.to_str().unwrap()),
        "should include path"
    );
    // First 6 lines preview
    assert!(content.contains("1|line1"), "preview should include line 1");
    assert!(content.contains("6|line6"), "preview should include line 6");
    assert!(
        !content.contains("7|line7"),
        "preview should NOT include line 7 (only first 6)"
    );

    // Verify actual file content
    let actual = std::fs::read_to_string(&file_path).unwrap();
    assert_eq!(actual, "line1\nline2\nline3\nline4\nline5\nline6\nline7");
}

#[tokio::test]
async fn write_overwrite_existing() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("overwrite.txt");
    std::fs::write(&file_path, "old content\n").unwrap();

    let tool = WriteFile;
    let result = tool
        .execute(json!({
            "path": file_path.to_str().unwrap(),
            "content": "new content"
        }))
        .await
        .unwrap();

    assert!(result.success);
    assert_eq!(result.status, ToolStatus::Completed);
    let content = result.content.unwrap();
    assert!(
        content.contains("Updated"),
        "overwrite should say Updated, got: {content}"
    );
    // Should contain diff markers
    assert!(
        content.contains("-old content") || content.contains("-old content"),
        "diff should show removed line, got: {content}"
    );
    assert!(
        content.contains("+new content"),
        "diff should show added line, got: {content}"
    );

    // Verify file content was updated
    let actual = std::fs::read_to_string(&file_path).unwrap();
    assert_eq!(actual, "new content");
}

#[tokio::test]
async fn write_nested_directory() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("a").join("b").join("c").join("nested.txt");

    let tool = WriteFile;
    let result = tool
        .execute(json!({
            "path": file_path.to_str().unwrap(),
            "content": "nested content"
        }))
        .await
        .unwrap();

    assert!(result.success);
    assert_eq!(result.status, ToolStatus::Completed);

    // Verify file was created at nested path
    assert!(file_path.exists(), "file should exist at nested path");
    let actual = std::fs::read_to_string(&file_path).unwrap();
    assert_eq!(actual, "nested content");
    let content = result.content.unwrap();
    assert!(
        content.contains("Created"),
        "should report Created, got: {content}"
    );
}

#[tokio::test]
async fn write_empty_content() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("empty_content.txt");
    std::fs::write(&file_path, "content to remove\n").unwrap();

    let tool = WriteFile;
    let result = tool
        .execute(json!({
            "path": file_path.to_str().unwrap(),
            "content": ""
        }))
        .await
        .unwrap();

    assert!(result.success);
    assert_eq!(result.status, ToolStatus::Completed);
    let content = result.content.unwrap();
    assert!(
        content.contains("Updated"),
        "should report Updated, got: {content}"
    );
    // Diff should show the old content being removed
    assert!(
        content.contains("-content to remove"),
        "diff should show removed content, got: {content}"
    );

    // Verify file is empty
    let actual = std::fs::read_to_string(&file_path).unwrap();
    assert_eq!(actual, "", "file should be empty after write");
}

#[tokio::test]
async fn write_identical_content() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("identical.txt");
    std::fs::write(&file_path, "same content\n").unwrap();

    let tool = WriteFile;
    let result = tool
        .execute(json!({
            "path": file_path.to_str().unwrap(),
            "content": "same content\n"
        }))
        .await
        .unwrap();

    assert!(result.success);
    assert_eq!(result.status, ToolStatus::Completed);
    let content = result.content.unwrap();
    assert!(
        content.contains("Updated"),
        "should report Updated, got: {content}"
    );
    assert!(
        content.contains("(no changes)"),
        "diff should say no changes, got: {content}"
    );
}

// ── BOM handling ─────────────────────────────────────────────────────────────────

#[tokio::test]
async fn write_preserves_bom() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("bom.txt");
    // Create file with UTF-8 BOM (0xEF, 0xBB, 0xBF) + content
    let mut original = vec![0xEFu8, 0xBB, 0xBF];
    original.extend_from_slice(b"hello");
    std::fs::write(&file_path, &original).unwrap();

    let tool = WriteFile;
    let result = tool
        .execute(json!({
            "path": file_path.to_str().unwrap(),
            "content": "world"
        }))
        .await
        .unwrap();

    assert!(result.success);
    assert_eq!(result.status, ToolStatus::Completed);

    // Read raw bytes to verify BOM is preserved
    let bytes = std::fs::read(&file_path).unwrap();
    assert!(bytes.len() >= 4, "file should have BOM (3 bytes) + content");
    assert_eq!(
        &bytes[..3],
        &[0xEFu8, 0xBB, 0xBF],
        "BOM should be preserved"
    );
    assert_eq!(&bytes[3..], b"world", "content after BOM should match");

    // Verify as UTF-8 string
    let content_str = std::fs::read_to_string(&file_path).unwrap();
    assert!(
        content_str.starts_with('\u{FEFF}'),
        "should start with BOM character"
    );
    assert_eq!(
        content_str.strip_prefix('\u{FEFF}').unwrap(),
        "world",
        "content after BOM char should match"
    );
}

#[tokio::test]
async fn write_no_bom_for_new_file() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("no_bom.txt");

    let tool = WriteFile;
    let result = tool
        .execute(json!({
            "path": file_path.to_str().unwrap(),
            "content": "hello"
        }))
        .await
        .unwrap();

    assert!(result.success);
    assert_eq!(result.status, ToolStatus::Completed);

    // Read raw bytes to verify no BOM
    let bytes = std::fs::read(&file_path).unwrap();
    if bytes.len() >= 3 {
        assert_ne!(
            &bytes[..3],
            &[0xEFu8, 0xBB, 0xBF],
            "new file should not have BOM"
        );
    }

    // Verify content
    let content_str = std::fs::read_to_string(&file_path).unwrap();
    assert_eq!(content_str, "hello");
}

// ── UTF-8 and encoding ─────────────────────────────────────────────────────────

#[tokio::test]
async fn write_roundtrip_utf8_multibyte() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("utf8.txt");
    let content = "你好世界\nHello\n😀emoji🎉\nline with emoji 🎉 at end";

    let tool = WriteFile;
    let result = tool
        .execute(json!({
            "path": file_path.to_str().unwrap(),
            "content": content
        }))
        .await
        .unwrap();

    assert!(result.success);
    assert_eq!(result.status, ToolStatus::Completed);

    let actual = std::fs::read_to_string(&file_path).unwrap();
    assert_eq!(actual, content, "UTF-8 roundtrip should preserve content");
}

// ── auto_await behavior ─────────────────────────────────────────────────────────

#[tokio::test]
async fn write_auto_await_forced_true() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("auto_await.txt");

    let tool = WriteFile;
    let result = tool
        .execute(json!({
            "path": file_path.to_str().unwrap(),
            "content": "some content",
            "auto_await": false
        }))
        .await
        .unwrap();

    assert!(result.success, "should succeed even with auto_await: false");
    assert_eq!(
        result.status,
        ToolStatus::Completed,
        "write_file always returns Completed, never Pending"
    );

    // Verify file was written
    let actual = std::fs::read_to_string(&file_path).unwrap();
    assert_eq!(actual, "some content");
}

// ── Error cases ─────────────────────────────────────────────────────────────────

#[tokio::test]
async fn write_invalid_path_empty() {
    let tool = WriteFile;
    let result = tool
        .execute(json!({"path": "", "content": "hello"}))
        .await
        .unwrap();

    assert!(!result.success);
    assert_eq!(result.status, ToolStatus::Error);
    let msg = result.content.unwrap();
    assert!(
        msg.contains("empty") || msg.contains("not be empty"),
        "error should mention empty path, got: {msg}"
    );
}
