use retrace::tools::Tool;
use retrace::tools::bash::Bash;
use retrace::tools::edit_file::EditFile;
use retrace::tools::read_file::ReadFile;
use retrace::tools::task::{ListTool, TaskRegistry};
use retrace::tools::write_file::WriteFile;
use serde_json::json;
use std::sync::Arc;
use tempfile::tempdir;

/// Integration: write → read → edit → read, with Chinese/emoji content.
#[tokio::test]
async fn read_then_edit_then_read() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("integration.txt");
    let path_str = path.to_str().unwrap();

    let write_tool = WriteFile;
    let read_tool = ReadFile;
    let edit_tool = EditFile;

    // Write initial content with Chinese and emoji
    let result = write_tool
        .execute(json!({
            "path": path_str,
            "content": "你好世界\nhello world\n😀🎉\nline4"
        }))
        .await
        .unwrap();
    assert!(result.success);

    // Read back and verify content
    let result = read_tool.execute(json!({"path": path_str})).await.unwrap();
    assert!(result.success);
    let content = result.content.unwrap();
    assert!(content.contains("你好世界"));
    assert!(content.contains("😀🎉"));

    // Edit: replace hello with goodbye
    let result = edit_tool
        .execute(json!({
            "path": path_str,
            "old_string": "hello world",
            "new_string": "goodbye world"
        }))
        .await
        .unwrap();
    assert!(result.success);

    // Read back and verify edit
    let result = read_tool.execute(json!({"path": path_str})).await.unwrap();
    assert!(result.success);
    let content = result.content.unwrap();
    assert!(content.contains("goodbye world"));
    assert!(!content.contains("hello world"));
    assert!(content.contains("你好世界")); // multibyte content preserved
}

/// Integration: bash with auto_await=false → list → await → verify result.
#[tokio::test]
async fn bash_and_await() {
    let registry = Arc::new(TaskRegistry::new());
    let bash_tool = Bash::new(registry.clone());
    let list_tool = ListTool::new(registry.clone());

    // Start bash in async mode
    let result = bash_tool
        .execute(json!({
            "command": "echo hello",
            "auto_await": false
        }))
        .await
        .unwrap();
    assert!(result.status == retrace::tools::ToolStatus::Pending);
    let task_id = result.task_id.unwrap();

    // List should show the task
    let result = list_tool.execute(json!({})).await.unwrap();
    assert!(result.success);
    let content = result.content.unwrap();
    assert!(content.contains(&task_id));

    // Give it time to complete
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;

    // Task should now be completed
    let handle = registry.get(&task_id).await.unwrap();
    assert!(matches!(
        handle.status,
        retrace::tools::task::TaskStatus::Completed
    ));
}

/// Integration: multiple concurrent reads don't panic.
#[tokio::test]
async fn parallel_reads() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("parallel.txt");
    let path_str = path.to_str().unwrap();

    std::fs::write(&path, "line1\nline2\nline3\n").unwrap();

    let args = json!({"path": path_str});

    // Spawn 5 concurrent reads
    let mut handles = Vec::new();
    for _ in 0..5 {
        let args = args.clone();
        handles.push(tokio::spawn(async move {
            let tool = ReadFile;
            tool.execute(args).await.unwrap()
        }));
    }

    for handle in handles {
        let result = handle.await.unwrap();
        assert!(result.success);
        assert!(result.content.unwrap().contains("line1"));
    }
}

/// Integration: BOM roundtrip — write → read → edit → verify BOM preservation.
#[tokio::test]
async fn encoding_roundtrip() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("bom_test.txt");
    let path_str = path.to_str().unwrap();

    let read_tool = ReadFile;
    let edit_tool = EditFile;

    // Write file with BOM
    let content_with_bom = "\u{FEFF}line1\nline2\n";
    std::fs::write(&path, content_with_bom.as_bytes()).unwrap();

    // Read: BOM should be stripped
    let result = read_tool.execute(json!({"path": path_str})).await.unwrap();
    assert!(result.success);
    let content = result.content.unwrap();
    assert!(!content.contains('\u{FEFF}')); // BOM stripped
    assert!(content.contains("line1"));

    // Edit: modify content
    let result = edit_tool
        .execute(json!({
            "path": path_str,
            "old_string": "line1",
            "new_string": "modified_line1"
        }))
        .await
        .unwrap();
    assert!(result.success);

    // Read back: BOM should still be present in file, but stripped in output
    let result = read_tool.execute(json!({"path": path_str})).await.unwrap();
    assert!(result.success);
    let content = result.content.unwrap();
    assert!(!content.contains('\u{FEFF}')); // BOM stripped in output
    assert!(content.contains("modified_line1")); // edit applied
    assert!(content.contains("line2")); // unchanged line preserved

    // Verify raw file still has BOM
    let raw = std::fs::read_to_string(&path).unwrap();
    assert!(raw.starts_with('\u{FEFF}')); // BOM preserved in file
}
