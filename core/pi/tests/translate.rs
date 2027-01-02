use aic_agent::AgentEvent;
use aic_pi::{EventKind, Translator};
use serde_json::{json, Value};

fn one(t: &mut Translator, record: Value) -> Vec<AgentEvent> {
    t.translate(&EventKind::Pi(record))
}

fn usage(input: u64, output: u64, cost: f64) -> Value {
    json!({"input": input, "output": output, "cacheRead": 0, "cacheWrite": 0,
           "totalTokens": input + output,
           "cost": {"input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0, "total": cost}})
}

fn has_standalone_pi(text: &str) -> bool {
    text.split(|character: char| !character.is_alphanumeric())
        .any(|word| word.eq_ignore_ascii_case("pi"))
}

fn assert_neutral_engine_notice(text: &str) {
    assert!(text.to_ascii_lowercase().contains("engine"), "{text:?}");
    assert!(!has_standalone_pi(text), "{text:?}");
}

#[test]
fn run_start_and_settle() {
    let mut t = Translator::new();
    assert_eq!(one(&mut t, json!({"type": "agent_start"})), [AgentEvent::RunStarted]);
    assert_eq!(
        one(&mut t, json!({"type": "agent_settled", "aborted": true})),
        [AgentEvent::RunSettled { aborted: true }]
    );
    assert_eq!(
        one(&mut t, json!({"type": "agent_settled"})),
        [AgentEvent::RunSettled { aborted: false }]
    );
}

#[test]
fn user_message_as_string_or_blocks() {
    let mut t = Translator::new();
    assert_eq!(
        one(&mut t, json!({"type": "message_end", "message": {"role": "user", "content": "Hi"}})),
        [AgentEvent::UserMessage { text: "Hi".into() }]
    );
    assert_eq!(
        one(
            &mut t,
            json!({"type": "message_end", "message": {"role": "user", "content": [
                {"type": "text", "text": "a"}, {"type": "image", "data": "x"}, {"type": "text", "text": "b"}]}})
        ),
        [AgentEvent::UserMessage { text: "ab".into() }]
    );
}

#[test]
fn text_and_thinking_deltas() {
    let mut t = Translator::new();
    let delta = |kind: &str, text: &str| {
        json!({"type": "message_update", "usage": usage(1, 1, 0.0),
               "assistantMessageEvent": {"type": kind, "contentIndex": 0, "delta": text}})
    };
    assert_eq!(
        one(&mut t, delta("text_delta", "Hel")),
        [AgentEvent::TextDelta { text: "Hel".into() }]
    );
    assert_eq!(
        one(&mut t, delta("thinking_delta", "hm")),
        [AgentEvent::ThinkingDelta { text: "hm".into() }]
    );
    assert!(one(&mut t, delta("toolcall_delta", "{")).is_empty());
    assert!(one(&mut t, delta("text_start", "")).is_empty());
}

#[test]
fn assistant_message_end_gives_the_text_then_the_latest_usage_once() {
    let mut t = Translator::new();
    one(&mut t, json!({"type": "message_update", "usage": usage(100, 1, 0.01),
        "assistantMessageEvent": {"type": "text_delta", "contentIndex": 0, "delta": "Hello"}}));
    one(&mut t, json!({"type": "message_update", "usage": usage(100, 5, 0.02),
        "assistantMessageEvent": {"type": "text_end", "contentIndex": 0, "content": "Hello"}}));
    let end = json!({"type": "message_end", "message": {"role": "assistant", "content": [
        {"type": "text", "text": "Hel"}, {"type": "toolCall", "id": "c", "name": "bash"}, {"type": "text", "text": "lo"}]}});
    assert_eq!(
        one(&mut t, end.clone()),
        [
            AgentEvent::AssistantMessage { text: "Hello".into() },
            AgentEvent::Usage { input_tokens: 100, output_tokens: 5, cost: 0.02 },
        ]
    );
    // No update since the last message: no usage is repeated.
    assert_eq!(
        one(&mut t, end),
        [AgentEvent::AssistantMessage { text: "Hello".into() }]
    );
}

#[test]
fn assistant_message_with_no_text_gives_only_usage() {
    let mut t = Translator::new();
    one(&mut t, json!({"type": "message_update", "usage": usage(7, 3, 0.5),
        "assistantMessageEvent": {"type": "toolcall_start", "contentIndex": 0, "id": "c", "toolName": "bash"}}));
    assert_eq!(
        one(&mut t, json!({"type": "message_end", "message": {"role": "assistant",
            "content": [{"type": "toolCall", "id": "c", "name": "bash"}]}})),
        [AgentEvent::Usage { input_tokens: 7, output_tokens: 3, cost: 0.5 }]
    );
}

#[test]
fn tool_lifecycle() {
    let mut t = Translator::new();
    assert_eq!(
        one(&mut t, json!({"type": "tool_execution_start", "toolCallId": "c1", "toolName": "bash",
            "args": {"command": "ls"}})),
        [AgentEvent::ToolStarted { call_id: "c1".into(), name: "bash".into(), args: json!({"command": "ls"}) }]
    );
    assert_eq!(
        one(&mut t, json!({"type": "tool_execution_update", "toolCallId": "c1", "toolName": "bash",
            "partialResult": {"content": [{"type": "text", "text": "par"}, {"type": "text", "text": "tial"}]}})),
        [AgentEvent::ToolOutput { call_id: "c1".into(), text: "partial".into() }]
    );
    assert_eq!(
        one(&mut t, json!({"type": "tool_execution_end", "toolCallId": "c1", "toolName": "bash",
            "result": {"content": [{"type": "text", "text": "done"}]}, "isError": true, "durationMs": 12})),
        [AgentEvent::ToolFinished { call_id: "c1".into(), is_error: true, text: "done".into(), duration_ms: Some(12) }]
    );
    assert_eq!(
        one(&mut t, json!({"type": "tool_execution_end", "toolCallId": "c2", "toolName": "read"})),
        [AgentEvent::ToolFinished { call_id: "c2".into(), is_error: false, text: String::new(), duration_ms: None }]
    );
}

#[test]
fn retries_compaction_and_extension_errors_become_notices() {
    let mut t = Translator::new();
    let notice = |events: Vec<AgentEvent>| match events.as_slice() {
        [AgentEvent::Notice { text }] => text.clone(),
        other => panic!("expected one notice, got {other:?}"),
    };
    let retry = notice(one(&mut t, json!({"type": "auto_retry_start", "attempt": 1, "maxAttempts": 3,
        "delayMs": 2000, "errorMessage": "529 overloaded"})));
    assert!(retry.contains("529 overloaded"));
    assert_neutral_engine_notice(&retry);
    let failed = notice(one(&mut t, json!({"type": "auto_retry_end", "success": false,
        "finalError": "gave up"})));
    assert!(failed.contains("gave up"));
    assert_neutral_engine_notice(&failed);
    let compacting = notice(one(&mut t, json!({"type": "compaction_start", "reason": "threshold"})));
    assert!(compacting.contains("threshold"));
    assert_neutral_engine_notice(&compacting);
    let extension = notice(one(&mut t, json!({"type": "extension_error", "error": "boom"})));
    assert!(extension.contains("boom"));
    assert_neutral_engine_notice(&extension);
    assert!(one(&mut t, json!({"type": "auto_retry_end", "success": true, "attempt": 2})).is_empty());
}

#[test]
fn bad_records_and_exit() {
    let mut t = Translator::new();
    match t.translate(&EventKind::BadRecord("not json".into())).as_slice() {
        [AgentEvent::Notice { text }] => {
            assert!(text.contains("not json"));
            assert_neutral_engine_notice(text);
        }
        other => panic!("expected one notice, got {other:?}"),
    }
    assert_eq!(
        t.translate(&EventKind::Exited { code: Some(3), stderr_tail: "oops".into() }),
        [AgentEvent::Exited { code: Some(3), detail: "oops".into() }]
    );
}

#[test]
fn records_the_tool_does_not_use_or_cannot_read_give_nothing() {
    let mut t = Translator::new();
    for record in [
        json!({"type": "turn_start"}),
        json!({"type": "turn_end"}),
        json!({"type": "agent_end", "messages": []}),
        json!({"type": "message_start", "message": {"role": "assistant"}}),
        json!({"type": "queue_update", "steering": [], "followUp": []}),
        json!({"type": "message_update"}),
        json!({"type": "message_end"}),
        json!({"type": "tool_execution_start"}),
        json!({"no_type": true}),
        json!("just a string"),
    ] {
        assert!(one(&mut t, record.clone()).is_empty(), "{record} should give nothing");
    }
}

#[test]
fn an_assistant_reply_that_failed_gives_a_model_error() {
    let mut t = Translator::new();
    let end = |message: Value| json!({"type": "message_end", "message": message});

    let empty = one(&mut t, end(json!({"role": "assistant", "content": [], "stopReason": "error",
        "errorMessage": "404 model not available to this API key"})));
    assert_eq!(empty, [AgentEvent::ModelError { text: "404 model not available to this API key".into() }]);

    let no_content = one(&mut t, end(json!({"role": "assistant", "stopReason": "error", "errorMessage": "405 Method Not Allowed"})));
    assert_eq!(no_content, [AgentEvent::ModelError { text: "405 Method Not Allowed".into() }]);

    let partial = one(&mut t, end(json!({"role": "assistant", "content": [{"type": "text", "text": "Half an ans"}],
        "stopReason": "error", "errorMessage": "connection reset"})));
    assert_eq!(
        partial,
        [AgentEvent::AssistantMessage { text: "Half an ans".into() }, AgentEvent::ModelError { text: "connection reset".into() }],
        "text that did arrive comes first"
    );

    match one(&mut t, end(json!({"role": "assistant", "content": [], "stopReason": "error"}))).as_slice() {
        [AgentEvent::ModelError { text }] => assert!(!text.is_empty(), "a failure with no message still says something"),
        other => panic!("expected one model error, got {other:?}"),
    }

    for reason in ["stop", "aborted", "length", "toolUse"] {
        let fine = one(&mut t, end(json!({"role": "assistant", "content": [{"type": "text", "text": "ok"}], "stopReason": reason})));
        assert_eq!(fine, [AgentEvent::AssistantMessage { text: "ok".into() }], "{reason} is not a failure");
    }
    assert!(one(&mut t, end(json!({"role": "user", "content": "hi", "stopReason": "error", "errorMessage": "x"})))
        .iter()
        .all(|e| !matches!(e, AgentEvent::ModelError { .. })));
}

#[test]
fn a_failed_reply_still_reports_its_usage_once() {
    let mut t = Translator::new();
    one(&mut t, json!({"type": "message_update", "assistantMessageEvent": {"type": "text_delta", "delta": "x"},
        "usage": {"input": 7, "output": 1, "cost": {"total": 0.5}}}));
    let events = one(&mut t, json!({"type": "message_end", "message": {"role": "assistant", "content": [],
        "stopReason": "error", "errorMessage": "boom"}}));
    assert_eq!(
        events,
        [AgentEvent::ModelError { text: "boom".into() }, AgentEvent::Usage { input_tokens: 7, output_tokens: 1, cost: 0.5 }]
    );
}

#[test]
fn a_retry_notice_says_how_long_and_which_try() {
    let mut t = Translator::new();
    let text = match one(&mut t, json!({"type": "auto_retry_start", "attempt": 2, "maxAttempts": 3, "delayMs": 4000,
        "errorMessage": "429 slow down"})).as_slice() {
        [AgentEvent::Notice { text }] => text.clone(),
        other => panic!("expected one notice, got {other:?}"),
    };
    assert_eq!(text, "The engine is retrying in 4s (try 2 of 3): 429 slow down");
    let plain = one(&mut t, json!({"type": "auto_retry_start", "errorMessage": "429 slow down"}));
    assert_eq!(plain, [AgentEvent::Notice { text: "The engine is retrying: 429 slow down".into() }]);
    let half = match one(&mut t, json!({"type": "auto_retry_start", "delayMs": 1500, "errorMessage": "x"})).as_slice() {
        [AgentEvent::Notice { text }] => text.clone(),
        other => panic!("expected one notice, got {other:?}"),
    };
    assert!(half.contains('x') && half.starts_with("The engine is retrying"), "got {half}");
}
