//! The debug log: in debug mode, a searchable record of what the tool did.
//! It knows nothing about cards, engines or HTTP; callers decide what to write.
//! Behaviour is described in `context/flows/debug-log.md`.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Debug,
    Info,
    Warn,
    Error,
}

/// One entry before it is numbered and timed.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub level: Level,
    /// A fixed name with a dot, such as "card.start". The area is the part before the dot.
    pub event: String,
    pub project: Option<String>,
    pub card: Option<String>,
    pub msg: String,
    /// An object with the details. Anything that is not an object is written as `{}`.
    pub data: Value,
}

impl Entry {
    pub fn new(level: Level, event: &str, msg: impl Into<String>) -> Entry {
        Entry {
            level,
            event: event.to_string(),
            project: None,
            card: None,
            msg: msg.into(),
            data: Value::Object(Default::default()),
        }
    }

    pub fn project(mut self, project: &str) -> Entry {
        self.project = Some(project.to_string());
        self
    }

    pub fn card(mut self, project: &str, card: &str) -> Entry {
        self.project = Some(project.to_string());
        self.card = Some(card.to_string());
        self
    }

    pub fn data(mut self, data: Value) -> Entry {
        self.data = data;
        self
    }
}

/// Which way a line of engine traffic went. Written as "launch", "to", "from" and "exit".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Launch,
    ToEngine,
    FromEngine,
    Exit,
}

/// A handle on one run's log, or on nothing when debug mode is off. Copies write to the same run.
#[derive(Clone, Default)]
pub struct DebugLog {
    inner: Option<Arc<Inner>>,
}

struct Inner {
    run_dir: PathBuf,
    echo: bool,
    state: Mutex<InnerState>,
}

struct InnerState {
    seq: u64,
    secrets: Vec<String>,
    all: File,
    errors: File,
}

#[derive(Serialize)]
struct EntryLine<'a> {
    seq: u64,
    ts: String,
    level: Level,
    area: String,
    event: &'a str,
    project: Option<&'a str>,
    card: Option<&'a str>,
    msg: &'a str,
    data: &'a Value,
}

#[derive(Serialize)]
struct EngineLine<'a> {
    seq: u64,
    ts: String,
    dir: &'a str,
    record: Value,
}

impl DebugLog {
    /// A log that writes nothing.
    pub fn off() -> DebugLog {
        DebugLog { inner: None }
    }

    /// Starts a run under `dir`. With `echo`, entries of level info and above also go to stderr.
    pub fn start(dir: &Path, echo: bool) -> std::io::Result<DebugLog> {
        std::fs::create_dir_all(dir)?;

        let ms = now_ms();
        let text = utc_text(ms);
        let date = text[0..4].to_string() + &text[5..7] + &text[8..10];
        let time = text[11..13].to_string() + &text[14..16] + &text[17..19];
        let base_name = format!("run-{date}-{time}");

        let mut suffix = 1u32;
        let run_dir = loop {
            let name = if suffix == 1 {
                base_name.clone()
            } else {
                format!("{base_name}-{suffix}")
            };
            let candidate = dir.join(name);
            match std::fs::create_dir(&candidate) {
                Ok(_) => break candidate,
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    suffix = suffix.saturating_add(1);
                }
                Err(error) => return Err(error),
            }
        };

        std::fs::write(run_dir.join("README.md"), include_str!("how-to-read.md"))?;

        OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(run_dir.join("all.jsonl"))?;
        OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(run_dir.join("errors.jsonl"))?;
        std::fs::create_dir(run_dir.join("engine"))?;

        let name = run_dir
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| base_name.clone());
        std::fs::write(dir.join("latest.txt"), &name)?;

        let all = OpenOptions::new()
            .append(true)
            .create(true)
            .open(run_dir.join("all.jsonl"))?;
        let errors = OpenOptions::new()
            .append(true)
            .create(true)
            .open(run_dir.join("errors.jsonl"))?;

        Ok(DebugLog {
            inner: Some(Arc::new(Inner {
                run_dir,
                echo,
                state: Mutex::new(InnerState {
                    seq: 0,
                    secrets: Vec::new(),
                    all,
                    errors,
                }),
            })),
        })
    }

    pub fn enabled(&self) -> bool {
        self.inner.is_some()
    }

    /// The folder of this run, or none when debug mode is off.
    pub fn run_dir(&self) -> Option<PathBuf> {
        self.inner.as_ref().map(|inner| inner.run_dir.clone())
    }

    /// From now on, replaces `secret` with `<hidden>` in every line written.
    pub fn hide(&self, secret: &str) {
        if secret.is_empty() {
            return;
        }
        let Some(inner) = &self.inner else {
            return;
        };
        let mut state = inner
            .state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if !state.secrets.iter().any(|known| known == secret) {
            state.secrets.push(secret.to_string());
        }
    }

    pub fn log(&self, entry: Entry) {
        let Some(inner) = &self.inner else {
            return;
        };
        let ms = now_ms();
        let ts = utc_text(ms);
        let mut state = inner
            .state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        state.seq = state.seq.saturating_add(1);
        let seq = state.seq;

        let mut data = entry.data.clone();
        if !data.is_object() {
            data = Value::Object(Default::default());
        }
        hide_value(&mut data, &state.secrets);

        let mut event = entry.event.clone();
        let mut project = entry.project.clone();
        let mut card = entry.card.clone();
        let mut msg = entry.msg.clone();
        hide_in_place(&mut event, &state.secrets);
        if let Some(project_text) = &mut project {
            hide_in_place(project_text, &state.secrets);
        }
        if let Some(card_text) = &mut card {
            hide_in_place(card_text, &state.secrets);
        }
        hide_in_place(&mut msg, &state.secrets);

        let area = event
            .split_once('.')
            .map(|(area, _)| area)
            .unwrap_or(event.as_str());
        let line = EntryLine {
            seq,
            ts,
            level: entry.level,
            area: area.to_string(),
            event: &event,
            project: project.as_deref(),
            card: card.as_deref(),
            msg: &msg,
            data: &data,
        };
        let Ok(mut text) = serde_json::to_string(&line) else {
            return;
        };
        hide_in_place(&mut text, &state.secrets);
        text.push('\n');

        let bytes = text.as_bytes();
        let _ = state.all.write_all(bytes);
        let _ = state.all.flush();
        if matches!(entry.level, Level::Warn | Level::Error) {
            let _ = state.errors.write_all(bytes);
            let _ = state.errors.flush();
        }

        if inner.echo && matches!(entry.level, Level::Info | Level::Warn | Level::Error) {
            let mut console = format!("{} ", &utc_text(ms)[11..19]);
            console.push_str(level_text(entry.level));
            console.push(' ');
            console.push_str(&event);
            console.push(' ');
            match (&project, &card) {
                (Some(project), Some(card)) => {
                    console.push_str(project);
                    console.push('/');
                    console.push_str(card);
                }
                (Some(project), None) => console.push_str(project),
                (None, _) => {}
            }
            if project.is_some() || card.is_some() {
                console.push(' ');
            }
            console.push_str(&msg);
            hide_in_place(&mut console, &state.secrets);
            eprintln!("{console}");
        }
    }

    /// Appends one record to a card's engine file.
    pub fn engine(&self, project: &str, card: &str, direction: Direction, record: &str) {
        let Some(inner) = &self.inner else {
            return;
        };
        let mut state = inner
            .state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        state.seq = state.seq.saturating_add(1);
        let seq = state.seq;

        let mut record_value = serde_json::from_str::<Value>(record)
            .unwrap_or_else(|_| Value::String(record.to_string()));
        hide_value(&mut record_value, &state.secrets);
        let dir = match direction {
            Direction::Launch => "launch",
            Direction::ToEngine => "to",
            Direction::FromEngine => "from",
            Direction::Exit => "exit",
        };
        let line = EngineLine {
            seq,
            ts: utc_text(now_ms()),
            dir,
            record: record_value,
        };
        let Ok(mut text) = serde_json::to_string(&line) else {
            return;
        };
        hide_in_place(&mut text, &state.secrets);
        text.push('\n');

        let project_name = sanitize_id(project);
        let card_name = sanitize_id(card);
        let path = inner
            .run_dir
            .join("engine")
            .join(format!("{project_name}.{card_name}.jsonl"));
        let Ok(mut file) = OpenOptions::new().append(true).create(true).open(path) else {
            return;
        };
        let _ = file.write_all(text.as_bytes());
        let _ = file.flush();
    }
}

/// Milliseconds since 1970 as `YYYY-MM-DDTHH:MM:SS.mmmZ`.
pub fn utc_text(ms: u64) -> String {
    let seconds = (ms / 1_000) as i128;
    let millis = (ms % 1_000) as i128;
    let days = seconds.div_euclid(86_400);
    let seconds_of_day = seconds.rem_euclid(86_400);
    let hour = seconds_of_day / 3_600;
    let minute = (seconds_of_day % 3_600) / 60;
    let second = seconds_of_day % 60;

    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    if month <= 2 {
        year += 1;
    }

    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
}

fn now_ms() -> u64 {
    u64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis(),
    )
    .unwrap_or(u64::MAX)
}

fn hide_in_place(text: &mut String, secrets: &[String]) {
    for secret in secrets {
        if !secret.is_empty() {
            *text = text.replace(secret, "<hidden>");
        }
    }
}

fn hide_value(value: &mut Value, secrets: &[String]) {
    match value {
        Value::String(text) => hide_in_place(text, secrets),
        Value::Array(items) => {
            for item in items {
                hide_value(item, secrets);
            }
        }
        Value::Object(map) => {
            let pairs: Vec<(String, Value)> = map
                .iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect();
            map.clear();
            for (mut key, mut value) in pairs {
                hide_in_place(&mut key, secrets);
                hide_value(&mut value, secrets);
                map.insert(key, value);
            }
        }
        _ => {}
    }
}

fn sanitize_id(id: &str) -> String {
    id.chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || character == '-' || character == '_' {
                character
            } else {
                '_'
            }
        })
        .collect()
}

fn level_text(level: Level) -> &'static str {
    match level {
        Level::Debug => "debug",
        Level::Info => "info",
        Level::Warn => "warn",
        Level::Error => "error",
    }
}
