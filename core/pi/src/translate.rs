use aic_agent::AgentEvent;
use serde_json::Value;

use crate::EventKind;

/// Turns Pi's raw session events into the tool's own events.
pub struct Translator {
    usage: Option<(u64, u64, f64)>,
}

impl Translator {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self { usage: None }
    }

    pub fn translate(&mut self, kind: &EventKind) -> Vec<AgentEvent> {
        match kind {
            EventKind::BadRecord(record) => vec![AgentEvent::Notice {
                text: format!("bad engine record: {record}"),
            }],
            EventKind::ProcessTrackingFailed { text } => {
                vec![AgentEvent::ProcessTrackingFailed { text: text.clone() }]
            }
            EventKind::Exited { code, stderr_tail } => vec![AgentEvent::Exited {
                code: *code,
                detail: stderr_tail.clone(),
            }],
            EventKind::Pi(record) => self.translate_pi(record),
        }
    }

    fn translate_pi(&mut self, record: &Value) -> Vec<AgentEvent> {
        let Some(kind) = record.get("type").and_then(Value::as_str) else {
            return Vec::new();
        };

        match kind {
            "agent_start" => vec![AgentEvent::RunStarted],
            "agent_settled" => vec![AgentEvent::RunSettled {
                aborted: record
                    .get("aborted")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            }],
            "message_update" => self.message_update(record),
            "message_end" => self.message_end(record),
            "tool_execution_start" => {
                let Some(call_id) = string_field(record, "toolCallId") else {
                    return Vec::new();
                };
                let Some(name) = string_field(record, "toolName") else {
                    return Vec::new();
                };
                let Some(args) = record.get("args") else {
                    return Vec::new();
                };
                vec![AgentEvent::ToolStarted {
                    call_id,
                    name,
                    args: args.clone(),
                }]
            }
            "tool_execution_update" => {
                let Some(call_id) = string_field(record, "toolCallId") else {
                    return Vec::new();
                };
                let Some(result) = record.get("partialResult") else {
                    return Vec::new();
                };
                let Some(text) = result.get("content").and_then(content_text) else {
                    return Vec::new();
                };
                vec![AgentEvent::ToolOutput { call_id, text }]
            }
            "tool_execution_end" => {
                let Some(call_id) = string_field(record, "toolCallId") else {
                    return Vec::new();
                };
                let text = record
                    .get("result")
                    .and_then(|result| result.get("content"))
                    .and_then(content_text)
                    .unwrap_or_default();
                vec![AgentEvent::ToolFinished {
                    call_id,
                    is_error: record
                        .get("isError")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    text,
                    duration_ms: record.get("durationMs").and_then(Value::as_u64),
                }]
            }
            "auto_retry_start" => {
                let Some(message) = string_field(record, "errorMessage") else {
                    return Vec::new();
                };
                let delay = record
                    .get("delayMs")
                    .and_then(Value::as_u64)
                    .map(round_milliseconds_to_seconds);
                let attempt = record.get("attempt").and_then(Value::as_u64);
                let max_attempts = record.get("maxAttempts").and_then(Value::as_u64);
                let mut detail = String::new();
                if let Some(delay) = delay {
                    detail.push_str(&format!(" in {delay}s"));
                }
                match (attempt, max_attempts) {
                    (Some(attempt), Some(max_attempts)) => {
                        detail.push_str(&format!(" (try {attempt} of {max_attempts})"));
                    }
                    (Some(attempt), None) => detail.push_str(&format!(" (try {attempt})")),
                    (None, Some(max_attempts)) => {
                        detail.push_str(&format!(" (of {max_attempts} tries)"));
                    }
                    (None, None) => {}
                }
                vec![AgentEvent::Notice {
                    text: format!("The engine is retrying{detail}: {message}"),
                }]
            }
            "auto_retry_end" => {
                if record.get("success").and_then(Value::as_bool) != Some(false) {
                    return Vec::new();
                }
                let Some(message) = string_field(record, "finalError") else {
                    return Vec::new();
                };
                vec![AgentEvent::Notice {
                    text: format!("The engine retry failed: {message}"),
                }]
            }
            "compaction_start" => {
                let Some(reason) = string_field(record, "reason") else {
                    return Vec::new();
                };
                vec![AgentEvent::Notice {
                    text: format!("The engine is compacting the session: {reason}"),
                }]
            }
            "extension_error" => {
                let Some(error) = string_field(record, "error") else {
                    return Vec::new();
                };
                vec![AgentEvent::Notice {
                    text: format!("The engine extension error: {error}"),
                }]
            }
            _ => Vec::new(),
        }
    }

    fn message_update(&mut self, record: &Value) -> Vec<AgentEvent> {
        if let Some(usage) = record.get("usage").and_then(usage) {
            self.usage = Some(usage);
        }

        let Some(event) = record.get("assistantMessageEvent") else {
            return Vec::new();
        };
        let Some(kind) = event.get("type").and_then(Value::as_str) else {
            return Vec::new();
        };
        let Some(text) = string_field(event, "delta") else {
            return Vec::new();
        };
        match kind {
            "text_delta" => vec![AgentEvent::TextDelta { text }],
            "thinking_delta" => vec![AgentEvent::ThinkingDelta { text }],
            _ => Vec::new(),
        }
    }

    fn message_end(&mut self, record: &Value) -> Vec<AgentEvent> {
        let Some(message) = record.get("message") else {
            return Vec::new();
        };
        let Some(role) = message.get("role").and_then(Value::as_str) else {
            return Vec::new();
        };

        match role {
            "user" => {
                let Some(text) = message.get("content").and_then(content_text) else {
                    return Vec::new();
                };
                vec![AgentEvent::UserMessage { text }]
            }
            "assistant" => {
                let mut events = Vec::new();
                let text = message
                    .get("content")
                    .and_then(content_text)
                    .unwrap_or_default();
                if !text.is_empty() {
                    events.push(AgentEvent::AssistantMessage { text });
                }
                if message.get("stopReason").and_then(Value::as_str) == Some("error") {
                    let text = message
                        .get("errorMessage")
                        .and_then(Value::as_str)
                        .filter(|text| !text.is_empty())
                        .unwrap_or("The model call failed and gave no reason.")
                        .to_string();
                    events.push(AgentEvent::ModelError { text });
                }
                if let Some((input_tokens, output_tokens, cost)) = self.usage.take() {
                    events.push(AgentEvent::Usage {
                        input_tokens,
                        output_tokens,
                        cost,
                    });
                }
                events
            }
            _ => Vec::new(),
        }
    }
}

fn string_field(value: &Value, name: &str) -> Option<String> {
    value.get(name).and_then(Value::as_str).map(str::to_string)
}

fn content_text(content: &Value) -> Option<String> {
    if let Some(text) = content.as_str() {
        return Some(text.to_string());
    }

    let blocks = content.as_array()?;
    let mut text = String::new();
    for block in blocks {
        if block.get("type").and_then(Value::as_str) == Some("text") {
            let part = block.get("text").and_then(Value::as_str)?;
            text.push_str(part);
        }
    }
    Some(text)
}

fn usage(value: &Value) -> Option<(u64, u64, f64)> {
    let input = value.get("input").and_then(Value::as_u64)?;
    let output = value.get("output").and_then(Value::as_u64)?;
    let cost = value
        .get("cost")
        .and_then(|cost| cost.get("total"))
        .and_then(Value::as_f64)?;
    Some((input, output, cost))
}

fn round_milliseconds_to_seconds(milliseconds: u64) -> u64 {
    (milliseconds / 1000 + u64::from(milliseconds % 1000 != 0)).max(1)
}
