use std::collections::HashSet;
use std::path::{Path, PathBuf};

use aic_debug::{utc_text, DebugLog, Direction, Entry, Level};
use serde_json::{json, Value};
use tempfile::TempDir;

fn lines(path: &Path) -> Vec<Value> {
    std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .lines()
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("not JSON ({e}): {l}")))
        .collect()
}

fn started() -> (TempDir, DebugLog, PathBuf) {
    let dir = TempDir::new().unwrap();
    let log = DebugLog::start(dir.path(), false).unwrap();
    let run = log.run_dir().unwrap();
    (dir, log, run)
}

fn is_time(text: &str) -> bool {
    let b = text.as_bytes();
    b.len() == 24
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            10 => *c == b'T',
            13 | 16 => *c == b':',
            19 => *c == b'.',
            23 => *c == b'Z',
            _ => c.is_ascii_digit(),
        })
}

#[test]
fn a_log_that_is_off_does_nothing() {
    for log in [DebugLog::off(), DebugLog::default()] {
        assert!(!log.enabled());
        assert_eq!(log.run_dir(), None);
        log.hide("x");
        log.log(Entry::new(Level::Error, "card.start", "ignored"));
        log.engine("p", "c", Direction::ToEngine, "{}");
    }
}

#[test]
fn a_run_has_its_own_folder_and_says_how_to_read_it() {
    let (dir, log, run) = started();
    assert!(log.enabled());
    assert_eq!(run.parent(), Some(dir.path()));

    let name = run.file_name().unwrap().to_string_lossy().to_string();
    assert!(name.starts_with("run-20") && name.len() == "run-20261219-091403".len(), "got {name}");
    assert_eq!(std::fs::read_to_string(dir.path().join("latest.txt")).unwrap().trim(), name);

    let readme = std::fs::read_to_string(run.join("README.md")).unwrap();
    for needle in ["errors.jsonl", "all.jsonl", "engine/", "\"card\":\"<id>\"", "engine.exit", "handoff.rejected", "http.request"] {
        assert!(readme.contains(needle), "README should mention {needle}");
    }
    assert_eq!(std::fs::read_to_string(run.join("all.jsonl")).unwrap(), "");
    assert_eq!(std::fs::read_to_string(run.join("errors.jsonl")).unwrap(), "");
    assert!(log.clone().run_dir() == Some(run), "a copy writes to the same run");
}

#[test]
fn an_entry_is_one_line_with_fixed_keys_in_a_fixed_order() {
    let (_dir, log, run) = started();
    log.log(Entry::new(Level::Info, "card.start", "Starting the agent").card("demo", "main").data(json!({"device": "local"})));
    log.log(Entry::new(Level::Debug, "server.start", "Listening"));
    log.log(Entry::new(Level::Info, "git.action", "Committed").project("demo").data(json!("not an object")));

    let text = std::fs::read_to_string(run.join("all.jsonl")).unwrap();
    assert_eq!(text.lines().count(), 3);
    assert!(text.ends_with('\n'));
    let first = text.lines().next().unwrap();
    let keys = ["\"seq\":", "\"ts\":", "\"level\":", "\"area\":", "\"event\":", "\"project\":", "\"card\":", "\"msg\":", "\"data\":"];
    let places: Vec<usize> = keys.iter().map(|k| first.find(k).unwrap_or_else(|| panic!("{k} missing in {first}"))).collect();
    assert!(places.windows(2).all(|w| w[0] < w[1]), "keys out of order: {first}");
    assert!(first.starts_with("{\"seq\":1,"), "no spaces, seq first: {first}");
    assert!(first.contains("\"card\":\"main\"") && first.contains("\"event\":\"card.start\""), "searchable as written: {first}");

    let all = lines(&run.join("all.jsonl"));
    assert_eq!(
        all[0],
        json!({"seq": 1, "ts": all[0]["ts"], "level": "info", "area": "card", "event": "card.start",
               "project": "demo", "card": "main", "msg": "Starting the agent", "data": {"device": "local"}})
    );
    assert!(is_time(all[0]["ts"].as_str().unwrap()), "got {}", all[0]["ts"]);
    assert_eq!((&all[1]["seq"], &all[1]["level"], &all[1]["area"]), (&json!(2), &json!("debug"), &json!("server")));
    assert_eq!((&all[1]["project"], &all[1]["card"], &all[1]["data"]), (&Value::Null, &Value::Null, &json!({})));
    assert_eq!((&all[2]["project"], &all[2]["card"], &all[2]["data"]), (&json!("demo"), &Value::Null, &json!({})));
}

#[test]
fn warnings_and_errors_are_also_in_a_file_of_their_own() {
    let (_dir, log, run) = started();
    log.log(Entry::new(Level::Debug, "http.request", "a"));
    log.log(Entry::new(Level::Warn, "handoff.rejected", "b").card("demo", "main"));
    log.log(Entry::new(Level::Info, "card.state", "c"));
    log.log(Entry::new(Level::Error, "engine.exit", "d").card("demo", "main").data(json!({"code": 1})));

    let all = std::fs::read_to_string(run.join("all.jsonl")).unwrap();
    let errors = std::fs::read_to_string(run.join("errors.jsonl")).unwrap();
    let all_lines: Vec<&str> = all.lines().collect();
    assert_eq!(all_lines.len(), 4);
    assert_eq!(errors.lines().collect::<Vec<_>>(), [all_lines[1], all_lines[3]], "the very same lines");
}

#[test]
fn engine_traffic_goes_to_the_cards_own_file() {
    let (_dir, log, run) = started();
    log.log(Entry::new(Level::Info, "card.start", "x").card("demo", "main"));
    log.engine("demo", "main", Direction::Launch, r#"{"program":"pi","args":["--mode","rpc"]}"#);
    log.engine("demo", "main", Direction::ToEngine, r#"{"type":"prompt","message":"hi"}"#);
    log.engine("demo", "main", Direction::FromEngine, "this is not JSON");
    log.engine("demo", "main", Direction::Exit, r#"{"code":0,"stderr":""}"#);
    log.engine("demo", "worker-a", Direction::ToEngine, "{}");
    log.engine("a/b", "c d\\e", Direction::ToEngine, "{}");

    let main = lines(&run.join("engine").join("demo.main.jsonl"));
    assert_eq!(main.iter().map(|l| l["dir"].as_str().unwrap()).collect::<Vec<_>>(), ["launch", "to", "from", "exit"]);
    assert_eq!(main.iter().map(|l| l["seq"].as_u64().unwrap()).collect::<Vec<_>>(), [2, 3, 4, 5], "one count for the whole run");
    assert_eq!(main[1]["record"], json!({"type": "prompt", "message": "hi"}), "a JSON record is kept as JSON");
    assert_eq!(main[2]["record"], json!("this is not JSON"));
    assert!(main.iter().all(|l| is_time(l["ts"].as_str().unwrap()) && l.as_object().unwrap().len() == 4));
    let raw = std::fs::read_to_string(run.join("engine").join("demo.main.jsonl")).unwrap();
    assert!(raw.lines().next().unwrap().starts_with("{\"seq\":2,\"ts\":"));

    assert_eq!(lines(&run.join("engine").join("demo.worker-a.jsonl")).len(), 1);
    assert_eq!(lines(&run.join("engine").join("a_b.c_d_e.jsonl")).len(), 1, "odd characters cannot leave the folder");
    assert_eq!(lines(&run.join("all.jsonl")).len(), 1, "engine traffic stays out of the main file");
    assert_eq!(std::fs::read_to_string(run.join("errors.jsonl")).unwrap(), "");
}

#[test]
fn a_hidden_secret_is_written_nowhere() {
    let (dir, log, run) = started();
    log.hide("");
    log.log(Entry::new(Level::Warn, "http.request", "before hiding: tok-12345"));
    log.hide("tok-12345");
    let copy = log.clone();
    copy.log(Entry::new(Level::Error, "http.request", "the token is tok-12345").data(json!({"path": "/x?token=tok-12345"})));
    copy.engine("demo", "main", Direction::FromEngine, r#"{"text":"cat server.json -> tok-12345"}"#);
    copy.engine("demo", "main", Direction::FromEngine, "raw tok-12345 line");

    let all = lines(&run.join("all.jsonl"));
    assert_eq!(all[0]["msg"], "before hiding: tok-12345", "only what is written after hide() is changed");
    assert_eq!(all[1]["msg"], "the token is <hidden>");
    assert_eq!(all[1]["data"]["path"], "/x?token=<hidden>");
    let engine = lines(&run.join("engine").join("demo.main.jsonl"));
    assert_eq!(engine[0]["record"]["text"], "cat server.json -> <hidden>");
    assert_eq!(engine[1]["record"], "raw <hidden> line");

    let mut found = 0;
    for file in [run.join("all.jsonl"), run.join("errors.jsonl"), run.join("engine").join("demo.main.jsonl"), dir.path().join("latest.txt")] {
        found += std::fs::read_to_string(file).unwrap().matches("tok-12345").count();
    }
    assert_eq!(found, 2, "only the line written before hide(), in all.jsonl and errors.jsonl");
}

#[test]
fn two_runs_started_together_do_not_share_a_folder() {
    let dir = TempDir::new().unwrap();
    let runs: Vec<PathBuf> = (0..3).map(|_| DebugLog::start(dir.path(), false).unwrap().run_dir().unwrap()).collect();
    let distinct: HashSet<&PathBuf> = runs.iter().collect();
    assert_eq!(distinct.len(), 3, "{runs:?}");
    assert!(runs.iter().all(|r| r.join("README.md").is_file()));
    let latest = std::fs::read_to_string(dir.path().join("latest.txt")).unwrap();
    assert_eq!(latest.trim(), runs[2].file_name().unwrap().to_string_lossy());

    let nested = dir.path().join("not").join("there").join("yet");
    assert!(DebugLog::start(&nested, false).unwrap().run_dir().unwrap().starts_with(&nested), "the folder is made when missing");
}

#[test]
fn many_threads_write_whole_lines_with_their_own_numbers() {
    let (_dir, log, run) = started();
    let threads: Vec<_> = (0..8)
        .map(|t| {
            let log = log.clone();
            std::thread::spawn(move || {
                for i in 0..200 {
                    let level = if i % 10 == 0 { Level::Warn } else { Level::Info };
                    log.log(Entry::new(level, "card.state", "x".repeat(300)).card("p", &format!("c{t}")).data(json!({"i": i})));
                    log.engine("p", &format!("c{t}"), Direction::FromEngine, &format!("{{\"i\":{i}}}"));
                }
            })
        })
        .collect();
    for thread in threads {
        thread.join().unwrap();
    }

    let all = lines(&run.join("all.jsonl"));
    assert_eq!(all.len(), 1600);
    assert_eq!(lines(&run.join("errors.jsonl")).len(), 160);
    let mut seqs: Vec<u64> = all.iter().map(|l| l["seq"].as_u64().unwrap()).collect();
    assert!(seqs.windows(2).all(|w| w[0] < w[1]), "the main file is in order");
    for t in 0..8 {
        let engine = lines(&run.join("engine").join(format!("p.c{t}.jsonl")));
        assert_eq!(engine.iter().map(|l| l["record"]["i"].as_u64().unwrap()).collect::<Vec<_>>(), (0..200).collect::<Vec<_>>());
        seqs.extend(engine.iter().map(|l| l["seq"].as_u64().unwrap()));
    }
    seqs.sort_unstable();
    assert_eq!(seqs, (1..=3200).collect::<Vec<u64>>(), "every line of the run has its own number");
}

#[test]
fn time_is_written_as_utc_text() {
    assert_eq!(utc_text(0), "1970-01-01T00:00:00.000Z");
    assert_eq!(utc_text(1_709_210_096_789), "2024-02-29T12:34:56.789Z");
    assert_eq!(utc_text(1_709_251_199_999), "2024-02-29T23:59:59.999Z");
    assert_eq!(utc_text(1_709_251_200_000), "2024-03-01T00:00:00.000Z");
    assert_eq!(utc_text(1_797_638_400_005), "2026-12-19T00:00:00.005Z");
    assert_eq!(utc_text(951_782_400_000), "2000-02-29T00:00:00.000Z");
    assert_eq!(utc_text(4_102_444_799_000), "2099-12-31T23:59:59.000Z");
}