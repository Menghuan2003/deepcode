#[test]
fn proto_types_exist() {
    // 验证 proto 生成的类型存在且可构造
    let req = retrace::ExecuteRequest {
        task_id: "test-1".to_string(),
        prompt: "hello".to_string(),
        model: None,
    };
    assert_eq!(req.task_id, "test-1");

    let event = retrace::AgentEvent {
        event: Some(retrace::agent_event::Event::TaskStarted(
            retrace::TaskStarted {
                task_id: "task-1".to_string(),
                timestamp: 0,
            },
        )),
    };
    assert!(event.event.is_some());
}
