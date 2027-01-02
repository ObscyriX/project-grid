use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Once};
use std::time::{Duration, Instant};

use aic_server::{serve, Runtime, RuntimeOptions, ServeOptions, ServerHandle};
use aic_store::{CardFile, NewCard, NewProject, Store};
use serde_json::{json, Value};
use tempfile::TempDir;

fn fake_pi() -> String {
    static BUILD: Once = Once::new();
    BUILD.call_once(|| {
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
        let ok = Command::new(cargo)
            .args(["build", "-p", "aic-pi", "--bin", "fake-pi"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        assert!(ok, "could not build fake-pi");
    });
    let exe = std::env::current_exe().unwrap();
    let file = format!("fake-pi{}", std::env::consts::EXE_SUFFIX);
    exe.parent()
        .unwrap()
        .ancestors()
        .map(|dir| dir.join(&file))
        .find(|path| path.is_file())
        .unwrap_or_else(|| panic!("could not find {file} near {}", exe.display()))
        .to_string_lossy()
        .into_owned()
}

struct Ctx {
    _dir: TempDir,
    home: PathBuf,
    url: String,
    store: Arc<Store>,
    _handle: ServerHandle,
}

struct Out {
    code: i32,
    stdout: String,
    stderr: String,
}

impl Out {
    fn json(&self) -> Value {
        serde_json::from_str(&self.stdout).unwrap_or_else(|_| {
            panic!(
                "stdout is not JSON: {:?} (stderr {:?})",
                self.stdout, self.stderr
            )
        })
    }
}

/// A server with a project "demo": card "main" echoes, card "slow" plays the slow scenario.
async fn ctx() -> Ctx {
    let dir = TempDir::new().unwrap();
    let home = dir.path().join("home");
    let store = Arc::new(Store::new(&home));
    let mut project = store
        .create_project(NewProject {
            name: "Demo".into(),
            group: Some("tests".into()),
            ..NewProject::default()
        })
        .unwrap();
    project.cards[0].model = Some("scenario:echo".into());
    store.save_project(&project).unwrap();
    store
        .add_card(
            "demo",
            NewCard {
                name: "Slow".into(),
                model: Some("scenario:slow".into()),
                created_by: "human".into(),
                ..NewCard::default()
            },
        )
        .unwrap();

    let runtime = Runtime::new(store.clone(), RuntimeOptions::with_pi(vec![fake_pi()]));
    let handle = serve(
        runtime,
        ServeOptions {
            addr: "127.0.0.1:0".parse().unwrap(),
            token: Some("secret".into()),
            ui_dir: None,
            info_dir: Some(home.clone()),
            lan: None,
            lan_addrs: None,
        },
    )
    .await
    .expect("server starts");
    Ctx {
        _dir: dir,
        home,
        url: format!("http://{}", handle.addr),
        store,
        _handle: handle,
    }
}

async fn run(env: Vec<(&'static str, String)>, args: &[&str]) -> Out {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    tokio::task::spawn_blocking(move || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_aic"));
        cmd.args(&args)
            .env_remove("AIC_SERVER")
            .env_remove("AIC_TOKEN")
            .env_remove("AIC_HOME");
        for (key, value) in env {
            cmd.env(key, value);
        }
        let out = cmd.output().expect("aic runs");
        Out {
            code: out.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        }
    })
    .await
    .unwrap()
}

impl Ctx {
    async fn aic(&self, args: &[&str]) -> Out {
        run(
            vec![
                ("AIC_SERVER", self.url.clone()),
                ("AIC_TOKEN", "secret".to_string()),
            ],
            args,
        )
        .await
    }

    async fn until(&self, what: &str, args: &[&str], done: impl Fn(&Value) -> bool) -> Value {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let value = self.aic(args).await.json();
            if done(&value) {
                return value;
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for: {what}; last: {value}"
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn projects_and_cards_are_listed() {
    let c = ctx().await;

    let json = c.aic(&["projects", "--json"]).await;
    assert_eq!(json.code, 0);
    let list = json.json();
    assert_eq!(
        (list[0]["id"].as_str(), list[0]["group"].as_str()),
        (Some("demo"), Some("tests"))
    );
    assert_eq!(list[0]["cards"].as_array().unwrap().len(), 2);

    let text = c.aic(&["projects"]).await;
    assert_eq!(text.code, 0);
    let mut lines = text.stdout.lines();
    let header = lines.next().unwrap();
    assert!(
        header.contains("ID")
            && header.contains("NAME")
            && header.contains("GROUP")
            && header.contains("CARDS")
            && header.contains("RUNNING"),
        "header: {header}"
    );
    let line = lines.next().unwrap();
    assert!(
        line.contains("demo")
            && line.contains("Demo")
            && line.contains("tests")
            && line.contains('2')
            && line.contains("idle"),
        "project line: {line}"
    );

    let cards = c.aic(&["cards", "demo", "--json"]).await.json();
    assert_eq!(
        cards[0],
        json!({"id": "main", "name": cards[0]["name"], "parent": null,
                                 "model": "scenario:echo", "state": "stopped", "action": null})
    );
    let text = c.aic(&["cards", "demo"]).await;
    assert_eq!(text.stdout.lines().count(), 2);
    assert!(
        text.stdout.contains("main")
            && text.stdout.contains("stopped")
            && text.stdout.contains("slow")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn send_and_wait_gives_the_reply() {
    let c = ctx().await;

    let waited = c
        .aic(&[
            "send",
            "demo",
            "main",
            "hello from a script",
            "--wait",
            "--json",
        ])
        .await;
    assert_eq!(waited.code, 0, "stderr: {}", waited.stderr);
    let result = waited.json();
    assert_eq!(
        (result["reply"].as_str(), result["state"].as_str()),
        (Some("hello from a script"), Some("idle"))
    );
    assert!(result["seq"].as_u64().unwrap() > 0);

    let text = c
        .aic(&["send", "demo", "main", "second one", "--wait"])
        .await;
    assert_eq!((text.code, text.stdout.trim()), (0, "second one"));

    let fire = c.aic(&["send", "demo", "main", "third", "--json"]).await;
    assert_eq!((fire.code, fire.json()), (0, json!({"ok": true})));
    c.until(
        "the third reply",
        &["read", "demo", "main", "--json"],
        |v| v["reply"] == "third",
    )
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn status_and_read() {
    let c = ctx().await;
    c.store
        .write_card_file("demo", "main", CardFile::Plan, "- [x] one\n- [ ] two\n")
        .unwrap();
    c.aic(&["send", "demo", "main", "hi", "--wait"]).await;

    let status = c.aic(&["status", "demo", "main", "--json"]).await.json();
    assert_eq!(status["state"], "idle");
    assert_eq!(status["last_reply"], "hi");
    assert_eq!(status["input_tokens"], 100);
    assert_eq!(
        status["plan"],
        json!([{"text": "one", "state": "done"}, {"text": "two", "state": "todo"}])
    );
    let text = c.aic(&["status", "demo", "main"]).await;
    assert!(
        text.stdout.contains("idle") && text.stdout.contains("one") && text.stdout.contains("two")
    );
    assert!(
        text.stdout.contains("running_tools=-"),
        "status text: {}",
        text.stdout
    );

    assert_eq!(
        c.aic(&["read", "demo", "main", "--json"]).await.json(),
        json!({"reply": "hi"})
    );
    assert_eq!(c.aic(&["read", "demo", "main"]).await.stdout.trim(), "hi");
    assert_eq!(
        c.aic(&["read", "demo", "slow"]).await.stdout.trim(),
        "(no reply)"
    );

    let events = c
        .aic(&["read", "demo", "main", "--since", "0", "--json"])
        .await
        .json();
    let events = events.as_array().unwrap();
    assert!(events
        .iter()
        .any(|e| e["event"]["type"] == "assistant_message"));
    assert!(!events.iter().any(|e| matches!(
        e["event"]["type"].as_str(),
        Some("thinking_delta" | "text_delta")
    )));
    let with_deltas = c
        .aic(&[
            "read",
            "demo",
            "main",
            "--since",
            "0",
            "--include-deltas",
            "--json",
        ])
        .await
        .json();
    let with_deltas = with_deltas.as_array().unwrap();
    assert!(with_deltas
        .iter()
        .any(|e| e["event"]["type"] == "text_delta"));
    assert!(with_deltas.len() > events.len());
    let last = events.last().unwrap()["seq"].as_u64().unwrap();
    let none = c
        .aic(&[
            "read",
            "demo",
            "main",
            "--since",
            &last.to_string(),
            "--json",
        ])
        .await
        .json();
    assert_eq!(none, json!([]));
    let lines = c.aic(&["read", "demo", "main", "--since", "0"]).await;
    assert_eq!(lines.stdout.lines().count(), events.len());
    assert!(!lines.stdout.contains("text_delta"));
    assert!(lines.stdout.contains("assistant_message"));
    let lines = c
        .aic(&["read", "demo", "main", "--since", "0", "--include-deltas"])
        .await;
    assert!(lines.stdout.contains("text_delta"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stop_ends_a_run_in_progress() {
    let c = ctx().await;
    assert_eq!(c.aic(&["send", "demo", "slow", "go"]).await.code, 0);
    c.until(
        "the run to start",
        &["status", "demo", "slow", "--json"],
        |v| v["state"] == "running",
    )
    .await;

    let stopped = c.aic(&["stop", "demo", "slow", "--json"]).await;
    assert_eq!(stopped.code, 0);
    assert_eq!(
        stopped.json()["state"],
        "idle",
        "stop waits for the run to settle"
    );
    c.until(
        "the card to be idle",
        &["status", "demo", "slow", "--json"],
        |v| v["state"] == "idle",
    )
    .await;
    let events = c
        .aic(&["read", "demo", "slow", "--since", "0", "--json"])
        .await
        .json();
    assert!(events
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["event"] == json!({"type": "run_settled", "aborted": true})));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_wait_can_run_out_of_time() {
    let c = ctx().await;
    let out = c
        .aic(&[
            "send",
            "demo",
            "slow",
            "go",
            "--wait",
            "--timeout",
            "1",
            "--json",
        ])
        .await;
    assert_eq!(out.code, 4);
    let err: Value = serde_json::from_str(out.stderr.trim())
        .unwrap_or_else(|_| panic!("stderr is JSON: {:?}", out.stderr));
    assert!(err["error"].as_str().unwrap().contains("timed out"));
    c.aic(&["stop", "demo", "slow"]).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mistakes_have_their_own_exit_codes() {
    let c = ctx().await;

    let unknown = c.aic(&["cards", "no-such-project"]).await;
    assert_eq!(unknown.code, 1);
    assert!(!unknown.stderr.trim().is_empty() && unknown.stdout.is_empty());
    assert_eq!(c.aic(&["send", "demo", "nobody", "x"]).await.code, 1);

    let unknown_json = c.aic(&["cards", "no-such-project", "--json"]).await;
    assert_eq!(unknown_json.code, 1);
    assert!(unknown_json.stdout.is_empty());
    let err: Value = serde_json::from_str(unknown_json.stderr.trim())
        .unwrap_or_else(|_| panic!("stderr is JSON: {:?}", unknown_json.stderr));
    assert!(err["error"].as_str().unwrap().contains("no-such-project") || err["error"].is_string());

    for args in [
        &[][..],
        &["frobnicate"],
        &["cards"],
        &["send", "demo", "main"],
        &["read", "demo"],
    ] {
        let out = c.aic(args).await;
        assert_eq!(out.code, 2, "{args:?}");
        assert!(out.stderr.to_lowercase().contains("usage"), "{args:?}");
    }

    for flag in ["--help", "-h"] {
        let help = run(vec![], &[flag]).await;
        assert_eq!(help.code, 0, "{flag} needs no server");
        for needle in [
            "projects",
            "cards",
            "send",
            "status",
            "read",
            "stop",
            "--wait",
            "--timeout",
            "--since",
            "--include-deltas",
            "--json",
            "--server",
            "--token",
            "AIC_SERVER",
            "AIC_TOKEN",
            "AIC_HOME",
        ] {
            assert!(
                help.stdout.contains(needle),
                "{flag} output should mention {needle}"
            );
        }
    }

    let wrong_token = run(
        vec![
            ("AIC_SERVER", c.url.clone()),
            ("AIC_TOKEN", "nope".to_string()),
        ],
        &["projects"],
    )
    .await;
    assert_eq!(wrong_token.code, 1);

    let unreachable = run(
        vec![
            ("AIC_SERVER", "http://127.0.0.1:9".to_string()),
            ("AIC_TOKEN", "x".to_string()),
        ],
        &["projects"],
    )
    .await;
    assert_eq!(unreachable.code, 3);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_server_is_found_three_ways() {
    let c = ctx().await;

    let by_flags = run(
        vec![],
        &[
            "projects", "--json", "--server", &c.url, "--token", "secret",
        ],
    )
    .await;
    assert_eq!(by_flags.code, 0, "stderr: {}", by_flags.stderr);

    let by_file = run(
        vec![("AIC_HOME", c.home.to_string_lossy().into_owned())],
        &["projects", "--json"],
    )
    .await;
    assert_eq!(by_file.code, 0, "stderr: {}", by_file.stderr);
    assert_eq!(by_file.json()[0]["id"], "demo");

    let empty = TempDir::new().unwrap();
    let nowhere = run(
        vec![("AIC_HOME", empty.path().to_string_lossy().into_owned())],
        &["projects"],
    )
    .await;
    assert_eq!(nowhere.code, 3, "missing server.json exits 3");
    assert!(!nowhere.stderr.trim().is_empty());
    let nowhere_json = run(
        vec![("AIC_HOME", empty.path().to_string_lossy().into_owned())],
        &["projects", "--json"],
    )
    .await;
    assert_eq!(nowhere_json.code, 3);
    let err: Value = serde_json::from_str(nowhere_json.stderr.trim())
        .unwrap_or_else(|_| panic!("stderr is JSON: {:?}", nowhere_json.stderr));
    assert_eq!(err["error"], "no server was found");

    let flags_win = run(
        vec![
            ("AIC_SERVER", "http://127.0.0.1:9".to_string()),
            ("AIC_TOKEN", "nope".to_string()),
        ],
        &["--server", &c.url, "--token", "secret", "projects"],
    )
    .await;
    assert_eq!(
        flags_win.code, 0,
        "flags may come before or after the command"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_model_call_ends_a_wait_with_its_own_exit_code() {
    let c = ctx().await;
    c.store
        .add_card(
            "demo",
            NewCard {
                name: "Broken".into(),
                model: Some("scenario:error".into()),
                created_by: "human".into(),
                ..NewCard::default()
            },
        )
        .unwrap();

    let waited = c
        .aic(&["send", "demo", "broken", "hi", "--wait", "--json"])
        .await;
    assert_eq!(
        waited.code, 5,
        "stdout: {} stderr: {}",
        waited.stdout, waited.stderr
    );
    let result = waited.json();
    assert_eq!(result["reply"], Value::Null);
    assert!(result["error"].as_str().unwrap().starts_with("404"));
    assert_eq!(result["state"], "idle");
    assert!(result["seq"].is_u64());
    assert!(
        waited.stderr.contains("the model call failed") && waited.stderr.contains("404"),
        "stderr: {}",
        waited.stderr
    );

    let text = c.aic(&["send", "demo", "broken", "hi", "--wait"]).await;
    assert_eq!(text.code, 5);
    assert!(text.stderr.contains("404"));

    let status = c.aic(&["status", "demo", "broken", "--json"]).await.json();
    assert!(status["last_error"].as_str().unwrap().starts_with("404"));
    let status = c.aic(&["status", "demo", "broken"]).await;
    assert!(
        status.stdout.contains("404"),
        "the status text shows the failure: {}",
        status.stdout
    );

    let fine = c
        .aic(&["send", "demo", "main", "hello", "--wait", "--json"])
        .await;
    assert_eq!(fine.code, 0);
    assert_eq!(fine.json()["error"], Value::Null);
    assert!(
        c.aic(&["--help"]).await.stdout.contains('5'),
        "help lists the exit code"
    );
}

/*
Project-chat CLI contract for m6-03 (fixed by this test):
- `aic chat send` sends the normal {"text": ...} route body.
- A failed server turn still prints the saved assistant result and its `failed`
  outcome, while retaining the normal non-zero server-refusal exit behaviour.
*/
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn chat_send_prints_the_saved_failure_result() {
    let c = ctx().await;
    let chat = c
        .store
        .create_project_chat("demo", Some("Broken model"))
        .unwrap();
    c.store
        .set_project_chat_model("demo", &chat.id, Some("scenario:error".into()))
        .unwrap();

    let sent = c
        .aic(&["chat", "send", "demo", &chat.id, "please fail"])
        .await;
    assert_eq!(
        sent.code, 1,
        "stdout: {} stderr: {}",
        sent.stdout, sent.stderr
    );
    assert!(
        sent.stdout.to_ascii_lowercase().contains("failed"),
        "the saved outcome is visible: stdout {:?}, stderr {:?}",
        sent.stdout,
        sent.stderr
    );

    let saved = c.store.load_project_chat("demo", &chat.id).unwrap();
    assert_eq!(saved.messages.len(), 2);
    assert_eq!(
        serde_json::to_value(saved.messages.last().unwrap()).unwrap()["outcome"],
        "failed"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn media_command_sets_dir_and_lists_files() {
    let c = ctx().await;
    let media_dir = c._dir.path().join("cli_media");
    std::fs::create_dir_all(&media_dir).unwrap();
    std::fs::write(media_dir.join("shot.png"), [137u8, 80, 78, 71]).unwrap();
    std::fs::write(media_dir.join("notes.txt"), b"ignored").unwrap();

    let set_res = c
        .aic(&[
            "media",
            "demo",
            "--set",
            media_dir.to_str().unwrap(),
            "--json",
        ])
        .await;
    assert_eq!(set_res.code, 0, "stderr: {}", set_res.stderr);
    let json = set_res.json();
    assert_eq!(json["items"].as_array().unwrap().len(), 2);
    assert_eq!(json["items"][0]["name"], "notes.txt");
    assert_eq!(json["items"][1]["name"], "shot.png");

    // Subsequent call without --set reads the persisted folder.
    let get_res = c.aic(&["media", "demo", "--json"]).await;
    assert_eq!(get_res.code, 0);
    let listed = get_res.json();
    assert_eq!(listed["items"][0]["name"], "notes.txt");
    assert_eq!(listed["items"][1]["name"], "shot.png");

    // `aic wait` settles immediately when no card is running.
    let wait_res = c.aic(&["wait", "demo", "--timeout", "10", "--json"]).await;
    assert_eq!(wait_res.code, 0, "stderr: {}", wait_res.stderr);
    let wait_json = wait_res.json();
    assert_eq!(wait_json["project"], "demo");
    assert_eq!(wait_json["settled"], true);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn workflow_commands_create_configure_and_reset_card() {
    let c = ctx().await;

    let add = c
        .aic(&["card-add", "demo", "Reviewer", "--parent", "main", "--json"])
        .await;
    assert_eq!(add.code, 0, "stderr: {}", add.stderr);
    assert_eq!(add.json()["id"], "reviewer");

    let prompt = c
        .aic(&[
            "prompt-set",
            "demo",
            "reviewer",
            "Review changes for bugs.",
            "--json",
        ])
        .await;
    assert_eq!(prompt.code, 0, "stderr: {}", prompt.stderr);
    assert_eq!(prompt.json()["ok"], true);

    let reset = c.aic(&["reset", "demo", "reviewer", "--json"]).await;
    assert_eq!(reset.code, 0, "stderr: {}", reset.stderr);
    assert_eq!(reset.json()["state"], "idle");
}

/*
Project-delete CLI contract fixed by this test:

aic project-delete <project> — deletes the whole project through the server, which
stops its cards first. Text mode prints "deleted" like `aic chat delete`;
--json prints {"ok": true}. An unknown project keeps the server's error and exit 1.
Missing argument is usage, exit 2.
*/
#[tokio::test]
async fn project_delete_removes_the_project() {
    let c = ctx().await;

    let out = c.aic(&["project-delete", "demo"]).await;
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert_eq!(out.stdout.trim(), "deleted");
    let out = c.aic(&["projects", "--json"]).await;
    assert!(!out.json().as_array().unwrap().iter().any(|p| p["id"] == "demo"));

    c.store
        .create_project(NewProject {
            name: "Second".into(),
            ..NewProject::default()
        })
        .unwrap();
    let out = c.aic(&["project-delete", "second", "--json"]).await;
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert_eq!(out.json(), json!({ "ok": true }));

    let out = c.aic(&["project-delete", "ghost"]).await;
    assert_eq!(out.code, 1);
    assert!(out.stderr.contains("ghost"), "stderr: {}", out.stderr);

    let out = c.aic(&["project-delete"]).await;
    assert_eq!(out.code, 2);
}
