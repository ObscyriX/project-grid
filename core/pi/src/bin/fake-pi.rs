use std::collections::VecDeque;
use std::env;
use std::io::{self, BufRead, BufWriter, Write};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

enum Input {
    Line(String),
    Closed,
}

enum Action {
    Continue,
    Play(String),
    Abort(Option<String>),
}

#[derive(PartialEq)]
enum PauseResult {
    Continue,
    Aborted,
    Closed,
}

struct QueuedPrompt {
    message: String,
}

fn usage() -> Value {
    json!({
        "input": 100,
        "output": 5,
        "cacheRead": 0,
        "cacheWrite": 0,
        "totalTokens": 105,
        "cost": {
            "input": 0,
            "output": 0,
            "cacheRead": 0,
            "cacheWrite": 0,
            "total": 0
        }
    })
}

fn text_assistant(text: &str) -> Value {
    json!({
        "role": "assistant",
        "content": [{"type": "text", "text": text}],
        "stopReason": "stop"
    })
}

fn tool_call() -> Value {
    json!({
        "type": "toolCall",
        "id": "call_1",
        "name": "bash",
        "arguments": {"command": "echo hi"}
    })
}

fn tool_assistant() -> Value {
    json!({
        "role": "assistant",
        "content": [tool_call()],
        "stopReason": "toolUse"
    })
}

fn write_record(out: &mut impl Write, record: &Value) -> io::Result<()> {
    let bytes = serde_json::to_vec(record).map_err(io::Error::other)?;
    out.write_all(&bytes)?;
    out.write_all(b"\n")?;
    out.flush()
}

fn write_raw_line(out: &mut impl Write, line: &[u8]) -> io::Result<()> {
    out.write_all(line)?;
    out.write_all(b"\n")?;
    out.flush()
}

fn write_raw_line_crlf(out: &mut impl Write, line: &[u8]) -> io::Result<()> {
    out.write_all(line)?;
    out.write_all(b"\r\n")?;
    out.flush()
}

fn write_response(
    out: &mut impl Write,
    id: Option<&str>,
    command: &str,
    success: bool,
    fields: Option<Value>,
) -> io::Result<()> {
    let mut record = json!({
        "type": "response",
        "command": command,
        "success": success
    });
    if let Some(id) = id {
        record["id"] = Value::String(id.to_string());
    }
    if let Some(fields) = fields {
        let object = record.as_object_mut().unwrap();
        for (key, value) in fields.as_object().unwrap() {
            object.insert(key.clone(), value.clone());
        }
    }
    write_record(out, &record)
}

fn read_commands(sender: mpsc::Sender<Input>) {
    let stdin = io::stdin();
    let mut stdin = stdin.lock();
    let mut buffer = Vec::new();
    loop {
        buffer.clear();
        match stdin.read_until(b'\n', &mut buffer) {
            Ok(0) => {
                let _ = sender.send(Input::Closed);
                return;
            }
            Ok(_) => {
                if buffer.last() == Some(&b'\n') {
                    buffer.pop();
                }
                if buffer.last() == Some(&b'\r') {
                    buffer.pop();
                }
                let line = String::from_utf8_lossy(&buffer).into_owned();
                if sender.send(Input::Line(line)).is_err() {
                    return;
                }
            }
            Err(_) => {
                let _ = sender.send(Input::Closed);
                return;
            }
        }
    }
}

fn handle_command(
    out: &mut impl Write,
    line: &str,
    streaming: &mut bool,
    queue: &mut VecDeque<QueuedPrompt>,
) -> Action {
    let parsed: Value = match serde_json::from_str(line) {
        Ok(value) => value,
        Err(error) => {
            let _ = write_response(
                out,
                None,
                "parse",
                false,
                Some(json!({"error": format!("Failed to parse command: {error}")})),
            );
            return Action::Continue;
        }
    };

    let id = parsed["id"].as_str().map(str::to_string);
    let id_ref = id.as_deref();
    let command = parsed["type"].as_str().unwrap_or("unknown").to_string();

    match command.as_str() {
        "get_state" => {
            let _ = write_response(
                out,
                id_ref,
                "get_state",
                true,
                Some(json!({
                    "data": {
                        "isStreaming": *streaming,
                        "sessionId": "fake",
                        "messageCount": 0,
                        "model": {"provider": "fake", "id": "fake-small"}
                    }
                })),
            );
        }
        "get_available_models" => {
            let _ = write_response(
                out,
                id_ref,
                "get_available_models",
                true,
                Some(json!({
                    "data": {
                        "models": [
                            {"provider": "fake", "id": "fake-small"},
                            {"provider": "fake", "id": "fake-large"}
                        ]
                    }
                })),
            );
        }
        "set_model" => {
            let provider = parsed["provider"].as_str();
            let model = parsed["modelId"].as_str();
            let known = provider == Some("fake")
                && matches!(model, Some("fake-small") | Some("fake-large"));
            if known {
                let model = model.unwrap();
                let _ = write_response(
                    out,
                    id_ref,
                    "set_model",
                    true,
                    Some(json!({
                        "data": {"provider": "fake", "id": model}
                    })),
                );
            } else {
                let _ = write_response(
                    out,
                    id_ref,
                    "set_model",
                    false,
                    Some(json!({"error": "Unknown model"})),
                );
            }
        }
        "set_thinking_level" => {
            let level = parsed["level"].as_str();
            let known = matches!(
                level,
                Some("off" | "minimal" | "low" | "medium" | "high" | "xhigh" | "max")
            );
            if known {
                let level = level.unwrap();
                let _ = write_response(
                    out,
                    id_ref,
                    "set_thinking_level",
                    true,
                    Some(json!({"data": {"level": level}})),
                );
            } else {
                let _ = write_response(
                    out,
                    id_ref,
                    "set_thinking_level",
                    false,
                    Some(json!({"error": "Unknown thinking level"})),
                );
            }
        }
        "prompt" => {
            if *streaming {
                if parsed.get("streamingBehavior").is_some() {
                    let message = parsed["message"].as_str().unwrap_or("").to_string();
                    let _ = write_response(
                        out,
                        id_ref,
                        "prompt",
                        true,
                        Some(json!({"data": {"disposition": "queued"}})),
                    );
                    queue.push_back(QueuedPrompt { message });
                } else {
                    let _ = write_response(
                        out,
                        id_ref,
                        "prompt",
                        false,
                        Some(json!({"error": "Agent is already streaming"})),
                    );
                }
            } else {
                let message = parsed["message"].as_str().unwrap_or("").to_string();
                let _ = write_response(
                    out,
                    id_ref,
                    "prompt",
                    true,
                    Some(json!({"data": {"disposition": "started"}})),
                );
                *streaming = true;
                return Action::Play(message);
            }
        }
        "clear_queue" => {
            let follow_up: Vec<String> = queue
                .drain(..)
                .map(|queued| queued.message)
                .collect();
            let _ = write_response(
                out,
                id_ref,
                "clear_queue",
                true,
                Some(json!({"data": {"followUp": follow_up}})),
            );
        }
        "abort" => {
            if *streaming {
                return Action::Abort(id);
            }
            queue.clear();
            let _ = write_response(out, id_ref, "abort", true, None);
        }
        _ => {
            let _ = write_response(
                out,
                id_ref,
                &command,
                false,
                Some(json!({"error": format!("Unknown command: {command}")})),
            );
        }
    }

    Action::Continue
}

fn abort_run(out: &mut impl Write, assistant: &Value) -> io::Result<()> {
    write_record(
        out,
        &json!({
            "type": "agent_end",
            "messages": [assistant],
            "willRetry": false
        }),
    )?;
    write_record(out, &json!({"type": "agent_settled", "aborted": true}))
}

fn write_abort_response(out: &mut impl Write, id: Option<String>) -> io::Result<()> {
    write_response(out, id.as_deref(), "abort", true, None)
}

fn pause_slow(
    out: &mut impl Write,
    receiver: &Receiver<Input>,
    streaming: &mut bool,
    queue: &mut VecDeque<QueuedPrompt>,
    duration: Duration,
) -> PauseResult {
    loop {
        match receiver.recv_timeout(duration) {
            Ok(Input::Closed) => return PauseResult::Closed,
            Ok(Input::Line(line)) => match handle_command(out, &line, streaming, queue) {
                Action::Abort(id) => {
                    queue.clear();
                    let assistant = text_assistant("");
                    let _ = abort_run(out, &assistant);
                    *streaming = false;
                    let _ = write_abort_response(out, id);
                    return PauseResult::Aborted;
                }
                Action::Continue => continue,
                Action::Play(_) => return PauseResult::Continue,
            },
            Err(RecvTimeoutError::Timeout) => return PauseResult::Continue,
            Err(RecvTimeoutError::Disconnected) => return PauseResult::Closed,
        }
    }
}

fn emit_record(
    out: &mut impl Write,
    receiver: &Receiver<Input>,
    streaming: &mut bool,
    queue: &mut VecDeque<QueuedPrompt>,
    record: &Value,
    pause: Duration,
) -> PauseResult {
    if write_record(out, record).is_err() {
        return PauseResult::Closed;
    }
    pause_slow(out, receiver, streaming, queue, pause)
}

fn play_basic(
    out: &mut impl Write,
    receiver: &Receiver<Input>,
    streaming: &mut bool,
    queue: &mut VecDeque<QueuedPrompt>,
    prompt: &str,
    pause: Duration,
    garbage: bool,
    big: bool,
    slow: bool,
) -> PauseResult {
    let user = json!({"role": "user", "content": prompt, "timestamp": 1733234401000i64});
    let mut result = emit_record(
        out,
        receiver,
        streaming,
        queue,
        &json!({"type": "agent_start"}),
        pause,
    );
    if result != PauseResult::Continue {
        return result;
    }

    if garbage {
        if write_raw_line(out, b"this is not json").is_err() {
            return PauseResult::Closed;
        }
        result = pause_slow(out, receiver, streaming, queue, pause);
        if result != PauseResult::Continue {
            return result;
        }
        if write_raw_line_crlf(out, br#"{"type":"garbage_cr","message":"ok"}"#).is_err() {
            return PauseResult::Closed;
        }
        result = pause_slow(out, receiver, streaming, queue, pause);
        if result != PauseResult::Continue {
            return result;
        }
        let unicode = format!(
            "{{\"type\":\"garbage_unicode\",\"message\":\"raw{}separator\"}}",
            '\u{2028}'
        );
        if write_raw_line(out, unicode.as_bytes()).is_err() {
            return PauseResult::Closed;
        }
        result = pause_slow(out, receiver, streaming, queue, pause);
        if result != PauseResult::Continue {
            return result;
        }
    }

    let records = [
        json!({"type": "turn_start"}),
        json!({"type": "message_start", "message": user.clone()}),
        json!({"type": "message_end", "message": user}),
        json!({
            "type": "message_start",
            "message": {"role": "assistant", "content": [], "stopReason": "pending"}
        }),
        json!({
            "type": "message_update",
            "usage": usage(),
            "assistantMessageEvent": {"type": "text_start", "contentIndex": 0}
        }),
    ];
    for record in records {
        result = emit_record(out, receiver, streaming, queue, &record, pause);
        if result != PauseResult::Continue {
            return result;
        }
    }

    if big {
        let text = "x".repeat(200_000);
        result = emit_record(
            out,
            receiver,
            streaming,
            queue,
            &json!({
                "type": "message_update",
                "usage": usage(),
                "assistantMessageEvent": {
                    "type": "text_delta",
                    "contentIndex": 0,
                    "delta": text
                }
            }),
            pause,
        );
        if result != PauseResult::Continue {
            return result;
        }
    } else if slow {
        for _ in 0..50 {
            result = emit_record(
                out,
                receiver,
                streaming,
                queue,
                &json!({
                    "type": "message_update",
                    "usage": usage(),
                    "assistantMessageEvent": {
                        "type": "text_delta",
                        "contentIndex": 0,
                        "delta": "x"
                    }
                }),
                pause,
            );
            if result != PauseResult::Continue {
                return result;
            }
        }
    } else {
        for delta in ["Hello ", "from fake engine"] {
            result = emit_record(
                out,
                receiver,
                streaming,
                queue,
                &json!({
                    "type": "message_update",
                    "usage": usage(),
                    "assistantMessageEvent": {
                        "type": "text_delta",
                        "contentIndex": 0,
                        "delta": delta
                    }
                }),
                pause,
            );
            if result != PauseResult::Continue {
                return result;
            }
        }
    }

    let final_text = if big {
        "x".repeat(200_000)
    } else if slow {
        "x".repeat(50)
    } else {
        "Hello from fake engine".to_string()
    };
    let assistant = text_assistant(&final_text);

    result = emit_record(
        out,
        receiver,
        streaming,
        queue,
        &json!({
            "type": "message_update",
            "usage": usage(),
            "assistantMessageEvent": {
                "type": "text_end",
                "contentIndex": 0,
                "content": final_text
            }
        }),
        pause,
    );
    if result != PauseResult::Continue {
        return result;
    }

    let tail = [
        json!({"type": "message_end", "message": assistant.clone()}),
        json!({"type": "turn_end", "message": assistant.clone(), "toolResults": []}),
        json!({
            "type": "agent_end",
            "messages": [assistant],
            "willRetry": false
        }),
    ];
    for record in tail {
        result = emit_record(out, receiver, streaming, queue, &record, pause);
        if result != PauseResult::Continue {
            return result;
        }
    }

    PauseResult::Continue
}

fn play_echo(
    out: &mut impl Write,
    receiver: &Receiver<Input>,
    streaming: &mut bool,
    queue: &mut VecDeque<QueuedPrompt>,
    prompt: &str,
) -> PauseResult {
    let pause = Duration::from_millis(10);
    let user = json!({"role": "user", "content": prompt, "timestamp": 1733234401000i64});
    let assistant = text_assistant(prompt);
    let records = [
        json!({"type": "agent_start"}),
        json!({"type": "turn_start"}),
        json!({"type": "message_start", "message": user.clone()}),
        json!({"type": "message_end", "message": user}),
        json!({
            "type": "message_start",
            "message": {"role": "assistant", "content": [], "stopReason": "pending"}
        }),
        json!({
            "type": "message_update",
            "usage": usage(),
            "assistantMessageEvent": {"type": "text_start", "contentIndex": 0}
        }),
        json!({
            "type": "message_update",
            "usage": usage(),
            "assistantMessageEvent": {
                "type": "text_delta",
                "contentIndex": 0,
                "delta": prompt
            }
        }),
        json!({
            "type": "message_update",
            "usage": usage(),
            "assistantMessageEvent": {
                "type": "text_end",
                "contentIndex": 0,
                "content": prompt
            }
        }),
        json!({"type": "message_end", "message": assistant.clone()}),
        json!({"type": "turn_end", "message": assistant.clone(), "toolResults": []}),
        json!({
            "type": "agent_end",
            "messages": [assistant],
            "willRetry": false
        }),
    ];

    for record in records {
        let result = emit_record(out, receiver, streaming, queue, &record, pause);
        if result != PauseResult::Continue {
            return result;
        }
    }

    PauseResult::Continue
}

fn play_error(
    out: &mut impl Write,
    receiver: &Receiver<Input>,
    streaming: &mut bool,
    queue: &mut VecDeque<QueuedPrompt>,
    prompt: &str,
) -> PauseResult {
    let pause = Duration::from_millis(10);
    let user = json!({"role": "user", "content": prompt, "timestamp": 1733234401000i64});
    let failed_assistant = json!({
        "role": "assistant",
        "content": [],
        "stopReason": "error",
        "errorMessage": "404 Not Found: the model is not available to this API key"
    });
    let records = [
        json!({"type": "agent_start"}),
        json!({"type": "turn_start"}),
        json!({"type": "message_start", "message": user.clone()}),
        json!({"type": "message_end", "message": user}),
        json!({
            "type": "message_start",
            "message": {"role": "assistant", "content": [], "stopReason": "pending"}
        }),
        json!({"type": "message_end", "message": failed_assistant.clone()}),
        json!({"type": "turn_end", "message": failed_assistant.clone(), "toolResults": []}),
        json!({
            "type": "agent_end",
            "messages": [failed_assistant],
            "willRetry": false
        }),
    ];

    for record in records {
        let result = emit_record(out, receiver, streaming, queue, &record, pause);
        if result != PauseResult::Continue {
            return result;
        }
    }

    PauseResult::Continue
}

fn play_retry(
    out: &mut impl Write,
    receiver: &Receiver<Input>,
    streaming: &mut bool,
    queue: &mut VecDeque<QueuedPrompt>,
    prompt: &str,
) -> PauseResult {
    let pause = Duration::from_millis(10);
    let user = json!({"role": "user", "content": prompt, "timestamp": 1733234401000i64});

    let mut result = emit_record(
        out,
        receiver,
        streaming,
        queue,
        &json!({"type": "agent_start"}),
        pause,
    );
    if result != PauseResult::Continue {
        return result;
    }

    for record in [
        json!({"type": "turn_start"}),
        json!({"type": "message_start", "message": user.clone()}),
        json!({"type": "message_end", "message": user}),
    ] {
        result = emit_record(out, receiver, streaming, queue, &record, pause);
        if result != PauseResult::Continue {
            return result;
        }
    }

    result = emit_record(
        out,
        receiver,
        streaming,
        queue,
        &json!({
            "type": "auto_retry_start",
            "attempt": 1,
            "maxAttempts": 3,
            "delayMs": 1000,
            "errorMessage": "429 Too Many Requests: slow down"
        }),
        pause,
    );
    if result != PauseResult::Continue {
        return result;
    }

    for _ in 0..10 {
        result = pause_slow(out, receiver, streaming, queue, Duration::from_millis(100));
        if result != PauseResult::Continue {
            return result;
        }
    }

    result = emit_record(
        out,
        receiver,
        streaming,
        queue,
        &json!({"type": "auto_retry_end", "success": true, "attempt": 1}),
        pause,
    );
    if result != PauseResult::Continue {
        return result;
    }

    let final_text = "Recovered after a retry.";
    let assistant = text_assistant(final_text);
    let records = [
        json!({
            "type": "message_start",
            "message": {"role": "assistant", "content": [], "stopReason": "pending"}
        }),
        json!({
            "type": "message_update",
            "usage": usage(),
            "assistantMessageEvent": {"type": "text_start", "contentIndex": 0}
        }),
        json!({
            "type": "message_update",
            "usage": usage(),
            "assistantMessageEvent": {
                "type": "text_delta",
                "contentIndex": 0,
                "delta": "Recovered "
            }
        }),
        json!({
            "type": "message_update",
            "usage": usage(),
            "assistantMessageEvent": {
                "type": "text_delta",
                "contentIndex": 0,
                "delta": "after a retry."
            }
        }),
        json!({
            "type": "message_update",
            "usage": usage(),
            "assistantMessageEvent": {
                "type": "text_end",
                "contentIndex": 0,
                "content": final_text
            }
        }),
        json!({"type": "message_end", "message": assistant.clone()}),
        json!({"type": "turn_end", "message": assistant.clone(), "toolResults": []}),
        json!({
            "type": "agent_end",
            "messages": [assistant],
            "willRetry": false
        }),
    ];

    for record in records {
        result = emit_record(out, receiver, streaming, queue, &record, pause);
        if result != PauseResult::Continue {
            return result;
        }
    }

    PauseResult::Continue
}

fn play_wait(
    out: &mut impl Write,
    receiver: &Receiver<Input>,
    streaming: &mut bool,
    queue: &mut VecDeque<QueuedPrompt>,
    prompt: &str,
) -> PauseResult {
    let pause = Duration::from_millis(10);
    let user = json!({"role": "user", "content": prompt, "timestamp": 1733234401000i64});

    let mut result = emit_record(
        out,
        receiver,
        streaming,
        queue,
        &json!({"type": "agent_start"}),
        pause,
    );
    if result != PauseResult::Continue {
        return result;
    }

    for record in [
        json!({"type": "turn_start"}),
        json!({"type": "message_start", "message": user.clone()}),
        json!({"type": "message_end", "message": user}),
    ] {
        result = emit_record(out, receiver, streaming, queue, &record, pause);
        if result != PauseResult::Continue {
            return result;
        }
    }

    for _ in 0..80 {
        result = pause_slow(out, receiver, streaming, queue, Duration::from_millis(100));
        if result != PauseResult::Continue {
            return result;
        }
    }

    let final_text = "Hello from fake engine";
    let assistant = text_assistant(final_text);
    let records = [
        json!({
            "type": "message_start",
            "message": {"role": "assistant", "content": [], "stopReason": "pending"}
        }),
        json!({
            "type": "message_update",
            "usage": usage(),
            "assistantMessageEvent": {"type": "text_start", "contentIndex": 0}
        }),
        json!({
            "type": "message_update",
            "usage": usage(),
            "assistantMessageEvent": {
                "type": "text_delta",
                "contentIndex": 0,
                "delta": "Hello "
            }
        }),
        json!({
            "type": "message_update",
            "usage": usage(),
            "assistantMessageEvent": {
                "type": "text_delta",
                "contentIndex": 0,
                "delta": "from fake engine"
            }
        }),
        json!({
            "type": "message_update",
            "usage": usage(),
            "assistantMessageEvent": {
                "type": "text_end",
                "contentIndex": 0,
                "content": final_text
            }
        }),
        json!({"type": "message_end", "message": assistant.clone()}),
        json!({"type": "turn_end", "message": assistant.clone(), "toolResults": []}),
        json!({
            "type": "agent_end",
            "messages": [assistant],
            "willRetry": false
        }),
    ];

    for record in records {
        result = emit_record(out, receiver, streaming, queue, &record, pause);
        if result != PauseResult::Continue {
            return result;
        }
    }

    PauseResult::Continue
}

fn play_tool(
    out: &mut impl Write,
    receiver: &Receiver<Input>,
    streaming: &mut bool,
    queue: &mut VecDeque<QueuedPrompt>,
    prompt: &str,
) -> PauseResult {
    let pause = Duration::from_millis(10);
    let user = json!({"role": "user", "content": prompt, "timestamp": 1733234401000i64});
    let tool_assistant = tool_assistant();
    let done_assistant = text_assistant("Done.");

    let records = [
        json!({"type": "agent_start"}),
        json!({"type": "turn_start"}),
        json!({"type": "message_start", "message": user.clone()}),
        json!({"type": "message_end", "message": user}),
        json!({
            "type": "message_start",
            "message": {"role": "assistant", "content": [], "stopReason": "pending"}
        }),
        json!({
            "type": "message_update",
            "usage": usage(),
            "assistantMessageEvent": {
                "type": "toolcall_start",
                "contentIndex": 0,
                "id": "call_1",
                "toolName": "bash"
            }
        }),
        json!({
            "type": "message_update",
            "usage": usage(),
            "assistantMessageEvent": {
                "type": "toolcall_delta",
                "contentIndex": 0,
                "delta": "{\"command\":\"echo hi\"}"
            }
        }),
        json!({
            "type": "message_update",
            "usage": usage(),
            "assistantMessageEvent": {
                "type": "toolcall_end",
                "contentIndex": 0,
                "toolCall": tool_call()
            }
        }),
        json!({"type": "message_end", "message": tool_assistant.clone()}),
        json!({
            "type": "tool_execution_start",
            "toolCallId": "call_1",
            "toolName": "bash",
            "args": {"command": "echo hi"}
        }),
        json!({
            "type": "tool_execution_update",
            "toolCallId": "call_1",
            "toolName": "bash",
            "args": {"command": "echo hi"},
            "partialResult": {
                "content": [{"type": "text", "text": "hi\n"}],
                "details": {}
            }
        }),
        json!({
            "type": "tool_execution_end",
            "toolCallId": "call_1",
            "toolName": "bash",
            "result": {
                "content": [{"type": "text", "text": "hi\n"}],
                "details": {}
            },
            "isError": false,
            "durationMs": 12
        }),
        json!({"type": "turn_end", "message": tool_assistant.clone(), "toolResults": []}),
        json!({"type": "turn_start"}),
        json!({
            "type": "message_start",
            "message": {"role": "assistant", "content": [], "stopReason": "pending"}
        }),
        json!({
            "type": "message_update",
            "usage": usage(),
            "assistantMessageEvent": {"type": "text_start", "contentIndex": 0}
        }),
        json!({
            "type": "message_update",
            "usage": usage(),
            "assistantMessageEvent": {
                "type": "text_delta",
                "contentIndex": 0,
                "delta": "Done."
            }
        }),
        json!({
            "type": "message_update",
            "usage": usage(),
            "assistantMessageEvent": {
                "type": "text_end",
                "contentIndex": 0,
                "content": "Done."
            }
        }),
        json!({"type": "message_end", "message": done_assistant.clone()}),
        json!({"type": "turn_end", "message": done_assistant.clone(), "toolResults": []}),
        json!({
            "type": "agent_end",
            "messages": [tool_assistant, done_assistant.clone()],
            "willRetry": false
        }),
    ];

    for record in records {
        let result = emit_record(out, receiver, streaming, queue, &record, pause);
        if result != PauseResult::Continue {
            return result;
        }
    }

    PauseResult::Continue
}

fn play_crash(out: &mut impl Write, prompt: &str) {
    let user = json!({"role": "user", "content": prompt, "timestamp": 1733234401000i64});
    let records = [
        json!({"type": "agent_start"}),
        json!({"type": "turn_start"}),
        json!({"type": "message_start", "message": user.clone()}),
        json!({"type": "message_end", "message": user}),
        json!({
            "type": "message_start",
            "message": {"role": "assistant", "content": [], "stopReason": "pending"}
        }),
        json!({
            "type": "message_update",
            "usage": usage(),
            "assistantMessageEvent": {"type": "text_start", "contentIndex": 0}
        }),
        json!({
            "type": "message_update",
            "usage": usage(),
            "assistantMessageEvent": {
                "type": "text_delta",
                "contentIndex": 0,
                "delta": "Hello "
            }
        }),
    ];
    for record in records {
        if write_record(out, &record).is_err() {
            std::process::exit(3);
        }
    }
    eprintln!("fake-engine: simulated crash");
    std::process::exit(3);
}

fn validate_mode(args: &[String]) -> bool {
    args.windows(2)
        .any(|pair| pair[0] == "--mode" && pair[1] == "rpc")
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--version") {
        println!("fake-engine {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if !validate_mode(&args) {
        eprintln!("fake-engine: --mode rpc is required");
        std::process::exit(2);
    }

    let scenario = env::var("FAKE_PI_SCENARIO").unwrap_or_else(|_| {
        args.windows(2)
            .find(|pair| pair[0] == "--model")
            .map(|pair| pair[1].as_str())
            .filter(|model| model.starts_with("scenario:"))
            .map(|model| model.trim_start_matches("scenario:").to_string())
            .unwrap_or_else(|| "basic".to_string())
    });
    if !matches!(
        scenario.as_str(),
        "basic"
            | "echo"
            | "tool"
            | "slow"
            | "garbage"
            | "big"
            | "crash"
            | "error"
            | "retry"
            | "wait"
            | "silent"
    ) {
        eprintln!("fake-engine: unknown scenario: {scenario}");
        std::process::exit(2);
    }

    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || read_commands(sender));

    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    let mut streaming = false;
    let mut queue = VecDeque::new();

    if scenario == "silent" {
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return;
            }
            match receiver.recv_timeout(remaining) {
                Ok(_) => continue,
                Err(RecvTimeoutError::Timeout) => return,
                Err(RecvTimeoutError::Disconnected) => {
                    let remaining = deadline.saturating_duration_since(Instant::now());
                    if remaining.is_zero() {
                        return;
                    }
                    thread::sleep(remaining);
                    return;
                }
            }
        }
    }

    loop {
        let input = match receiver.recv() {
            Ok(input) => input,
            Err(_) => return,
        };
        match input {
            Input::Closed => return,
            Input::Line(line) => {
                match handle_command(&mut out, &line, &mut streaming, &mut queue) {
                    Action::Continue | Action::Abort(_) => {}
                    Action::Play(mut prompt) => loop {
                        let result = match scenario.as_str() {
                            "basic" => play_basic(
                                &mut out,
                                &receiver,
                                &mut streaming,
                                &mut queue,
                                &prompt,
                                Duration::from_millis(10),
                                false,
                                false,
                                false,
                            ),
                            "echo" => {
                                play_echo(&mut out, &receiver, &mut streaming, &mut queue, &prompt)
                            }
                            "tool" => {
                                play_tool(&mut out, &receiver, &mut streaming, &mut queue, &prompt)
                            }
                            "slow" => play_basic(
                                &mut out,
                                &receiver,
                                &mut streaming,
                                &mut queue,
                                &prompt,
                                Duration::from_millis(100),
                                false,
                                false,
                                true,
                            ),
                            "garbage" => play_basic(
                                &mut out,
                                &receiver,
                                &mut streaming,
                                &mut queue,
                                &prompt,
                                Duration::from_millis(10),
                                true,
                                false,
                                false,
                            ),
                            "big" => play_basic(
                                &mut out,
                                &receiver,
                                &mut streaming,
                                &mut queue,
                                &prompt,
                                Duration::from_millis(10),
                                false,
                                true,
                                false,
                            ),
                            "crash" => {
                                play_crash(&mut out, &prompt);
                                PauseResult::Closed
                            }
                            "error" => {
                                play_error(&mut out, &receiver, &mut streaming, &mut queue, &prompt)
                            }
                            "retry" => {
                                play_retry(&mut out, &receiver, &mut streaming, &mut queue, &prompt)
                            }
                            "wait" => {
                                play_wait(&mut out, &receiver, &mut streaming, &mut queue, &prompt)
                            }
                            _ => PauseResult::Closed,
                        };

                        match result {
                            PauseResult::Continue => {
                                if let Some(next) = queue.pop_front() {
                                    prompt = next.message;
                                    continue;
                                }
                                streaming = false;
                                if write_record(
                                    &mut out,
                                    &json!({"type": "agent_settled", "aborted": false}),
                                )
                                .is_err()
                                {
                                    return;
                                }
                                break;
                            }
                            PauseResult::Closed => return,
                            PauseResult::Aborted => {
                                queue.clear();
                                streaming = false;
                                break;
                            }
                        }
                    },
                }
            }
        }
    }
}
