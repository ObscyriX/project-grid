use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

const WAIT: Duration = Duration::from_secs(10);

const BASIC_TYPES: [&str; 13] = [
    "agent_start",
    "turn_start",
    "message_start",
    "message_end",
    "message_start",
    "message_update",
    "message_update",
    "message_update",
    "message_update",
    "message_end",
    "turn_end",
    "agent_end",
    "agent_settled",
];

struct Fake {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<String>,
    stderr: Receiver<String>,
}

impl Fake {
    fn start(scenario: &str) -> Fake {
        Fake::start_with(Some(scenario), &["--mode", "rpc"])
    }

    fn start_with(scenario: Option<&str>, args: &[&str]) -> Fake {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_fake-pi"));
        cmd.args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .env_remove("FAKE_PI_SCENARIO");
        if let Some(name) = scenario {
            cmd.env("FAKE_PI_SCENARIO", name);
        }
        let mut child = cmd.spawn().expect("fake-pi should start");
        let stdin = child.stdin.take();

        let stdout = child.stdout.take().unwrap();
        let (line_tx, lines) = channel();
        thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let mut buf = Vec::new();
                match reader.read_until(b'\n', &mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        if buf.last() == Some(&b'\n') {
                            buf.pop();
                        }
                        let line = String::from_utf8_lossy(&buf).into_owned();
                        if line_tx.send(line).is_err() {
                            break;
                        }
                    }
                }
            }
        });

        let mut err = child.stderr.take().unwrap();
        let (err_tx, stderr) = channel();
        thread::spawn(move || {
            let mut text = String::new();
            let _ = err.read_to_string(&mut text);
            let _ = err_tx.send(text);
        });

        Fake {
            child,
            stdin,
            lines,
            stderr,
        }
    }

    fn send(&mut self, command: Value) {
        self.send_raw(&command.to_string());
    }

    fn send_raw(&mut self, line: &str) {
        let stdin = self.stdin.as_mut().expect("stdin is open");
        stdin.write_all(line.as_bytes()).unwrap();
        stdin.write_all(b"\n").unwrap();
        stdin.flush().unwrap();
    }

    fn line(&self) -> String {
        self.lines
            .recv_timeout(WAIT)
            .expect("a record from fake-pi")
    }

    fn record(&self) -> Value {
        let line = self.line();
        parse(&line).unwrap_or_else(|| panic!("fake-pi wrote a line that is not JSON: {line}"))
    }

    fn records_until(&self, stop: impl Fn(&Value) -> bool) -> Vec<Value> {
        let mut out = Vec::new();
        loop {
            let record = self.record();
            let done = stop(&record);
            out.push(record);
            if done {
                return out;
            }
        }
    }

    fn close_stdin(&mut self) {
        self.stdin = None;
    }

    fn exit_code(&mut self) -> Option<i32> {
        let deadline = Instant::now() + WAIT;
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status.code();
            }
            assert!(Instant::now() < deadline, "fake-pi did not exit");
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn still_running_after(&mut self, wait: Duration) -> bool {
        thread::sleep(wait);
        self.child.try_wait().unwrap().is_none()
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn parse(line: &str) -> Option<Value> {
    serde_json::from_str(line.trim_end_matches('\r')).ok()
}

fn has_standalone_pi(text: &str) -> bool {
    text.split(|character: char| !character.is_alphanumeric())
        .any(|word| word.eq_ignore_ascii_case("pi"))
}

fn assert_neutral_engine_text(text: &str) {
    assert!(text.to_ascii_lowercase().contains("engine"), "{text:?}");
    assert!(!has_standalone_pi(text), "{text:?}");
}

fn kind(record: &Value) -> &str {
    record["type"].as_str().unwrap_or("")
}

fn update_kind(record: &Value) -> &str {
    record["assistantMessageEvent"]["type"]
        .as_str()
        .unwrap_or("")
}

fn is_settled(record: &Value) -> bool {
    kind(record) == "agent_settled"
}

fn prompt(id: &str) -> Value {
    json!({"id": id, "type": "prompt", "message": "Hi"})
}

/// Starts a scenario, sends one prompt and returns every record up to `agent_settled`,
/// leaving out the prompt's own response.
fn play(scenario: &str) -> (Fake, Vec<Value>) {
    let mut fake = Fake::start(scenario);
    fake.send(prompt("p"));
    let mut records = fake.records_until(is_settled);
    records.retain(|r| kind(r) != "response");
    (fake, records)
}

fn in_order(have: &[&str], want: &[&str]) -> bool {
    let mut rest = have.iter();
    want.iter().all(|w| rest.any(|h| h == w))
}

#[test]
fn basic_answers_the_prompt_then_plays_the_documented_sequence() {
    let mut fake = Fake::start("basic");
    fake.send(prompt("c1"));

    let response = fake.record();
    assert_eq!(kind(&response), "response");
    assert_eq!(response["id"], "c1");
    assert_eq!(response["command"], "prompt");
    assert_eq!(response["success"], true);
    assert_eq!(response["data"]["disposition"], "started");

    let events = fake.records_until(is_settled);
    let types: Vec<&str> = events.iter().map(kind).collect();
    assert_eq!(types, BASIC_TYPES);

    assert_eq!(events[2]["message"]["role"], "user");
    assert_eq!(events[2]["message"]["content"], "Hi");

    let text: String = events
        .iter()
        .filter(|e| update_kind(e) == "text_delta")
        .map(|e| e["assistantMessageEvent"]["delta"].as_str().unwrap())
        .collect();
    assert_eq!(text, "Hello from fake engine");

    assert_eq!(events.last().unwrap()["aborted"], false);
    assert!(events.iter().all(|e| e.get("id").is_none()));
}

#[test]
fn scenario_defaults_to_basic() {
    let mut fake = Fake::start_with(None, &["--mode", "rpc"]);
    fake.send(prompt("p"));
    let records = fake.records_until(is_settled);
    let types: Vec<&str> = records
        .iter()
        .map(kind)
        .filter(|t| *t != "response")
        .collect();
    assert_eq!(types, BASIC_TYPES);
}

#[test]
fn tool_scenario_runs_a_tool_between_two_turns() {
    let (_fake, events) = play("tool");
    let types: Vec<&str> = events.iter().map(kind).collect();
    let pos = |wanted: &str| {
        types
            .iter()
            .position(|t| *t == wanted)
            .unwrap_or_else(|| panic!("no {wanted} event"))
    };

    assert!(pos("tool_execution_start") < pos("tool_execution_update"));
    assert!(pos("tool_execution_update") < pos("tool_execution_end"));
    for wanted in [
        "tool_execution_start",
        "tool_execution_update",
        "tool_execution_end",
    ] {
        assert_eq!(events[pos(wanted)]["toolCallId"], "call_1");
        assert_eq!(events[pos(wanted)]["toolName"], "bash");
    }
    assert_eq!(events[pos("tool_execution_end")]["isError"], false);

    let updates: Vec<&str> = events
        .iter()
        .filter(|e| kind(e) == "message_update")
        .map(update_kind)
        .collect();
    assert!(in_order(
        &updates,
        &[
            "toolcall_start",
            "toolcall_delta",
            "toolcall_end",
            "text_delta"
        ]
    ));

    assert_eq!(types.iter().filter(|t| **t == "turn_start").count(), 2);
    assert_eq!(types.last(), Some(&"agent_settled"));
}

#[test]
fn state_and_model_commands_are_answered() {
    let mut fake = Fake::start("basic");

    fake.send(json!({"id": "s1", "type": "get_state"}));
    let state = fake.record();
    assert_eq!(state["id"], "s1");
    assert_eq!(state["command"], "get_state");
    assert_eq!(state["success"], true);
    assert_eq!(state["data"]["isStreaming"], false);
    assert!(state["data"]["sessionId"].is_string());

    fake.send(json!({"id": "m1", "type": "get_available_models"}));
    let models = fake.record();
    assert_eq!(models["id"], "m1");
    assert_eq!(
        models["data"]["models"].as_array().map(|m| m.len()),
        Some(2)
    );

    fake.send(
        json!({"id": "m2", "type": "set_model", "provider": "fake", "modelId": "fake-large"}),
    );
    let set = fake.record();
    assert_eq!(set["id"], "m2");
    assert_eq!(set["success"], true);

    fake.send(json!({"id": "m3", "type": "set_model", "provider": "fake", "modelId": "nope"}));
    let refused = fake.record();
    assert_eq!(refused["id"], "m3");
    assert_eq!(refused["success"], false);
    assert!(refused["error"].is_string());
}

#[test]
fn thinking_levels_are_set_and_unknown_ones_are_refused() {
    let mut fake = Fake::start("basic");

    for (index, level) in [
        "off", "minimal", "low", "medium", "high", "xhigh", "max",
    ]
    .iter()
    .enumerate()
    {
        let id = format!("t{index}");
        fake.send(json!({"id": &id, "type": "set_thinking_level", "level": level}));
        let response = fake.record();
        assert_eq!(response["id"].as_str(), Some(id.as_str()));
        assert_eq!(response["command"], "set_thinking_level");
        assert_eq!(response["success"], true, "{level} should be accepted");
    }

    fake.send(json!({"id": "bad", "type": "set_thinking_level", "level": "extreme"}));
    let refused = fake.record();
    assert_eq!(refused["id"], "bad");
    assert_eq!(refused["command"], "set_thinking_level");
    assert_eq!(refused["success"], false);
    assert!(refused["error"].is_string());
}

#[test]
fn bad_input_gets_an_error_response_and_reading_continues() {
    let mut fake = Fake::start("basic");

    fake.send_raw("this is not json");
    let parse_error = fake.record();
    assert_eq!(kind(&parse_error), "response");
    assert_eq!(parse_error["command"], "parse");
    assert_eq!(parse_error["success"], false);
    assert!(parse_error["error"].is_string());
    assert!(parse_error.get("id").is_none());

    fake.send(json!({"id": "u1", "type": "no_such_command"}));
    let unknown = fake.record();
    assert_eq!(unknown["id"], "u1");
    assert_eq!(unknown["success"], false);
    assert!(unknown["error"].is_string());

    fake.send(json!({"id": "s1", "type": "get_state"}));
    assert_eq!(fake.record()["success"], true);
}

#[test]
fn a_second_prompt_during_a_run_is_refused() {
    let mut fake = Fake::start("slow");
    fake.send(prompt("p1"));
    fake.records_until(|r| kind(r) == "message_update");

    fake.send(prompt("p2"));
    let seen = fake.records_until(|r| r["id"] == "p2");
    let refused = seen.last().unwrap();
    assert_eq!(refused["success"], false);
    assert!(refused["error"].is_string());
}

#[test]
fn abort_ends_a_slow_run() {
    let mut fake = Fake::start("slow");
    fake.send(prompt("p1"));
    fake.records_until(|r| kind(r) == "message_update");

    fake.send(json!({"id": "a1", "type": "abort"}));
    let rest = fake.records_until(|r| r["id"] == "a1");

    let settled = rest
        .iter()
        .position(is_settled)
        .expect("agent_settled before the abort response");
    assert_eq!(rest[settled]["aborted"], true);
    assert!(rest[..settled].iter().any(|r| kind(r) == "agent_end"));
    assert_eq!(rest.last().unwrap()["success"], true);

    let deltas = rest
        .iter()
        .filter(|r| update_kind(r) == "text_delta")
        .count();
    assert!(deltas < 50, "the run should have stopped part-way");

    fake.send(json!({"id": "s1", "type": "get_state"}));
    assert_eq!(fake.record()["data"]["isStreaming"], false);
}

#[test]
fn abort_while_idle_succeeds() {
    let mut fake = Fake::start("basic");
    fake.send(json!({"id": "a1", "type": "abort"}));
    let response = fake.record();
    assert_eq!(response["id"], "a1");
    assert_eq!(response["success"], true);
}

#[test]
fn garbage_mixes_three_odd_lines_into_the_basic_run() {
    let mut fake = Fake::start("garbage");
    fake.send(prompt("p"));

    let mut lines = Vec::new();
    loop {
        let line = fake.line();
        let done = line.contains("agent_settled");
        lines.push(line);
        if done {
            break;
        }
    }

    let bad = lines.iter().filter(|l| parse(l).is_none()).count();
    assert_eq!(bad, 1, "exactly one line that is not JSON");
    assert!(
        lines
            .iter()
            .any(|l| l.ends_with('\r') && parse(l).is_some()),
        "one valid record ending in CR LF"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.contains('\u{2028}') && parse(l).is_some()),
        "one valid record with a raw U+2028 inside a string"
    );

    let good: Vec<Value> = lines.iter().filter_map(|l| parse(l)).collect();
    let types: Vec<&str> = good.iter().map(kind).collect();
    assert!(in_order(&types, &BASIC_TYPES));
}

#[test]
fn big_sends_one_very_long_delta() {
    let (_fake, events) = play("big");
    let long = events.iter().any(|e| {
        update_kind(e) == "text_delta"
            && e["assistantMessageEvent"]["delta"]
                .as_str()
                .map(|d| d.chars().count())
                == Some(200_000)
    });
    assert!(long, "a text delta of 200,000 characters");
    assert!(is_settled(events.last().unwrap()));
}

#[test]
fn crash_exits_with_three_part_way_through() {
    let mut fake = Fake::start("crash");
    fake.send(prompt("p1"));

    let mut seen = Vec::new();
    while let Ok(line) = fake.lines.recv_timeout(WAIT) {
        seen.push(line);
    }

    assert_eq!(fake.exit_code(), Some(3));
    assert!(seen.iter().any(|l| l.contains("text_delta")));
    assert!(!seen.iter().any(|l| l.contains("agent_settled")));

    let stderr = fake.stderr.recv_timeout(WAIT).expect("stderr text");
    assert!(stderr.contains("simulated crash"));
    assert_neutral_engine_text(&stderr);
}

#[test]
fn closing_stdin_exits_with_zero() {
    let mut fake = Fake::start("basic");
    fake.close_stdin();
    assert_eq!(fake.exit_code(), Some(0));
}

#[test]
fn unknown_scenario_exits_with_two() {
    let mut fake = Fake::start("no-such-scenario");
    assert_eq!(fake.exit_code(), Some(2));
    let stderr = fake.stderr.recv_timeout(WAIT).expect("stderr text");
    assert!(!stderr.trim().is_empty());
}

#[test]
fn missing_or_wrong_mode_exits_with_two() {
    let mut no_mode = Fake::start_with(Some("basic"), &[]);
    assert_eq!(no_mode.exit_code(), Some(2));

    let mut json_mode = Fake::start_with(Some("basic"), &["--mode", "json"]);
    assert_eq!(json_mode.exit_code(), Some(2));
}

#[test]
fn accepts_the_flags_real_pi_takes() {
    let mut fake = Fake::start_with(
        Some("basic"),
        &[
            "--mode",
            "rpc",
            "--session-id",
            "t1",
            "--session-dir",
            "chats",
            "--model",
            "fake/fake-small",
            "--tools",
            "read,bash",
            "--thinking",
            "high",
            "--append-system-prompt",
            "prompt.md",
            "--skill",
            "scripts",
        ],
    );
    fake.send(json!({"id": "s1", "type": "get_state"}));
    assert_eq!(fake.record()["success"], true);
}

#[test]
fn silent_answers_nothing_and_outlives_its_stdin() {
    let mut fake = Fake::start("silent");
    fake.send(json!({"id": "s1", "type": "get_state"}));
    assert!(fake.lines.recv_timeout(Duration::from_millis(700)).is_err());

    fake.close_stdin();
    assert!(fake.still_running_after(Duration::from_millis(700)));
}

fn deltas(records: &[Value]) -> Vec<String> {
    records
        .iter()
        .filter(|e| update_kind(e) == "text_delta")
        .map(|e| e["assistantMessageEvent"]["delta"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn echo_replies_with_the_prompt_text() {
    let mut fake = Fake::start("echo");
    fake.send(json!({"id": "p", "type": "prompt", "message": "line one\nline two",
                     "streamingBehavior": "followUp"}));
    let records = fake.records_until(is_settled);

    let response = records.iter().find(|r| r["id"] == "p").expect("response");
    assert_eq!(response["data"]["disposition"], "started");
    assert_eq!(deltas(&records).concat(), "line one\nline two");

    let end = records
        .iter()
        .rev()
        .find(|e| kind(e) == "message_end")
        .unwrap();
    assert_eq!(end["message"]["role"], "assistant");
    assert_eq!(end["message"]["content"][0]["text"], "line one\nline two");
}

#[test]
fn scenario_can_come_from_the_model_flag_and_the_variable_wins() {
    let args = ["--mode", "rpc", "--model", "scenario:echo"];

    let mut by_model = Fake::start_with(None, &args);
    by_model.send(json!({"id": "p", "type": "prompt", "message": "abc"}));
    assert_eq!(deltas(&by_model.records_until(is_settled)).concat(), "abc");

    let mut by_variable = Fake::start_with(Some("basic"), &args);
    by_variable.send(prompt("p"));
    assert_eq!(
        deltas(&by_variable.records_until(is_settled)).concat(),
        "Hello from fake engine"
    );

    let mut unknown = Fake::start_with(None, &["--mode", "rpc", "--model", "scenario:nope"]);
    assert_eq!(unknown.exit_code(), Some(2));

    let mut ordinary = Fake::start_with(None, &["--mode", "rpc", "--model", "fake/fake-small"]);
    ordinary.send(prompt("p"));
    assert_eq!(
        deltas(&ordinary.records_until(is_settled)).concat(),
        "Hello from fake engine"
    );
}

#[test]
fn a_prompt_queued_during_a_run_plays_after_it_and_settles_once() {
    let mut fake = Fake::start("echo");
    fake.send(json!({"id": "p1", "type": "prompt", "message": "one"}));
    fake.send(json!({"id": "p2", "type": "prompt", "message": "two",
                     "streamingBehavior": "followUp"}));
    let records = fake.records_until(is_settled);

    let queued = records.iter().find(|r| r["id"] == "p2").expect("response to p2");
    assert_eq!(queued["success"], true);
    assert_eq!(queued["data"]["disposition"], "queued");

    assert_eq!(deltas(&records), ["one", "two"]);
    let count = |wanted: &str| records.iter().filter(|r| kind(r) == wanted).count();
    assert_eq!(count("agent_start"), 2);
    assert_eq!(count("agent_end"), 2);
    assert_eq!(count("agent_settled"), 1);
}

#[test]
fn abort_drops_queued_prompts() {
    let mut fake = Fake::start("slow");
    fake.send(prompt("p1"));
    fake.records_until(|r| kind(r) == "message_update");
    fake.send(json!({"id": "p2", "type": "prompt", "message": "later",
                     "streamingBehavior": "followUp"}));
    fake.send(json!({"id": "a1", "type": "abort"}));
    let rest = fake.records_until(|r| r["id"] == "a1");
    assert_eq!(rest.iter().filter(|r| kind(r) == "agent_start").count(), 0);

    fake.send(json!({"id": "s1", "type": "get_state"}));
    assert_eq!(fake.record()["data"]["isStreaming"], false);
}

#[test]
fn clear_queue_removes_queued_prompts_and_returns_them() {
    let mut fake = Fake::start("slow");
    fake.send(prompt("p1"));
    fake.records_until(|r| kind(r) == "message_update");
    fake.send(json!({"id": "p2", "type": "prompt", "message": "later",
                     "streamingBehavior": "followUp"}));
    let queued_records = fake.records_until(|r| r["id"] == "p2");
    let queued = queued_records.last().unwrap();
    assert_eq!(queued["id"], "p2");
    assert_eq!(queued["data"]["disposition"], "queued");

    fake.send(json!({"id": "c1", "type": "clear_queue"}));
    let cleared_records = fake.records_until(|r| r["id"] == "c1");
    let cleared = cleared_records.last().unwrap();
    assert_eq!(cleared["id"], "c1");
    assert_eq!(cleared["command"], "clear_queue");
    assert_eq!(cleared["success"], true);
    assert_eq!(cleared["data"]["followUp"], json!(["later"]));

    fake.send(json!({"id": "c2", "type": "clear_queue"}));
    let emptied_records = fake.records_until(|r| r["id"] == "c2");
    let emptied = emptied_records.last().unwrap();
    assert_eq!(emptied["success"], true);
    assert_eq!(emptied["data"]["followUp"], json!([]));

    fake.send(json!({"id": "a1", "type": "abort"}));
    let rest = fake.records_until(|r| r["id"] == "a1");
    assert_eq!(rest.last().unwrap()["success"], true);
}

#[test]
fn version_is_printed_without_starting_a_session() {
    let out = Command::new(env!("CARGO_BIN_EXE_fake-pi")).arg("--version").output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(text.lines().count(), 1);
    assert_neutral_engine_text(&text);
}

#[test]
fn error_fails_the_model_call_and_stays_up() {
    let (mut fake, records) = play("error");
    let kinds: Vec<&str> = records.iter().map(kind).collect();
    assert!(in_order(&kinds, &["agent_start", "message_end", "message_end", "agent_end", "agent_settled"]), "got {kinds:?}");
    assert!(!kinds.contains(&"message_update"), "nothing is streamed: {kinds:?}");

    let failed = records
        .iter()
        .find(|r| kind(r) == "message_end" && r["message"]["role"] == "assistant")
        .expect("an assistant message_end");
    assert_eq!(failed["message"]["stopReason"], "error");
    assert!(failed["message"]["errorMessage"].as_str().unwrap().starts_with("404"));
    assert_eq!(failed["message"]["content"], json!([]));
    assert_eq!(records.last().unwrap()["aborted"], false);

    fake.send(json!({"id": "s", "type": "get_state"}));
    let state = fake.records_until(|r| kind(r) == "response");
    assert_eq!(state.last().unwrap()["success"], true, "the process is still answering");
    fake.send(prompt("again"));
    let second = fake.records_until(is_settled);
    assert!(second.iter().any(|r| r["message"]["stopReason"] == "error"), "every prompt fails the same way");
}

#[test]
fn retry_waits_then_recovers() {
    let started = Instant::now();
    let (_fake, records) = play("retry");
    assert!(started.elapsed() >= Duration::from_millis(900), "it really waits before the reply");
    let kinds: Vec<&str> = records.iter().map(kind).collect();
    assert!(in_order(&kinds, &["agent_start", "auto_retry_start", "auto_retry_end", "message_update", "agent_settled"]), "got {kinds:?}");

    let start = records.iter().find(|r| kind(r) == "auto_retry_start").unwrap();
    assert_eq!((&start["attempt"], &start["maxAttempts"], &start["delayMs"]), (&json!(1), &json!(3), &json!(1000)));
    assert!(start["errorMessage"].as_str().unwrap().starts_with("429"));
    let end = records.iter().find(|r| kind(r) == "auto_retry_end").unwrap();
    assert_eq!((&end["success"], &end["attempt"]), (&json!(true), &json!(1)));

    let reply = records
        .iter()
        .filter(|r| kind(r) == "message_end" && r["message"]["role"] == "assistant")
        .last()
        .unwrap();
    assert!(reply["message"].to_string().contains("Recovered after a retry."));
}

#[test]
fn wait_says_nothing_at_first_and_can_be_aborted() {
    let mut fake = Fake::start("wait");
    fake.send(prompt("p"));
    let quiet_until = Instant::now() + Duration::from_millis(1500);
    let mut early = Vec::new();
    while let Some(left) = quiet_until.checked_duration_since(Instant::now()) {
        match fake.lines.recv_timeout(left) {
            Ok(line) => early.push(parse(&line).expect("JSON")),
            Err(_) => break,
        }
    }
    let kinds: Vec<&str> = early.iter().map(kind).collect();
    assert!(kinds.contains(&"agent_start"), "the run has started: {kinds:?}");
    assert!(!kinds.contains(&"message_update") && !kinds.contains(&"agent_settled"), "but the model is silent: {kinds:?}");

    let asked = Instant::now();
    fake.send(json!({"id": "a", "type": "abort"}));
    let rest = fake.records_until(is_settled);
    assert_eq!(rest.last().unwrap()["aborted"], true);
    assert!(asked.elapsed() < Duration::from_secs(3), "an abort does not wait for the silence to end");
}
