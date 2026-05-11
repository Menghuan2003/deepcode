use retrace::tools::read_file::ReadFile;
use retrace::tools::{Tool, ToolStatus};
use serde_json::json;
use std::io::Write;
use tempfile::tempdir;

// ── Basic reading ─────────────────────────────────────────────────────────────

#[tokio::test]
async fn read_entire_file() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("test.txt");
    let mut file = std::fs::File::create(&file_path).unwrap();
    writeln!(file, "line1").unwrap();
    writeln!(file, "line2").unwrap();
    writeln!(file, "line3").unwrap();

    let tool = ReadFile;
    let result = tool
        .execute(json!({"path": file_path.to_str().unwrap()}))
        .await
        .unwrap();

    assert!(result.success);
    assert_eq!(result.status, ToolStatus::Completed);
    let content = result.content.unwrap();
    assert_eq!(content, "1|line1\n2|line2\n3|line3");
}

#[tokio::test]
async fn read_empty_file() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("empty.txt");
    std::fs::File::create(&file_path).unwrap();

    let tool = ReadFile;
    let result = tool
        .execute(json!({"path": file_path.to_str().unwrap()}))
        .await
        .unwrap();

    assert!(result.success);
    assert_eq!(result.status, ToolStatus::Completed);
    assert_eq!(result.content.unwrap(), "");
}

#[tokio::test]
async fn read_file_not_found() {
    let tool = ReadFile;
    let result = tool
        .execute(json!({"path": "/nonexistent/path/for/sure/12345.txt"}))
        .await
        .unwrap();

    assert!(!result.success);
    assert_eq!(result.status, ToolStatus::Error);
}

#[tokio::test]
async fn read_directory_as_file() {
    let dir = tempdir().unwrap();
    let dir_path = dir.path().to_path_buf();

    let tool = ReadFile;
    let result = tool
        .execute(json!({"path": dir_path.to_str().unwrap()}))
        .await
        .unwrap();

    assert!(!result.success);
    assert_eq!(result.status, ToolStatus::Error);
    let content = result.content.unwrap();
    assert!(
        content.contains("not a file"),
        "error should mention 'not a file', got: {content}"
    );
}

#[tokio::test]
async fn read_with_offset() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("test.txt");
    let mut file = std::fs::File::create(&file_path).unwrap();
    writeln!(file, "line1").unwrap();
    writeln!(file, "line2").unwrap();
    writeln!(file, "line3").unwrap();
    writeln!(file, "line4").unwrap();
    writeln!(file, "line5").unwrap();

    let tool = ReadFile;
    let result = tool
        .execute(json!({"path": file_path.to_str().unwrap(), "offset": 3}))
        .await
        .unwrap();

    assert!(result.success);
    assert_eq!(result.status, ToolStatus::Completed);
    let content = result.content.unwrap();
    assert_eq!(content, "3|line3\n4|line4\n5|line5");
}

#[tokio::test]
async fn read_offset_beyond_file() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("test.txt");
    let mut file = std::fs::File::create(&file_path).unwrap();
    writeln!(file, "line1").unwrap();
    writeln!(file, "line2").unwrap();
    writeln!(file, "line3").unwrap();

    let tool = ReadFile;
    let result = tool
        .execute(json!({"path": file_path.to_str().unwrap(), "offset": 10}))
        .await
        .unwrap();

    assert!(result.success);
    assert_eq!(result.status, ToolStatus::Completed);
    let content = result.content.unwrap();
    assert!(!content.is_empty(), "should have a hint message");
    assert!(
        content.contains("offset=10") || content.contains("beyond"),
        "hint should mention the offset or beyond EOF, got: {content}"
    );
}

#[tokio::test]
async fn read_offset_zero() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("test.txt");
    std::fs::write(&file_path, "content").unwrap();

    let tool = ReadFile;
    let result = tool
        .execute(json!({"path": file_path.to_str().unwrap(), "offset": 0}))
        .await
        .unwrap();

    assert!(!result.success);
    assert_eq!(result.status, ToolStatus::Error);
}

// ── Truncation tests ──────────────────────────────────────────────────────────

#[tokio::test]
async fn read_truncation_many_lines() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("many_lines.txt");
    let lines: String = (1..=2001)
        .map(|i| format!("line {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(&file_path, &lines).unwrap();

    let tool = ReadFile;
    let result = tool
        .execute(json!({"path": file_path.to_str().unwrap()}))
        .await
        .unwrap();

    assert!(result.success);
    let content = result.content.unwrap();
    assert!(content.starts_with("1|line 1"), "should start from line 1");
    assert!(
        content.contains("2000|line 2000"),
        "line 2000 should be present"
    );
    assert!(
        !content.contains("2001|line 2001"),
        "line 2001 should be truncated"
    );
    assert!(
        content.contains("continue reading from offset=2001"),
        "should contain continuation hint with offset=2001"
    );
}

#[tokio::test]
async fn read_truncation_long_line() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("long_line.txt");
    let long_line = "a".repeat(2500);
    std::fs::write(&file_path, &long_line).unwrap();

    let tool = ReadFile;
    let result = tool
        .execute(json!({"path": file_path.to_str().unwrap()}))
        .await
        .unwrap();

    assert!(result.success);
    let content = result.content.unwrap();
    assert!(content.starts_with("1|"));
    // The content after "1|" should be exactly 2000 chars (truncated from 2500)
    let content_part = content.strip_prefix("1|").unwrap();
    assert_eq!(
        content_part.chars().count(),
        2000,
        "content after '1|' should be truncated to exactly 2000 characters, got {}",
        content_part.chars().count()
    );
    // Verify the content is all 'a's (not the full 2500-char line)
    assert_eq!(content_part.chars().filter(|&c| c == 'a').count(), 2000);
}

#[tokio::test]
async fn read_truncation_large_file() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("large_file.txt");
    // Create content > 100KB with lines each < 2000 chars
    let line = "X".repeat(1000);
    let lines: String = (0..200)
        .map(|_| line.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(&file_path, &lines).unwrap();

    let tool = ReadFile;
    let result = tool
        .execute(json!({"path": file_path.to_str().unwrap()}))
        .await
        .unwrap();

    assert!(result.success);
    let content = result.content.unwrap();
    // Content should be <= 100KB (plus hint)
    assert!(
        content.len() <= 100 * 1024 + 200,
        "content should be <= 100KB, got {} bytes",
        content.len()
    );
    assert!(
        content.contains("bytes not shown"),
        "should contain byte truncation hint, got: {content}"
    );
}

// ── Binary and encoding tests ─────────────────────────────────────────────────

#[tokio::test]
async fn read_binary_file() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("binary.bin");
    // Create content with > 10% null bytes
    let mut content = vec![0u8; 200]; // 200 null bytes
    content.extend_from_slice(&b"A".repeat(100)); // 100 non-null
    // 200/300 = 66% null > 10% → binary
    std::fs::write(&file_path, &content).unwrap();

    let tool = ReadFile;
    let result = tool
        .execute(json!({"path": file_path.to_str().unwrap()}))
        .await
        .unwrap();

    assert!(!result.success);
    assert_eq!(result.status, ToolStatus::Error);
    let msg = result.content.unwrap();
    assert!(
        msg.contains("binary") || msg.contains("Binary"),
        "error should mention binary, got: {msg}"
    );
}

#[tokio::test]
async fn read_file_with_bom_stripped() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("bom.txt");
    // UTF-8 BOM: 0xEF, 0xBB, 0xBF
    let mut content = vec![0xEFu8, 0xBB, 0xBF];
    content.extend_from_slice(b"hello\nworld");
    std::fs::write(&file_path, &content).unwrap();

    let tool = ReadFile;
    let result = tool
        .execute(json!({"path": file_path.to_str().unwrap()}))
        .await
        .unwrap();

    assert!(result.success);
    let content = result.content.unwrap();
    assert!(
        !content.contains('\u{FEFF}'),
        "BOM character should be stripped"
    );
    assert_eq!(
        content, "1|hello\n2|world",
        "BOM stripped content should be correct"
    );
}

#[tokio::test]
async fn read_file_utf8_multibyte() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("multibyte.txt");
    std::fs::write(
        &file_path,
        "你好世界\nHello\n😀emoji\nline with emoji 🎉 at end",
    )
    .unwrap();

    let tool = ReadFile;
    let result = tool
        .execute(json!({"path": file_path.to_str().unwrap()}))
        .await
        .unwrap();

    assert!(result.success);
    let content = result.content.unwrap();
    // Line numbers should be correct
    assert!(
        content.starts_with("1|你好世界"),
        "should start with Chinese chars, got: {content}"
    );
    assert!(content.contains("2|Hello"), "line 2 should be Hello");
    assert!(content.contains("3|😀emoji"), "line 3 should have emoji");
    assert!(
        content.contains("4|line with emoji 🎉 at end"),
        "line 4 should have emoji at end"
    );
}

#[tokio::test]
async fn read_auto_await_forced_true() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("test.txt");
    std::fs::write(&file_path, "some content").unwrap();

    let tool = ReadFile;
    let result = tool
        .execute(json!({"path": file_path.to_str().unwrap(), "auto_await": true}))
        .await
        .unwrap();

    assert!(result.success);
    assert_eq!(
        result.status,
        ToolStatus::Completed,
        "auto_await should be ignored, always returns Completed"
    );
}

// ── CRLF, non-UTF-8, and edge case tests ────────────────────────────────────

#[tokio::test]
async fn read_file_crlf() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("crlf.txt");
    // Create content with CRLF line endings
    std::fs::write(&file_path, b"line1\r\nline2\r\nline3\r\n").unwrap();

    let tool = ReadFile;
    let result = tool
        .execute(json!({"path": file_path.to_str().unwrap()}))
        .await
        .unwrap();

    assert!(result.success);
    let content = result.content.unwrap();
    // No \r should appear in output
    assert!(
        !content.contains('\r'),
        "output should not contain CR characters, got: {content:?}"
    );
    assert_eq!(content, "1|line1\n2|line2\n3|line3");
}

#[tokio::test]
async fn read_file_non_utf8_lossy() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("non_utf8.bin");
    // Create content with invalid UTF-8 bytes (no null bytes to avoid binary detection)
    let mut content = Vec::new();
    content.extend_from_slice(b"hello ");
    content.extend_from_slice(&[0xFF, 0xFE, 0x80]); // invalid UTF-8 sequences
    content.extend_from_slice(b" world");
    std::fs::write(&file_path, &content).unwrap();

    let tool = ReadFile;
    let result = tool
        .execute(json!({"path": file_path.to_str().unwrap()}))
        .await
        .unwrap();

    assert!(result.success, "tool should succeed with lossy conversion");
    let output = result.content.unwrap();
    assert!(!output.is_empty(), "output should not be empty");
    assert!(
        output.contains("hello"),
        "should preserve valid text before lossy bytes"
    );
    assert!(
        output.contains("world"),
        "should preserve valid text after lossy bytes"
    );
}

#[tokio::test]
async fn read_file_empty_path() {
    let tool = ReadFile;
    let result = tool.execute(json!({"path": ""})).await.unwrap();

    assert!(!result.success);
    assert_eq!(result.status, ToolStatus::Error);
    let msg = result.content.unwrap();
    assert!(
        msg.contains("empty") || msg.contains("not be empty"),
        "error should mention empty path, got: {msg}"
    );
}
