use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Once};
use std::time::{Duration, Instant};

use aic_debug::DebugLog;
use aic_server::{serve, Runtime, RuntimeOptions, ServeOptions, ServerHandle};
use aic_store::Store;
use futures_util::StreamExt;
use reqwest::Method;
use serde_json::{json, Value};
use tempfile::TempDir;

const WAIT: Duration = Duration::from_secs(20);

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

struct Srv {
    dir: TempDir,
    base: String,
    addr: String,
    client: reqwest::Client,
    store: Arc<Store>,
    _handle: ServerHandle,
}

async fn srv() -> Srv {
    srv_with(|_| {}).await
}

async fn srv_with(change: impl FnOnce(&mut RuntimeOptions)) -> Srv {
    let dir = TempDir::new().unwrap();
    let ui = dir.path().join("ui");
    std::fs::create_dir_all(ui.join("assets")).unwrap();
    std::fs::write(ui.join("index.html"), "<html>aic ui</html>").unwrap();
    std::fs::write(ui.join("assets").join("app.js"), "console.log('aic')").unwrap();

    let root = dir.path().join("home");
    let store = Arc::new(Store::new(&root));
    let mut options = RuntimeOptions::with_pi(vec![fake_pi()]);
    change(&mut options);
    let runtime = Runtime::new(store.clone(), options);
    let handle = serve(
        runtime,
        ServeOptions {
            addr: "127.0.0.1:0".parse().unwrap(),
            token: Some("secret".into()),
            ui_dir: Some(ui),
            info_dir: Some(root.clone()),
            lan: None,
            lan_addrs: Some(vec!["127.0.0.2".parse().unwrap()]),
        },
    )
    .await
    .expect("server starts");
    let addr = handle.addr.to_string();
    Srv {
        dir,
        base: format!("http://{addr}"),
        addr,
        client: reqwest::Client::new(),
        store,
        _handle: handle,
    }
}

impl Srv {
    async fn call(&self, method: Method, path: &str, body: Option<Value>) -> (u16, Value) {
        let mut request = self
            .client
            .request(method, format!("{}{}", self.base, path))
            .bearer_auth("secret");
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.expect("request sent");
        let status = response.status().as_u16();
        let text = response.text().await.unwrap_or_default();
        (status, serde_json::from_str(&text).unwrap_or(Value::Null))
    }
    async fn get(&self, path: &str) -> (u16, Value) {
        self.call(Method::GET, path, None).await
    }
    async fn post(&self, path: &str, body: Value) -> (u16, Value) {
        self.call(Method::POST, path, Some(body)).await
    }
    async fn put(&self, path: &str, body: Value) -> (u16, Value) {
        self.call(Method::PUT, path, Some(body)).await
    }
    async fn patch(&self, path: &str, body: Value) -> (u16, Value) {
        self.call(Method::PATCH, path, Some(body)).await
    }

    /// A project "demo" whose first card echoes.
    async fn demo(&self, git: bool) {
        let (status, _) = self
            .post("/api/projects", json!({"name": "Demo", "git": git}))
            .await;
        assert_eq!(status, 200);
        let (status, _) = self
            .patch(
                "/api/projects/demo/cards/main",
                json!({"model": "scenario:echo"}),
            )
            .await;
        assert_eq!(status, 200);
    }

    async fn until(&self, what: &str, path: &str, done: impl Fn(&Value) -> bool) -> Value {
        let deadline = Instant::now() + WAIT;
        loop {
            let (_, value) = self.get(path).await;
            if done(&value) {
                return value;
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for: {what}; last: {value}"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
        .status
        .success();
    assert!(ok, "git {args:?} failed");
}

fn bare_remote(parent: &Path, name: &str) -> String {
    let path = parent.join(name);
    std::fs::create_dir_all(&path).unwrap();
    git(&path, &["init", "--bare", "--quiet"]);
    path.to_string_lossy().replace('\\', "/")
}

#[tokio::test]
async fn api_calls_need_the_token_and_the_ui_does_not() {
    let s = srv().await;
    let plain = reqwest::Client::new();

    let no_token = plain
        .get(format!("{}/api/projects", s.base))
        .send()
        .await
        .unwrap();
    assert_eq!(no_token.status().as_u16(), 401);
    let wrong = plain
        .get(format!("{}/api/projects?token=nope", s.base))
        .send()
        .await
        .unwrap();
    assert_eq!(wrong.status().as_u16(), 401);
    let in_query = plain
        .get(format!("{}/api/projects?token=secret", s.base))
        .send()
        .await
        .unwrap();
    assert_eq!(in_query.status().as_u16(), 200);

    assert_eq!(s.get("/api/health").await, (200, json!({"ok": true})));
    assert_eq!(s.get("/api/projects").await, (200, json!([])));
    let (status, body) = s.get("/api/no-such-route").await;
    assert_eq!(status, 404);
    assert!(body["error"].is_string());

    for path in ["/", "/index.html", "/some/page/in/the/app"] {
        let page = plain
            .get(format!("{}{}", s.base, path))
            .send()
            .await
            .unwrap();
        assert_eq!(page.status().as_u16(), 200, "{path}");
        assert_eq!(page.text().await.unwrap(), "<html>aic ui</html>", "{path}");
    }
    let asset = plain
        .get(format!("{}/assets/app.js", s.base))
        .send()
        .await
        .unwrap();
    assert_eq!(asset.text().await.unwrap(), "console.log('aic')");
}

#[tokio::test]
async fn the_server_writes_where_it_can_be_found() {
    let s = srv().await;
    let info: Value = serde_json::from_str(
        &std::fs::read_to_string(s.dir.path().join("home").join("server.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(info, json!({"url": s.base, "token": "secret"}));
}

#[tokio::test]
async fn system_resources_report_this_machine() {
    let s = srv().await;

    // Like every /api route, it needs the token.
    let plain = reqwest::Client::new();
    let no_token = plain
        .get(format!("{}/api/system/resources", s.base))
        .send()
        .await
        .unwrap();
    assert_eq!(no_token.status().as_u16(), 401);

    let (status, body) = s.get("/api/system/resources").await;
    assert_eq!(status, 200);
    for field in [
        "cpu_percent",
        "ram_used_bytes",
        "ram_total_bytes",
        "disk_used_bytes",
        "disk_total_bytes",
        "net_rx_bytes_per_sec",
        "net_tx_bytes_per_sec",
    ] {
        assert!(
            body[field].is_number(),
            "{field} should be a number, got {body}"
        );
    }

    let cpu = body["cpu_percent"].as_f64().unwrap();
    assert!(
        (0.0..=100.0).contains(&cpu),
        "cpu_percent out of range: {cpu}"
    );

    for (used, total) in [
        (
            body["ram_used_bytes"].as_u64().unwrap(),
            body["ram_total_bytes"].as_u64().unwrap(),
        ),
        (
            body["disk_used_bytes"].as_u64().unwrap(),
            body["disk_total_bytes"].as_u64().unwrap(),
        ),
    ] {
        assert!(total > 0, "the totals should be positive: {body}");
        assert!(used <= total, "used should not exceed total: {body}");
    }

    assert!(body["net_rx_bytes_per_sec"].as_f64().unwrap() >= 0.0);
    assert!(body["net_tx_bytes_per_sec"].as_f64().unwrap() >= 0.0);
}

#[tokio::test]
async fn a_token_made_by_the_server_is_long_and_random() {
    let mut tokens = Vec::new();
    for _ in 0..2 {
        let dir = TempDir::new().unwrap();
        let store = Arc::new(Store::new(dir.path()));
        let runtime = Runtime::new(store, RuntimeOptions::with_pi(vec![fake_pi()]));
        let handle = serve(
            runtime,
            ServeOptions {
                addr: "127.0.0.1:0".parse().unwrap(),
                token: None,
                ui_dir: None,
                info_dir: None,
                lan: None,
                lan_addrs: None,
            },
        )
        .await
        .expect("server starts");
        tokens.push(handle.token.clone());
        handle.shutdown().await;
    }
    for token in &tokens {
        assert_eq!(token.len(), 64, "32 random bytes as hex");
        assert!(token.chars().all(|c| c.is_ascii_hexdigit()));
    }
    assert_ne!(tokens[0], tokens[1]);
    // Two tokens made a moment apart share no long run of characters, as time-based ones would.
    let shared_prefix = tokens[0]
        .chars()
        .zip(tokens[1].chars())
        .take_while(|(a, b)| a == b)
        .count();
    assert!(shared_prefix < 8, "tokens start alike: {tokens:?}");
}

#[tokio::test]
async fn projects_can_be_made_listed_and_changed() {
    let s = srv().await;
    let (status, made) = s
        .post(
            "/api/projects",
            json!({"name": "Order Sync", "group": "shop", "git": false}),
        )
        .await;
    assert_eq!(status, 200);
    assert_eq!(made["id"], "order-sync");
    assert_eq!(made["cards"][0]["id"], "main");

    let (_, list) = s.get("/api/projects").await;
    assert_eq!(
        list,
        json!([{"id": "order-sync", "name": "Order Sync", "group": "shop", "running": false,
                "cards": [{"id": "main", "name": made["cards"][0]["name"], "parent": null, "model": null, "state": "stopped"}]}])
    );

    assert_eq!(
        s.post("/api/projects", json!({"name": "order sync"}))
            .await
            .0,
        409
    );
    assert_eq!(s.post("/api/projects", json!({"name": "!!"})).await.0, 400);
    assert_eq!(s.post("/api/projects", json!({})).await.0, 400);

    let (status, changed) = s
        .patch(
            "/api/projects/order-sync",
            json!({"name": "Orders", "group": "retail", "lead_can_add_cards": true,
                   "limits": {"max_cards": 3, "max_running": 1}}),
        )
        .await;
    assert_eq!(status, 200);
    assert_eq!(
        (changed["id"].as_str(), changed["name"].as_str()),
        (Some("order-sync"), Some("Orders"))
    );
    assert_eq!(changed["limits"], json!({"max_cards": 3, "max_running": 1}));
    assert_eq!(changed["lead_can_add_cards"], true);

    let (status, detail) = s.get("/api/projects/order-sync").await;
    assert_eq!(status, 200);
    assert_eq!(detail["project"]["group"], "retail");
    assert_eq!(detail["status"]["main"]["state"], "stopped");
    assert_eq!(detail["assignments"], json!([]));
    assert_eq!(s.get("/api/projects/nope").await.0, 404);

    let (status, limits) = s.get("/api/limits/recommended").await;
    assert_eq!(status, 200);
    assert!(limits["max_running"].as_u64().unwrap() >= 2);
}

#[tokio::test]
async fn cards_can_be_added_changed_and_removed() {
    let s = srv().await;
    s.demo(false).await;

    let (status, card) = s
        .post("/api/projects/demo/cards", json!({"name": "Worker A", "parent": "main", "model": "scenario:echo", "tools": ["read"]}))
        .await;
    assert_eq!(status, 200);
    assert_eq!(
        (
            card["id"].as_str(),
            card["parent"].as_str(),
            card["created_by"].as_str()
        ),
        (Some("worker-a"), Some("main"), Some("human"))
    );
    assert_eq!(
        s.post("/api/projects/demo/cards", json!({"name": "worker a"}))
            .await
            .0,
        409
    );
    assert_eq!(
        s.post(
            "/api/projects/demo/cards",
            json!({"name": "x", "parent": "nobody"})
        )
        .await
        .0,
        404
    );

    let (status, changed) = s
        .patch(
            "/api/projects/demo/cards/worker-a",
            json!({"name": "Helper", "model": "scenario:slow", "replace_system_prompt": true}),
        )
        .await;
    assert_eq!(status, 200);
    assert_eq!(
        (changed["name"].as_str(), changed["model"].as_str()),
        (Some("Helper"), Some("scenario:slow"))
    );
    assert_eq!(changed["replace_system_prompt"], true);
    assert_eq!(
        changed["tools"],
        json!(["read"]),
        "fields that are not sent are kept"
    );

    let deleted = s
        .call(Method::DELETE, "/api/projects/demo/cards/worker-a", None)
        .await;
    assert_eq!(deleted.0, 204);
    assert_eq!(
        s.get("/api/projects/demo/cards/worker-a/status").await.0,
        404
    );
    assert_eq!(
        s.call(Method::DELETE, "/api/projects/demo/cards/worker-a", None)
            .await
            .0,
        404
    );
}

#[tokio::test]
async fn routes_that_need_no_input_take_no_body() {
    let s = srv().await;
    s.demo(false).await;
    let card = "/api/projects/demo/cards/main";
    for path in [
        format!("{card}/start"),
        format!("{card}/abort"),
        format!("{card}/stop"),
        "/api/projects/demo/git/init".to_string(),
        "/api/projects/demo/git/fetch".to_string(),
        "/api/projects/demo/git/push".to_string(),
        "/api/projects/demo/git/pull".to_string(),
    ] {
        let (status, body) = s.call(Method::POST, &path, None).await;
        assert!(
            status == 200 || status == 409,
            "{path} with no body gave {status}: {body}"
        );
    }
    assert_eq!(s.get("/api/projects/demo/git").await.1["is_repo"], true);
}

#[tokio::test]
async fn a_card_in_use_cannot_be_removed() {
    let s = srv().await;
    s.demo(false).await;
    let (status, body) = s
        .call(Method::DELETE, "/api/projects/demo/cards/main", None)
        .await;
    assert_eq!(status, 409, "the only card of a project stays");
    assert!(body["error"].is_string());

    assert_eq!(
        s.post(
            "/api/projects/demo/cards",
            json!({"name": "W", "parent": "main"})
        )
        .await
        .0,
        200
    );
    assert_eq!(
        s.call(Method::DELETE, "/api/projects/demo/cards/main", None)
            .await
            .0,
        409,
        "it has a worker"
    );
    assert_eq!(
        s.call(Method::DELETE, "/api/projects/demo/cards/w", None)
            .await
            .0,
        204
    );
}

#[tokio::test]
async fn a_chat_over_http() {
    let s = srv().await;
    s.demo(false).await;
    let card = "/api/projects/demo/cards/main";

    assert_eq!(
        s.post(
            &format!("{card}/message"),
            json!({"text": "hello over http"})
        )
        .await
        .0,
        202
    );
    assert_eq!(s.post(&format!("{card}/message"), json!({})).await.0, 400);
    let status = s
        .until("the reply", &format!("{card}/status"), |v| {
            v["state"] == "idle" && v["last_reply"] == "hello over http"
        })
        .await;
    let last = status["last_seq"].as_u64().unwrap();

    let (code, events) = s.get(&format!("{card}/events?since=0")).await;
    assert_eq!(code, 200);
    let events = events.as_array().unwrap().clone();
    assert_eq!(events.len() as u64, last);
    assert_eq!(events[0]["seq"], 1);
    assert!(events
        .iter()
        .any(|e| e["event"]["type"] == "assistant_message"
            && e["event"]["text"] == "hello over http"));
    assert_eq!(
        s.get(&format!("{card}/events?since={last}")).await.1,
        json!([])
    );
    assert_eq!(
        s.get(&format!("{card}/events"))
            .await
            .1
            .as_array()
            .unwrap()
            .len() as u64,
        last
    );

    let has_delta = |list: &Value| {
        list.as_array().unwrap().iter().any(|e| {
            matches!(
                e["event"]["type"].as_str(),
                Some("thinking_delta" | "text_delta")
            )
        })
    };
    assert!(
        has_delta(&Value::Array(events.clone())),
        "deltas are logged"
    );
    let (code, without) = s
        .get(&format!("{card}/events?since=0&include_deltas=false"))
        .await;
    assert_eq!(code, 200);
    assert!(
        !has_delta(&without),
        "include_deltas=false omits deltas: {without}"
    );
    assert!(without
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["event"]["type"] == "assistant_message"));
    let (_, with_deltas) = s
        .get(&format!("{card}/events?since=0&include_deltas=true"))
        .await;
    assert_eq!(with_deltas, Value::Array(events.clone()));

    assert_eq!(status["tokens_per_sec"].as_f64(), Some(0.0));

    let (_, listed) = s.get("/api/projects").await;
    assert_eq!(
        listed[0]["running"], false,
        "an idle agent does not make the project running"
    );
    assert_eq!(listed[0]["cards"][0]["state"], "idle");

    assert_eq!(s.post(&format!("{card}/abort"), json!({})).await.0, 200);
    let (code, stopped) = s.post(&format!("{card}/stop"), json!({})).await;
    assert_eq!((code, stopped["state"].as_str()), (200, Some("stopped")));
    let (code, started) = s.post(&format!("{card}/start"), json!({})).await;
    assert_eq!((code, started["state"].as_str()), (200, Some("idle")));
    assert_eq!(
        s.post(
            "/api/projects/demo/cards/nobody/message",
            json!({"text": "x"})
        )
        .await
        .0,
        404
    );
}

#[tokio::test]
async fn events_limit_returns_the_tail_after_filtering() {
    let s = srv().await;
    s.demo(false).await;
    let card = "/api/projects/demo/cards/main";
    assert_eq!(
        s.post(&format!("{card}/message"), json!({"text": "hello"}))
            .await
            .0,
        202
    );
    s.until("the reply", &format!("{card}/status"), |v| {
        v["state"] == "idle" && v["last_reply"] == "hello"
    })
    .await;

    let all = s
        .get(&format!("{card}/events?since=0"))
        .await
        .1
        .as_array()
        .unwrap()
        .clone();
    assert!(all.len() >= 4, "not enough events: {all:?}");

    let tail = s.get(&format!("{card}/events?since=0&limit=3")).await.1;
    let tail = tail.as_array().unwrap();
    assert_eq!(tail.len(), 3);
    assert_eq!(tail, &all[all.len() - 3..]);
    let seqs: Vec<u64> = tail
        .iter()
        .map(|event| event["seq"].as_u64().unwrap())
        .collect();
    assert!(
        seqs.windows(2).all(|pair| pair[0] < pair[1]),
        "ascending: {seqs:?}"
    );

    let (_, huge) = s.get(&format!("{card}/events?since=0&limit=1000")).await;
    assert_eq!(huge.as_array().unwrap(), &all);
    let (_, none) = s.get(&format!("{card}/events?since=0&limit=0")).await;
    assert_eq!(none, json!([]));

    let without_deltas = s
        .get(&format!("{card}/events?since=0&include_deltas=false"))
        .await
        .1
        .as_array()
        .unwrap()
        .clone();
    let filtered_tail = s
        .get(&format!(
            "{card}/events?since=0&include_deltas=false&limit=2"
        ))
        .await
        .1;
    assert_eq!(
        filtered_tail.as_array().unwrap(),
        &without_deltas[without_deltas.len() - 2..]
    );
    assert!(filtered_tail
        .as_array()
        .unwrap()
        .iter()
        .all(|event| event["event"]["type"] != "text_delta"
            && event["event"]["type"] != "thinking_delta"));

    let since = all[1]["seq"].as_u64().unwrap();
    let after_since = s
        .get(&format!("{card}/events?since={since}&limit=2"))
        .await
        .1;
    let expected_from_since = all
        .iter()
        .filter(|event| event["seq"].as_u64().unwrap() > since)
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(
        after_since.as_array().unwrap(),
        &expected_from_since[expected_from_since.len() - 2..]
    );
}

#[tokio::test]
async fn project_running_is_true_only_while_a_card_is_running() {
    let s = srv().await;
    s.demo(false).await;
    let card = "/api/projects/demo/cards/main";
    assert_eq!(
        s.patch(card, json!({"model": "scenario:slow"})).await.0,
        200
    );
    assert_eq!(
        s.post(&format!("{card}/message"), json!({"text": "go"}))
            .await
            .0,
        202
    );
    let status = s
        .until("the run to start", &format!("{card}/status"), |v| {
            v["state"] == "running"
        })
        .await;
    assert!(
        status["tokens_per_sec"].as_f64().unwrap_or(-1.0) >= 0.0,
        "tokens_per_sec should be present and non-negative: {status}"
    );
    let (_, listed) = s.get("/api/projects").await;
    assert_eq!(listed[0]["running"], true);
    assert_eq!(listed[0]["cards"][0]["state"], "running");

    assert_eq!(s.post(&format!("{card}/stop"), json!({})).await.0, 200);
    let (_, listed) = s.get("/api/projects").await;
    assert_eq!(listed[0]["running"], false);
    assert_eq!(listed[0]["cards"][0]["state"], "stopped");
    let status = s.get(&format!("{card}/status")).await.1;
    assert_eq!(status["tokens_per_sec"].as_f64(), Some(0.0));
}

#[tokio::test]
async fn card_files_plan_scripts_and_prompt() {
    let s = srv().await;
    s.demo(false).await;
    let card = "/api/projects/demo/cards/main";

    assert_eq!(
        s.get(&format!("{card}/files/prompt")).await,
        (200, json!({"text": ""}))
    );
    assert_eq!(
        s.put(
            &format!("{card}/files/prompt"),
            json!({"text": "Be brief."})
        )
        .await
        .0,
        200
    );
    assert_eq!(
        s.get(&format!("{card}/files/prompt")).await.1,
        json!({"text": "Be brief."})
    );
    let (_, full) = s.get(&format!("{card}/system-prompt")).await;
    assert!(full["text"].as_str().unwrap().starts_with("Be brief."));
    assert!(full["text"].as_str().unwrap().contains("plan.md"));

    assert_eq!(
        s.put(&format!("{card}/files/notes"), json!({"text": "x"}))
            .await
            .0,
        400
    );
    assert_eq!(s.get(&format!("{card}/files/bogus")).await.0, 404);
    for name in ["notes", "notes-detail", "plan"] {
        assert_eq!(
            s.get(&format!("{card}/files/{name}")).await,
            (200, json!({"text": ""})),
            "{name}"
        );
    }

    assert_eq!(
        s.get(&format!("{card}/plan")).await.1,
        json!({"text": "", "items": []})
    );
    s.store
        .write_card_file(
            "demo",
            "main",
            aic_store::CardFile::Plan,
            "- [~] half done\n",
        )
        .unwrap();
    let (_, plan) = s.get(&format!("{card}/plan")).await;
    assert_eq!(
        plan["items"],
        json!([{"text": "half done", "state": "doing"}])
    );

    assert_eq!(s.get(&format!("{card}/scripts")).await, (200, json!([])));
    let script = s.store.project_dir("demo").join("scripts").join("deploy");
    std::fs::create_dir_all(&script).unwrap();
    std::fs::write(
        script.join("SKILL.md"),
        "---\nname: deploy\ndescription: Ships it\n---\n",
    )
    .unwrap();
    let (_, scripts) = s.get(&format!("{card}/scripts")).await;
    assert_eq!(
        (scripts[0]["name"].as_str(), scripts[0]["shared"].as_bool()),
        (Some("deploy"), Some(true))
    );
}

#[tokio::test]
async fn a_new_session_over_http_returns_status_and_keeps_the_files() {
    let s = srv().await;
    s.demo(false).await;
    let card = "/api/projects/demo/cards/main";

    // A run gives the card a chat and a last reply.
    assert_eq!(
        s.post(
            &format!("{card}/message"),
            json!({"text": "hello over http"})
        )
        .await
        .0,
        202
    );
    let status = s
        .until("the reply", &format!("{card}/status"), |v| {
            v["state"] == "idle" && v["last_reply"] == "hello over http"
        })
        .await;
    assert!(status["last_reply"].is_string());

    s.store
        .write_card_file("demo", "main", aic_store::CardFile::Notes, "kept notes")
        .unwrap();
    s.store
        .write_card_file(
            "demo",
            "main",
            aic_store::CardFile::NotesDetail,
            "kept detail",
        )
        .unwrap();
    s.store
        .write_card_file(
            "demo",
            "main",
            aic_store::CardFile::Plan,
            "- [x] kept step\n",
        )
        .unwrap();
    let script = s
        .store
        .card_dir("demo", "main")
        .join("scripts")
        .join("keep");
    std::fs::create_dir_all(&script).unwrap();
    std::fs::write(
        script.join("SKILL.md"),
        "---\nname: keep\ndescription: Kept on disk\n---\n",
    )
    .unwrap();

    // The route takes no body and returns the card's status.
    let (code, status) = s
        .call(Method::POST, &format!("{card}/new-session"), None)
        .await;
    assert_eq!(code, 200);
    assert_eq!(status["state"].as_str(), Some("idle"));
    assert_eq!(status["last_reply"], Value::Null, "the chat is cleared");
    assert_eq!(status["last_error"], Value::Null);

    // Notes, detailed notes, plan and scripts stay on disk.
    assert_eq!(
        s.get(&format!("{card}/files/notes")).await.1,
        json!({"text": "kept notes"})
    );
    assert_eq!(
        s.get(&format!("{card}/files/notes-detail")).await.1,
        json!({"text": "kept detail"})
    );
    assert_eq!(
        s.get(&format!("{card}/plan")).await.1["items"],
        json!([{"text": "kept step", "state": "done"}])
    );
    let (_, scripts) = s.get(&format!("{card}/scripts")).await;
    assert_eq!(
        (scripts[0]["name"].as_str(), scripts[0]["shared"].as_bool()),
        (Some("keep"), Some(false))
    );

    // The chat works after the reset, and the old reply is gone.
    assert_eq!(
        s.post(
            &format!("{card}/message"),
            json!({"text": "after the reset"})
        )
        .await
        .0,
        202
    );
    let status = s
        .until(
            "the reply after the reset",
            &format!("{card}/status"),
            |v| v["state"] == "idle" && v["last_reply"] == "after the reset",
        )
        .await;
    assert_eq!(status["state"].as_str(), Some("idle"));
}

#[tokio::test]
async fn models_over_http() {
    let s = srv().await;
    assert_eq!(
        s.post("/api/projects", json!({"name": "Demo", "git": false}))
            .await
            .0,
        200
    );
    let card = "/api/projects/demo/cards/main";

    let (status, models) = s.get(&format!("{card}/models")).await;
    assert_eq!(status, 200);
    assert_eq!(
        models[1],
        json!({"provider": "fake", "id": "fake-large", "name": models[1]["name"]})
    );

    assert_eq!(
        s.put(
            &format!("{card}/model"),
            json!({"provider": "fake", "id": "fake-large"})
        )
        .await
        .0,
        200
    );
    let (_, detail) = s.get("/api/projects/demo").await;
    assert_eq!(detail["project"]["cards"][0]["model"], "fake/fake-large");
    assert_eq!(
        s.put(&format!("{card}/model"), json!({"provider": "fake"}))
            .await
            .0,
        400
    );
}

#[tokio::test]
async fn thinking_levels_over_http() {
    let s = srv().await;
    assert_eq!(
        s.post("/api/projects", json!({"name": "Demo", "git": false}))
            .await
            .0,
        200
    );
    let card = "/api/projects/demo/cards/main";

    let (status, created) = s
        .post(
            "/api/projects/demo/cards",
            json!({"name": "Worker", "thinking": "low"}),
        )
        .await;
    assert_eq!(status, 200);
    assert_eq!(created["thinking"], "low");
    assert_eq!(
        s.post(
            "/api/projects/demo/cards",
            json!({"name": "Bad", "thinking": "extreme"})
        )
        .await
        .0,
        400
    );
    assert_eq!(s.get("/api/projects/demo/cards/bad/status").await.0, 404);

    assert_eq!(
        s.put(&format!("{card}/thinking"), json!({"thinking": "high"}))
            .await,
        (200, json!({"ok": true}))
    );
    let (_, detail) = s.get("/api/projects/demo").await;
    assert_eq!(detail["project"]["cards"][0]["thinking"], "high");

    assert_eq!(
        s.put(&format!("{card}/thinking"), json!({"thinking": "extreme"}))
            .await
            .0,
        400
    );
    assert_eq!(s.put(&format!("{card}/thinking"), json!({})).await.0, 400);
    let (_, detail) = s.get("/api/projects/demo").await;
    assert_eq!(
        detail["project"]["cards"][0]["thinking"], "high",
        "a refused level changes nothing"
    );

    assert_eq!(
        s.put(&format!("{card}/thinking"), json!({"thinking": null}))
            .await,
        (200, json!({"ok": true}))
    );
    let (_, detail) = s.get("/api/projects/demo").await;
    assert_eq!(detail["project"]["cards"][0]["thinking"], Value::Null);
    assert_eq!(
        s.put(
            "/api/projects/demo/cards/nobody/thinking",
            json!({"thinking": "high"})
        )
        .await
        .0,
        404
    );
}

#[tokio::test]
async fn git_buttons_over_http() {
    let s = srv().await;
    s.demo(true).await;
    let base = "/api/projects/demo/git";

    let (status, state) = s.get(base).await;
    assert_eq!(status, 200);
    assert_eq!(
        (state["available"].as_bool(), state["is_repo"].as_bool()),
        (Some(true), Some(true))
    );
    let changed: Vec<&str> = state["changed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["path"].as_str().unwrap())
        .collect();
    assert!(changed.contains(&"project.json") && changed.contains(&".gitignore"));
    assert!(!changed.iter().any(|p| p.starts_with("chats/")));

    assert_eq!(
        s.post(&format!("{base}/commit"), json!({"message": ""}))
            .await
            .0,
        400
    );
    let (status, commit) = s
        .post(&format!("{base}/commit"), json!({"message": "first save"}))
        .await;
    assert_eq!(status, 200);
    assert!(commit["hash"].as_str().unwrap().len() >= 7);
    assert_eq!(
        s.post(&format!("{base}/commit"), json!({"message": "again"}))
            .await
            .0,
        409
    );
    assert_eq!(
        s.post(&format!("{base}/push"), json!({})).await.0,
        409,
        "no remote yet"
    );

    let remote = bare_remote(s.dir.path(), "remote.git");
    assert_eq!(
        s.patch("/api/projects/demo", json!({"remote": remote}))
            .await
            .0,
        200
    );
    let (status, pushed) = s.post(&format!("{base}/push"), json!({})).await;
    assert_eq!(status, 200);
    assert_eq!(
        (pushed["remote"].as_str(), pushed["ahead"].as_u64()),
        (Some(remote.as_str()), Some(0))
    );
    assert_eq!(s.post(&format!("{base}/fetch"), json!({})).await.0, 200);
    assert_eq!(s.post(&format!("{base}/pull"), json!({})).await.0, 200);

    assert_eq!(
        s.post("/api/projects/demo/cards/main/start", json!({}))
            .await
            .0,
        200
    );
    let (status, refused) = s.post(&format!("{base}/pull"), json!({})).await;
    assert_eq!(status, 409, "pull is refused while a card is running");
    assert!(refused["error"].is_string());
}

#[tokio::test]
async fn a_project_without_git_can_get_it_later() {
    let s = srv().await;
    s.demo(false).await;
    let (_, state) = s.get("/api/projects/demo/git").await;
    assert_eq!(state["is_repo"], false);
    assert_eq!(
        s.post("/api/projects/demo/git/commit", json!({"message": "x"}))
            .await
            .0,
        409
    );
    let (status, state) = s.post("/api/projects/demo/git/init", json!({})).await;
    assert_eq!((status, state["is_repo"].as_bool()), (200, Some(true)));
}

#[tokio::test]
async fn importing_local_folders() {
    let s = srv().await;

    let plain = s.dir.path().join("My Code");
    std::fs::create_dir_all(&plain).unwrap();
    let (status, project) = s.post("/api/projects/import", json!({"path": plain})).await;
    assert_eq!(status, 200);
    assert_eq!(
        (project["id"].as_str(), project["group"].as_str()),
        (Some("my-code"), Some("My Code"))
    );
    assert_eq!(
        PathBuf::from(project["working_dir"].as_str().unwrap()),
        plain
    );
    assert!(
        !plain.join("project.json").exists(),
        "nothing is written into the working folder"
    );

    let other = TempDir::new().unwrap();
    let source = Store::new(other.path());
    source
        .create_project(aic_store::NewProject {
            name: "Shared".into(),
            ..Default::default()
        })
        .unwrap();
    source
        .write_card_file("shared", "main", aic_store::CardFile::Notes, "kept")
        .unwrap();
    let (status, project) = s
        .post(
            "/api/projects/import",
            json!({"path": source.project_dir("shared")}),
        )
        .await;
    assert_eq!((status, project["id"].as_str()), (200, Some("shared")));
    assert_eq!(
        s.get("/api/projects/shared/cards/main/files/notes").await.1,
        json!({"text": "kept"})
    );

    assert_eq!(
        s.post(
            "/api/projects/import",
            json!({"path": source.project_dir("shared")})
        )
        .await
        .0,
        409
    );
    assert_eq!(
        s.post(
            "/api/projects/import",
            json!({"path": s.dir.path().join("missing")})
        )
        .await
        .0,
        404
    );
    assert_eq!(s.post("/api/projects/import", json!({})).await.0, 400);
}

#[tokio::test]
async fn importing_from_a_git_address() {
    let s = srv().await;

    // An ordinary repo becomes a working folder.
    let code_remote = bare_remote(s.dir.path(), "tool.git");
    let work = s.dir.path().join("seed");
    std::fs::create_dir_all(&work).unwrap();
    git(&work, &["init", "--quiet"]);
    std::fs::write(work.join("readme.md"), "hello").unwrap();
    git(&work, &["add", "-A"]);
    git(
        &work,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "--quiet",
            "-m",
            "seed",
        ],
    );
    git(&work, &["push", "--quiet", &code_remote, "HEAD"]);

    let (status, project) = s
        .post("/api/projects/import", json!({"url": code_remote}))
        .await;
    assert_eq!(status, 200);
    assert_eq!(project["id"], "tool");
    let cloned = PathBuf::from(project["working_dir"].as_str().unwrap());
    assert_eq!(cloned, s.dir.path().join("home").join("repos").join("tool"));
    assert_eq!(
        std::fs::read_to_string(cloned.join("readme.md")).unwrap(),
        "hello"
    );

    // A repo holding a saved project becomes that project, and keeps its remote.
    let other = srv().await;
    other.demo(true).await;
    let project_remote = bare_remote(s.dir.path(), "saved.git");
    assert_eq!(
        other
            .patch("/api/projects/demo", json!({"remote": project_remote}))
            .await
            .0,
        200
    );
    assert_eq!(
        other
            .post("/api/projects/demo/git/commit", json!({"message": "save"}))
            .await
            .0,
        200
    );
    assert_eq!(
        other.post("/api/projects/demo/git/push", json!({})).await.0,
        200
    );

    let (status, project) = s
        .post("/api/projects/import", json!({"url": project_remote}))
        .await;
    assert_eq!((status, project["id"].as_str()), (200, Some("demo")));
    let (_, state) = s.get("/api/projects/demo/git").await;
    assert_eq!(
        (state["is_repo"].as_bool(), state["remote"].as_str()),
        (Some(true), Some(project_remote.as_str()))
    );

    assert_eq!(
        s.post(
            "/api/projects/import",
            json!({"url": "no-such-place/x.git"})
        )
        .await
        .0,
        400
    );
}

#[tokio::test]
async fn folders_can_be_listed_for_picking() {
    let s = srv().await;
    std::fs::create_dir_all(s.dir.path().join("pick").join("b")).unwrap();
    std::fs::create_dir_all(s.dir.path().join("pick").join("a")).unwrap();
    std::fs::write(s.dir.path().join("pick").join("file.txt"), "x").unwrap();

    let path = s.dir.path().join("pick");
    let (status, listing) = s
        .get(&format!(
            "/api/fs?path={}",
            path.to_string_lossy().replace('\\', "/")
        ))
        .await;
    assert_eq!(status, 200);
    assert_eq!(listing["dirs"], json!(["a", "b"]));
    assert_eq!(PathBuf::from(listing["path"].as_str().unwrap()), path);
    assert_eq!(
        PathBuf::from(listing["parent"].as_str().unwrap()),
        s.dir.path()
    );

    let (status, home) = s.get("/api/fs").await;
    assert_eq!(status, 200);
    assert!(Path::new(home["path"].as_str().unwrap()).is_dir());
    assert_eq!(s.get("/api/fs?path=/no/such/folder/anywhere").await.0, 404);
}

#[tokio::test]
async fn live_events_arrive_over_websocket() {
    let s = srv().await;
    s.demo(false).await;

    let refused = tokio_tungstenite::connect_async(format!("ws://{}/api/ws", s.addr)).await;
    assert!(refused.is_err(), "no token, no stream");

    let (mut socket, _) =
        tokio_tungstenite::connect_async(format!("ws://{}/api/ws?token=secret", s.addr))
            .await
            .expect("websocket connects");
    assert_eq!(
        s.post(
            "/api/projects/demo/cards/main/message",
            json!({"text": "live"})
        )
        .await
        .0,
        202
    );

    let mut seen = Vec::new();
    let deadline = Instant::now() + WAIT;
    loop {
        let message = tokio::time::timeout_at(deadline.into(), socket.next())
            .await
            .expect("an event in time")
            .expect("stream open")
            .expect("a message");
        if !message.is_text() {
            continue;
        }
        let envelope: Value = serde_json::from_str(message.to_text().unwrap()).unwrap();
        let settled = envelope["event"]["type"] == "run_settled";
        seen.push(envelope);
        if settled {
            break;
        }
    }
    assert!(seen
        .iter()
        .all(|e| e["project"] == "demo" && e["card"] == "main" && e["at_ms"].is_u64()));
    let seqs: Vec<u64> = seen.iter().map(|e| e["seq"].as_u64().unwrap()).collect();
    assert_eq!(
        seqs,
        (seqs[0]..seqs[0] + seqs.len() as u64).collect::<Vec<_>>()
    );
    assert!(seen
        .iter()
        .any(|e| e["event"] == json!({"type": "text_delta", "text": "live"})));
}

#[test]
fn the_check_command_saves_what_the_engine_sends() {
    let dir = TempDir::new().unwrap();
    let out = dir.path().join("records.jsonl");
    let run = Command::new(env!("CARGO_BIN_EXE_aic-server"))
        .args(["check", "--engine-command", &fake_pi(), "--out"])
        .arg(&out)
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );

    let text = std::fs::read_to_string(&out).unwrap();
    let records: Vec<Value> = text
        .lines()
        .map(|l| serde_json::from_str(l).expect("each line is JSON"))
        .collect();
    let kinds: Vec<&str> = records
        .iter()
        .map(|r| r["type"].as_str().unwrap_or(""))
        .collect();
    assert!(kinds.contains(&"agent_start") && kinds.contains(&"message_update"));
    assert_eq!(kinds.last(), Some(&"agent_settled"));

    let missing = Command::new(env!("CARGO_BIN_EXE_aic-server"))
        .args([
            "check",
            "--engine-command",
            "no-such-program-aic-test",
            "--out",
        ])
        .arg(dir.path().join("none.jsonl"))
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(1));
}

#[test]
fn the_program_explains_itself() {
    for flag in ["--help", "-h"] {
        let help = Command::new(env!("CARGO_BIN_EXE_aic-server"))
            .arg(flag)
            .output()
            .unwrap();
        assert_eq!(help.status.code(), Some(0), "{flag}");
        let text = String::from_utf8_lossy(&help.stdout).to_string();
        for needle in [
            "--port",
            "--root",
            "--ui",
            "--engine-command",
            "check",
            "--model",
            "--out",
            "8790",
            "--lan",
            "--no-lan",
            "--debug-dir",
        ] {
            assert!(
                text.contains(needle),
                "{flag} output should mention {needle}"
            );
        }
    }
    let unknown = Command::new(env!("CARGO_BIN_EXE_aic-server"))
        .arg("--frobnicate")
        .output()
        .unwrap();
    assert_eq!(unknown.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&unknown.stderr).contains("--help"));
}

/// The stand-in network address the test server listens on when network access is on.
/// Every address starting with 127 is this device itself, so no real network is needed.
fn lan_url(s: &Srv) -> String {
    let port = s.addr.rsplit(':').next().unwrap();
    format!("http://127.0.0.2:{port}")
}

async fn reachable(url: &str, token: Option<&str>) -> Option<u16> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(3))
        .build()
        .unwrap();
    let mut request = client.get(format!("{url}/api/health"));
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    request.send().await.ok().map(|r| r.status().as_u16())
}

#[tokio::test]
async fn network_access_is_off_until_it_is_switched_on() {
    let s = srv().await;
    let port: u64 = s.addr.rsplit(':').next().unwrap().parse().unwrap();
    let lan = lan_url(&s);

    let (status, info) = s.get("/api/server").await;
    assert_eq!(status, 200);
    assert_eq!(
        info,
        json!({"lan": false, "port": port, "local_url": format!("http://127.0.0.1:{port}"), "lan_urls": []})
    );
    assert_eq!(
        reachable(&lan, Some("secret")).await,
        None,
        "nothing listens on the network yet"
    );

    let (status, on) = s.put("/api/server", json!({"lan": true})).await;
    assert_eq!(status, 200);
    assert_eq!(on["lan"], true);
    assert_eq!(on["lan_urls"], json!([lan]));
    assert!(
        !on.to_string().contains("secret"),
        "addresses never carry the token"
    );

    assert_eq!(reachable(&lan, Some("secret")).await, Some(200));
    assert_eq!(
        reachable(&lan, None).await,
        Some(401),
        "the token is still needed"
    );
    assert_eq!(
        reachable(&s.base, Some("secret")).await,
        Some(200),
        "the local address keeps working"
    );
    let page = reqwest::get(format!("{lan}/")).await.unwrap();
    assert_eq!(page.text().await.unwrap(), "<html>aic ui</html>");
    assert_eq!(s.get("/api/server").await.1, on);

    let saved: Value = serde_json::from_str(
        &std::fs::read_to_string(s.dir.path().join("home").join("server-settings.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(saved["lan"], true);

    assert_eq!(
        s.put("/api/server", json!({"lan": true})).await.1,
        on,
        "switching on twice changes nothing"
    );

    let (status, off) = s.put("/api/server", json!({"lan": false})).await;
    assert_eq!((status, off["lan"].as_bool()), (200, Some(false)));
    assert_eq!(off["lan_urls"], json!([]));
    assert_eq!(
        reachable(&lan, Some("secret")).await,
        None,
        "the network listener is closed"
    );
    assert_eq!(reachable(&s.base, Some("secret")).await, Some(200));

    assert_eq!(s.put("/api/server", json!({})).await.0, 400);
    assert_eq!(s.put("/api/server", json!({"lan": "yes"})).await.0, 400);
}

#[tokio::test]
async fn the_saved_choice_is_used_at_the_next_start_unless_an_option_says_otherwise() {
    let dir = TempDir::new().unwrap();
    let root = dir.path().join("home");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("server-settings.json"), r#"{"lan": true}"#).unwrap();

    let start = |lan: Option<bool>| {
        let store = Arc::new(Store::new(&root));
        let runtime = Runtime::new(store, RuntimeOptions::with_pi(vec![fake_pi()]));
        serve(
            runtime,
            ServeOptions {
                addr: "127.0.0.1:0".parse().unwrap(),
                token: Some("secret".into()),
                ui_dir: None,
                info_dir: None,
                lan,
                lan_addrs: Some(vec!["127.0.0.2".parse().unwrap()]),
            },
        )
    };

    let remembered = start(None).await.expect("server starts");
    let url = format!("http://127.0.0.2:{}", remembered.addr.port());
    assert_eq!(
        reachable(&url, Some("secret")).await,
        Some(200),
        "the saved choice is on"
    );
    remembered.shutdown().await;

    let overridden = start(Some(false)).await.expect("server starts");
    let url = format!("http://127.0.0.2:{}", overridden.addr.port());
    assert_eq!(
        reachable(&url, Some("secret")).await,
        None,
        "the option wins"
    );
    let saved: Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("server-settings.json")).unwrap())
            .unwrap();
    assert_eq!(saved["lan"], false, "and is saved for next time");
    overridden.shutdown().await;
}

#[tokio::test]
async fn shutting_down_closes_the_network_listener_too() {
    let s = srv().await;
    let lan = lan_url(&s);
    assert_eq!(s.put("/api/server", json!({"lan": true})).await.0, 200);
    assert_eq!(reachable(&lan, Some("secret")).await, Some(200));
    let base = s.base.clone();
    s._handle.shutdown().await;
    assert_eq!(reachable(&lan, Some("secret")).await, None);
    assert_eq!(reachable(&base, Some("secret")).await, None);
}

#[tokio::test]
async fn devices_can_be_added_checked_used_and_removed() {
    let s = srv().await;
    s.demo(false).await;
    let devices = "/api/projects/demo/devices";

    let (status, project) = s
        .put(
            &format!("{devices}/build-box"),
            json!({"host": "dev@build-box", "os": "linux"}),
        )
        .await;
    assert_eq!(status, 200);
    assert_eq!(
        project["devices"],
        json!([{"id": "build-box", "host": "dev@build-box", "os": "linux", "engine_command": null}])
    );
    let (status, project) = s
        .put(
            &format!("{devices}/build-box"),
            json!({"host": "other", "os": "windows", "engine_command": ["cmd", "/c", "pi"]}),
        )
        .await;
    assert_eq!(status, 200);
    assert_eq!(
        project["devices"].as_array().unwrap().len(),
        1,
        "the same ID replaces"
    );
    assert_eq!(
        project["devices"][0]["engine_command"],
        json!(["cmd", "/c", "pi"])
    );

    for (id, body) in [
        ("local", json!({"host": "x", "os": "linux"})),
        ("has%20space", json!({"host": "x", "os": "linux"})),
        ("ok", json!({"host": "", "os": "linux"})),
        ("ok", json!({"host": "-oProxyCommand=evil", "os": "linux"})),
        ("ok", json!({"host": "x", "os": "plan9"})),
        ("ok", json!({"os": "linux"})),
    ] {
        assert_eq!(
            s.put(&format!("{devices}/{id}"), body.clone()).await.0,
            400,
            "{id} {body}"
        );
    }

    let (status, check) = s
        .call(Method::POST, &format!("{devices}/local/check"), None)
        .await;
    assert_eq!(status, 200);
    assert_eq!(check["ok"], true);
    assert!(check["engine"].as_str().unwrap().starts_with("fake-pi "));
    assert_eq!(
        s.call(Method::POST, &format!("{devices}/ghost/check"), None)
            .await
            .0,
        404
    );

    let card = "/api/projects/demo/cards/main";
    assert_eq!(s.patch(card, json!({"device": "ghost"})).await.0, 404);
    assert_eq!(
        s.post(
            "/api/projects/demo/cards",
            json!({"name": "X", "device": "ghost"})
        )
        .await
        .0,
        404
    );
    assert_eq!(s.post(&format!("{card}/start"), json!({})).await.0, 200);
    let (status, moved) = s.patch(card, json!({"device": "build-box"})).await;
    assert_eq!((status, moved["device"].as_str()), (200, Some("build-box")));
    assert_eq!(
        s.get(&format!("{card}/status")).await.1["state"],
        "stopped",
        "moving a card stops its agent"
    );

    let (status, body) = s
        .call(Method::DELETE, &format!("{devices}/build-box"), None)
        .await;
    assert_eq!(status, 409, "a card is set to it");
    assert!(body["error"].is_string());
    assert_eq!(s.patch(card, json!({"device": "local"})).await.0, 200);
    assert_eq!(
        s.call(Method::DELETE, &format!("{devices}/build-box"), None)
            .await
            .0,
        204
    );
    assert_eq!(
        s.call(Method::DELETE, &format!("{devices}/build-box"), None)
            .await
            .0,
        404
    );
    assert_eq!(
        s.get("/api/projects/demo").await.1["project"]["devices"],
        json!([])
    );
}

fn log_lines(path: &Path) -> Vec<Value> {
    std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .lines()
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("not JSON ({e}): {l}")))
        .collect()
}

/// Every file under `dir`, with its text.
fn files_under(dir: &Path) -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(files_under(&path));
        } else {
            let text = std::fs::read_to_string(&path).unwrap();
            out.push((path, text));
        }
    }
    out
}

fn logged_request<'a>(all: &'a [Value], method: &str, path: &str, status: u64) -> &'a Value {
    all.iter()
        .find(|l| {
            l["event"] == "http.request"
                && l["data"]["method"] == method
                && l["data"]["path"] == path
                && l["data"]["status"] == status
        })
        .unwrap_or_else(|| panic!("no http.request for {method} {path} {status}"))
}

#[tokio::test]
async fn debug_mode_logs_requests_and_never_the_token() {
    let logs = TempDir::new().unwrap();
    let debug = DebugLog::start(logs.path(), false).unwrap();
    let run = debug.run_dir().unwrap();
    let s = srv_with(move |options| options.debug = debug).await;
    s.demo(false).await;

    assert_eq!(s.post("/api/projects", json!({})).await.0, 400);
    assert_eq!(s.get("/api/projects/ghost").await.0, 404);
    let by_query = s
        .client
        .get(format!("{}/api/projects?token=secret", s.base))
        .send()
        .await
        .unwrap();
    assert_eq!(by_query.status().as_u16(), 200);
    assert_eq!(
        s.client
            .get(format!("{}/", s.base))
            .send()
            .await
            .unwrap()
            .status()
            .as_u16(),
        200
    );
    assert_eq!(
        s.client
            .get(format!("{}/api/projects", s.base))
            .send()
            .await
            .unwrap()
            .status()
            .as_u16(),
        401
    );
    let card = "/api/projects/demo/cards/main";
    assert_eq!(
        s.post(
            &format!("{card}/message"),
            json!({"text": "my token is secret"})
        )
        .await
        .0,
        202
    );
    s.until("the reply", &format!("{card}/status"), |v| {
        v["state"] == "idle" && v["last_reply"] == "my token is secret"
    })
    .await;

    let all = log_lines(&run.join("all.jsonl"));
    let start = all
        .iter()
        .find(|l| l["event"] == "server.start")
        .expect("server.start is logged");
    assert_eq!(start["data"]["addr"], s.addr.as_str());
    assert_eq!(start["data"]["lan"], false);

    let request =
        |method: &str, path: &str, status: u64| logged_request(&all, method, path, status);
    let created = request("POST", "/api/projects", 200);
    assert_eq!(created["level"], "info");
    assert!(created["data"]["ms"].is_u64());
    let bad = request("POST", "/api/projects", 400);
    assert_eq!(bad["level"], "warn");
    assert!(
        !bad["data"]["error"].as_str().unwrap().is_empty(),
        "the error text the caller got"
    );
    assert_eq!(request("GET", "/api/projects/ghost", 404)["level"], "warn");
    assert_eq!(
        request("GET", "/api/projects", 200)["level"],
        "debug",
        "the address is logged without what follows the question mark"
    );
    assert_eq!(request("GET", "/api/projects", 401)["level"], "warn");
    let patched = request("PATCH", card, 200);
    assert_eq!(
        (patched["project"].as_str(), patched["card"].as_str()),
        (Some("demo"), Some("main"))
    );
    assert_eq!(
        request("GET", "/api/projects/ghost", 404)["project"],
        "ghost"
    );
    assert!(
        !all.iter()
            .any(|l| l["event"] == "http.request" && l["data"]["path"] == "/"),
        "the page's own files are not logged"
    );

    let errors = log_lines(&run.join("errors.jsonl"));
    assert!(errors.contains(bad) && errors.contains(request("GET", "/api/projects/ghost", 404)));
    assert!(errors
        .iter()
        .all(|l| l["level"] == "warn" || l["level"] == "error"));

    let files = files_under(logs.path());
    assert!(
        files.len() >= 5,
        "README, all, errors, latest and an engine file: {:?}",
        files.iter().map(|f| &f.0).collect::<Vec<_>>()
    );
    for (path, text) in &files {
        assert!(
            !text.contains("secret"),
            "the token is in {}",
            path.display()
        );
    }
    let engine = std::fs::read_to_string(run.join("engine").join("demo.main.jsonl")).unwrap();
    assert!(engine.contains("my token is <hidden>"));
}

#[tokio::test]
async fn the_program_writes_a_debug_log_when_asked() {
    use std::io::{BufRead, BufReader, Read};
    use std::process::Stdio;

    let dir = TempDir::new().unwrap();
    let logs = dir.path().join("logs");
    let mut child = Command::new(env!("CARGO_BIN_EXE_aic-server"))
        .args(["--port", "0", "--root"])
        .arg(dir.path().join("home"))
        .arg("--debug-dir")
        .arg(&logs)
        .args(["--engine-command", &fake_pi()])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let first = tokio::task::spawn_blocking(move || {
        let mut line = String::new();
        BufReader::new(stdout).read_line(&mut line).unwrap();
        line
    })
    .await
    .unwrap();
    let address = first.trim().to_string();
    let (base, token) = address
        .split_once("/?token=")
        .unwrap_or_else(|| panic!("no address printed: {address:?}"));

    let answer = reqwest::Client::new()
        .get(format!("{base}/api/projects"))
        .bearer_auth(token)
        .send()
        .await
        .unwrap();
    assert_eq!(answer.status().as_u16(), 200);
    child.kill().unwrap();
    let mut stderr = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .unwrap();
    let _ = child.wait();

    let latest = std::fs::read_to_string(logs.join("latest.txt"))
        .unwrap()
        .trim()
        .to_string();
    let run = logs.join(&latest);
    assert!(run.join("README.md").is_file());
    let all = log_lines(&run.join("all.jsonl"));
    assert!(all.iter().any(|l| l["event"] == "server.start"));
    assert!(all.iter().any(|l| l["event"] == "http.request"
        && l["data"]["path"] == "/api/projects"
        && l["data"]["status"] == 200));
    assert!(
        stderr.contains(&latest),
        "the program says where the log is: {stderr}"
    );
    assert!(
        stderr.contains("server.start"),
        "entries are repeated on the console: {stderr}"
    );
    assert_eq!(token.len(), 64);
    for (path, text) in files_under(&logs) {
        assert!(!text.contains(token), "the token is in {}", path.display());
    }
    assert!(
        !stderr.contains(token),
        "the token is not in the console log either"
    );
}

#[tokio::test]
async fn a_failed_model_call_shows_in_the_status_and_the_events() {
    let s = srv().await;
    s.demo(false).await;
    let card = "/api/projects/demo/cards/main";
    assert_eq!(
        s.get(&format!("{card}/status")).await.1["last_error"],
        Value::Null
    );
    assert_eq!(
        s.patch(card, json!({"model": "scenario:error"})).await.0,
        200
    );
    assert_eq!(
        s.post(&format!("{card}/message"), json!({"text": "hi"}))
            .await
            .0,
        202
    );
    let status = s
        .until("the failure", &format!("{card}/status"), |v| {
            v["state"] == "idle" && v["last_error"].is_string()
        })
        .await;
    assert!(status["last_error"].as_str().unwrap().starts_with("404"));
    let detail = s.get("/api/projects/demo").await.1;
    assert_eq!(detail["status"]["main"]["last_error"], status["last_error"]);
    let events = s.get(&format!("{card}/events?since=0")).await.1;
    assert!(
        events
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["event"]["type"] == "model_error"
                && e["event"]["text"] == status["last_error"])
    );
}

#[test]
fn the_default_port_is_8790() {
    let dir = TempDir::new().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_aic-server"))
        .arg("--root")
        .arg(dir.path())
        .args(["--engine-command", &fake_pi()])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    std::io::BufRead::read_line(
        &mut std::io::BufReader::new(child.stdout.take().unwrap()),
        &mut line,
    )
    .unwrap();
    let _ = child.kill();
    let out = child.wait_with_output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    if line.is_empty() {
        assert!(
            stderr.contains("8790"),
            "when the port is taken, the message names it: {stderr}"
        );
    } else {
        assert!(
            line.starts_with("http://127.0.0.1:8790/?token="),
            "got {line}"
        );
    }
}

#[tokio::test]
async fn approvals_memory_and_resources_over_http() {
    let s = srv().await;
    s.demo(false).await;

    // Approvals list, mode switching, and 404 on unknown decision ID.
    let (status, body) = s.get("/api/approvals").await;
    assert_eq!(status, 200);
    assert_eq!(body["mode"], "auto");
    assert_eq!(body["items"], json!([]));

    let (status, body) = s
        .put("/api/settings/approval-mode", json!({"mode": "manual"}))
        .await;
    assert_eq!(status, 200);
    assert_eq!(body["mode"], "manual");
    let (status, body) = s.get("/api/settings/approval-mode").await;
    assert_eq!(status, 200);
    assert_eq!(body["mode"], "manual");

    let (status, _) = s
        .post("/api/approvals/999/decide", json!({"decision": "allow"}))
        .await;
    assert_eq!(status, 404);

    // Shared project memory read, empty rejection, and promote append.
    let (status, body) = s.get("/api/projects/demo/memory").await;
    assert_eq!(status, 200);
    assert_eq!(body["text"], "");

    let (status, _) = s
        .post("/api/projects/demo/memory/promote", json!({"text": "   "}))
        .await;
    assert_eq!(status, 400);

    let (status, body) = s
        .post(
            "/api/projects/demo/memory/promote",
            json!({"text": "Always run contract tests", "source_card": "main"}),
        )
        .await;
    assert_eq!(status, 200);
    assert!(body["text"]
        .as_str()
        .unwrap()
        .contains("Always run contract tests"));
    let (status, body) = s.get("/api/projects/demo/memory").await;
    assert_eq!(status, 200);
    assert!(body["text"].as_str().unwrap().contains("From `main`"));

    // Safe media resource streaming and path-traversal rejection.
    let work_dir = s
        .dir
        .path()
        .join("home")
        .join("projects")
        .join("demo")
        .join("work");
    std::fs::create_dir_all(&work_dir).unwrap();
    std::fs::write(work_dir.join("sample.png"), [137u8, 80, 78, 71]).unwrap();

    let resp = s
        .client
        .get(format!("{}/api/projects/demo/resources/sample.png", s.base))
        .bearer_auth(&s._handle.token)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status().as_u16(), 200);
    assert_eq!(
        resp.headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok()),
        Some("image/png")
    );
    assert_eq!(resp.bytes().await.unwrap().as_ref(), &[137u8, 80, 78, 71]);

    let (status, _) = s
        .get("/api/projects/demo/resources/..%2F..%2Fsecret.txt")
        .await;
    assert_eq!(status, 400);
}

#[tokio::test]
async fn card_position_and_clone_template_over_http() {
    let s = srv().await;
    s.demo(false).await;

    // Save canvas position on main card.
    let (status, card) = s
        .put(
            "/api/projects/demo/cards/main/position",
            json!({"x": 120.5, "y": 240.0}),
        )
        .await;
    assert_eq!(status, 200);
    assert_eq!(card["position"], json!({"x": 120.5, "y": 240.0}));

    // Write prompt and notes; cloning must keep prompt & position but drop notes.
    assert_eq!(
        s.put(
            "/api/projects/demo/cards/main/files/prompt",
            json!({"text": "You are the Grid lead."}),
        )
        .await
        .0,
        200
    );
    s.store
        .write_card_file("demo", "main", aic_store::CardFile::Notes, "old chat notes")
        .unwrap();

    let (status, cloned) = s
        .post("/api/projects/demo/clone-template", json!({"name": "Demo Copy"}))
        .await;
    assert_eq!(status, 200);
    assert_eq!(cloned["id"], "demo-copy");
    assert_eq!(
        cloned["cards"][0]["position"],
        json!({"x": 120.5, "y": 240.0})
    );
    assert_eq!(
        s.get("/api/projects/demo-copy/cards/main/files/prompt")
            .await
            .1,
        json!({"text": "You are the Grid lead."})
    );
    assert_eq!(
        s.get("/api/projects/demo-copy/cards/main/files/notes")
            .await
            .1,
        json!({"text": ""})
    );
}

#[tokio::test]
async fn media_listing_streaming_and_card_attachments_over_http() {
    let s = srv().await;
    s.demo(false).await;

    let work_dir = s
        .dir
        .path()
        .join("home")
        .join("projects")
        .join("demo")
        .join("work");
    std::fs::create_dir_all(&work_dir).unwrap();
    std::fs::write(work_dir.join("photo.png"), [137u8, 80, 78, 71]).unwrap();
    std::fs::write(work_dir.join("report.pdf"), b"%PDF-1.4").unwrap();
    std::fs::write(work_dir.join("page.html"), b"<h1>Hi</h1>").unwrap();
    std::fs::write(work_dir.join("notes.txt"), b"hello text").unwrap();
    std::fs::write(work_dir.join("ignore.bin"), b"not media").unwrap();

    // List media filters to images, audio, video, PDFs, HTML and text files.
    let (status, listing) = s.get("/api/projects/demo/media").await;
    assert_eq!(status, 200);
    let items = listing["items"].as_array().unwrap();
    assert_eq!(items.len(), 4);
    assert_eq!(items[0]["name"], "notes.txt");
    assert_eq!(items[0]["kind"], "text");
    assert_eq!(items[1]["name"], "page.html");
    assert_eq!(items[1]["kind"], "html");
    assert_eq!(items[2]["name"], "photo.png");
    assert_eq!(items[2]["kind"], "image");
    assert_eq!(items[3]["name"], "report.pdf");
    assert_eq!(items[3]["kind"], "pdf");

    // Stream valid media file and reject unsupported file type.
    let photo_path = items[2]["path"].as_str().unwrap();
    let resp = s
        .client
        .get(format!("{}/api/projects/demo/media/file", s.base))
        .bearer_auth(&s._handle.token)
        .query(&[("path", photo_path)])
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status().as_u16(), 200);
    assert_eq!(
        resp.headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok()),
        Some("image/png")
    );
    assert_eq!(resp.bytes().await.unwrap().as_ref(), &[137u8, 80, 78, 71]);

    let resp = s
        .client
        .get(format!("{}/api/projects/demo/media/file", s.base))
        .bearer_auth(&s._handle.token)
        .query(&[("path", work_dir.join("ignore.bin").to_string_lossy().as_ref())])
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status().as_u16(), 400);

    // Add and remove a media HTML file via the API.
    let (status, created) = s
        .post(
            "/api/projects/demo/media/file",
            json!({"name": "demo.html", "content": "<p>ok</p>"}),
        )
        .await;
    assert_eq!(status, 200);
    let created_path = created["path"].as_str().unwrap();
    let del_resp = s
        .client
        .delete(format!("{}/api/projects/demo/media/file", s.base))
        .bearer_auth(&s._handle.token)
        .query(&[("path", created_path)])
        .send()
        .await
        .unwrap();
    assert_eq!(del_resp.status().as_u16(), 204);

    // Upload attachment (base64 of "a,b\n1,2").
    let (status, att) = s
        .post(
            "/api/projects/demo/cards/main/attachments",
            json!({"name": "data.csv", "content_base64": "YSxiCjEsMg=="}),
        )
        .await;
    assert_eq!(status, 200);
    assert_eq!(att["name"], "data.csv");
    assert_eq!(att["mime"], "text/csv; charset=utf-8");
    assert_eq!(att["size_bytes"], 7);
    let saved_path = PathBuf::from(att["path"].as_str().unwrap());
    assert_eq!(std::fs::read_to_string(saved_path).unwrap(), "a,b\n1,2");

    // Reject traversal filenames.
    let (status, _) = s
        .post(
            "/api/projects/demo/cards/main/attachments",
            json!({"name": "..", "content_base64": "YQ=="}),
        )
        .await;
    assert_eq!(status, 400);

    // Server-persisted media_dir is used as default by GET /media.
    let alt_dir = s.dir.path().join("alt_media");
    std::fs::create_dir_all(&alt_dir).unwrap();
    std::fs::write(alt_dir.join("clip.mp4"), b"fake").unwrap();
    let (status, body) = s
        .put(
            "/api/projects/demo/media-dir",
            json!({"dir": alt_dir.to_string_lossy()}),
        )
        .await;
    assert_eq!(status, 200);
    assert_eq!(body["dir"], alt_dir.to_string_lossy().as_ref());
    let (status, listing) = s.get("/api/projects/demo/media").await;
    assert_eq!(status, 200);
    assert_eq!(listing["items"].as_array().unwrap().len(), 1);
    assert_eq!(listing["items"][0]["name"], "clip.mp4");

    // Media file outside allowed project folders is rejected with 400.
    let outside = s.dir.path().join("outside.png");
    std::fs::write(&outside, [137u8, 80, 78, 71]).unwrap();
    let resp = s
        .client
        .get(format!("{}/api/projects/demo/media/file", s.base))
        .bearer_auth(&s._handle.token)
        .query(&[("path", outside.to_string_lossy().as_ref())])
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status().as_u16(), 400);
}

#[tokio::test]
async fn project_chats_over_http() {
    let s = srv().await;
    s.demo(false).await;

    let (status, list) = s.get("/api/projects/demo/chats").await;
    assert_eq!(status, 200);
    assert_eq!(list, json!([]));

    let (status, created) = s
        .post("/api/projects/demo/chats", json!({"title": "Ops"}))
        .await;
    assert_eq!(status, 200);
    let chat_id = created["id"].as_str().unwrap().to_string();
    assert_eq!(created["title"], "Ops");

    let (status, updated) = s
        .post(
            &format!("/api/projects/demo/chats/{chat_id}/messages"),
            json!({"text": "plan a bugfix workflow"}),
        )
        .await;
    assert_eq!(status, 200);
    assert_eq!(updated["messages"].as_array().unwrap().len(), 2);
    assert!(!updated["messages"][1]["text"]
        .as_str()
        .unwrap()
        .is_empty());

    let (status, second) = s
        .post(
            &format!("/api/projects/demo/chats/{chat_id}/messages"),
            json!({"text": "now create the helper card"}),
        )
        .await;
    assert_eq!(status, 200);
    assert_eq!(second["messages"].as_array().unwrap().len(), 4);

    let (status, renamed) = s
        .patch(
            &format!("/api/projects/demo/chats/{chat_id}"),
            json!({"title": "Project Ops", "model": "stub/model-1"}),
        )
        .await;
    assert_eq!(status, 200);
    assert_eq!(renamed["title"], "Project Ops");
    assert_eq!(renamed["model"], "stub/model-1");

    let (status, ctx) = s
        .get(&format!("/api/projects/demo/chats/{chat_id}/context"))
        .await;
    assert_eq!(status, 200);
    assert!(ctx["system_prompt"]
        .as_str()
        .unwrap()
        .contains("Never edit repository code"));
    assert_eq!(ctx["snapshot"]["project"], "demo");

    let status = s
        .client
        .delete(format!("{}/api/projects/demo/chats/{chat_id}", s.base))
        .bearer_auth(&s._handle.token)
        .send()
        .await
        .unwrap()
        .status()
        .as_u16();
    assert_eq!(status, 204);

    let (status, _) = s.get(&format!("/api/projects/demo/chats/{chat_id}")).await;
    assert_eq!(status, 404);
}
