use std::process::Command;
use std::sync::Arc;

use aic_server::{serve, Runtime, RuntimeOptions, ServeOptions, TaskRuntime};
use aic_store::{NewProject, Store};
use serde_json::Value;
use tempfile::TempDir;

struct Ctx {
    _dir: TempDir,
    url: String,
    _thread: std::thread::JoinHandle<()>,
}

struct Out {
    code: i32,
    stdout: String,
    stderr: String,
}

fn ctx() -> Ctx {
    let dir = TempDir::new().unwrap();
    let home = dir.path().join("home");
    let (tx, rx) = std::sync::mpsc::channel();
    let thread_home = home.clone();
    let thread = std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let store = Arc::new(Store::new(&thread_home));
        store
            .create_project(NewProject {
                name: "Demo".into(),
                ..NewProject::default()
            })
            .unwrap();
        let runtime = Runtime::new(store.clone(), RuntimeOptions::with_pi(Vec::new()));
        let _task_runtime = TaskRuntime::new(runtime.clone(), store);
        let handle = rt
            .block_on(serve(
                runtime,
                ServeOptions {
                    addr: "127.0.0.1:0".parse().unwrap(),
                    token: Some("secret".into()),
                    ui_dir: None,
                    info_dir: Some(thread_home),
                    lan: None,
                    lan_addrs: None,
                },
            ))
            .expect("server starts");
        tx.send(format!("http://{}", handle.addr)).unwrap();
        rt.block_on(std::future::pending::<()>());
    });
    Ctx {
        url: rx.recv().unwrap(),
        _dir: dir,
        _thread: thread,
    }
}

fn run(args: &[&str]) -> Out {
    let out = Command::new(env!("CARGO_BIN_EXE_aic"))
        .args(args)
        .env_remove("AIC_SERVER")
        .env_remove("AIC_TOKEN")
        .env_remove("AIC_HOME")
        .output()
        .expect("aic runs");
    Out {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

impl Ctx {
    fn aic(&self, args: &[&str]) -> Out {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_aic"));
        cmd.args(args)
            .env("AIC_SERVER", &self.url)
            .env("AIC_TOKEN", "secret")
            .env_remove("AIC_HOME");
        let out = cmd.output().expect("aic runs");
        Out {
            code: out.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        }
    }
}

fn json_out(out: &Out) -> Value {
    serde_json::from_str(&out.stdout).unwrap_or_else(|_| panic!("JSON stdout: {:?}", out.stdout))
}

#[test]
fn help_lists_task_family_and_usage_error_is_exit_two() {
    let out = run(&["--help"]);
    assert_eq!(out.code, 0);
    assert!(out.stdout.contains("aic task group"));
    assert!(out.stdout.contains("aic task question"));

    let usage = run(&["task", "add", "demo", "g", "title"]);
    assert_eq!(usage.code, 2);
    assert!(usage.stderr.contains("usage:"));
}

#[test]
fn group_add_list_and_task_ai_json() {
    let ctx = ctx();
    let group = ctx.aic(&[
        "task",
        "group",
        "add",
        "demo",
        "Login",
        "--archive-hours",
        "3",
        "--json",
    ]);
    assert_eq!(group.code, 0, "{}", group.stderr);
    let group_json = json_out(&group);
    assert_eq!(group_json["name"], "Login");
    assert_eq!(group_json["archive_after_hours"], 3);
    let group_id = group_json["id"].as_str().unwrap();

    let task = ctx.aic(&[
        "task",
        "add",
        "demo",
        group_id,
        "Design",
        "login",
        "--kind",
        "ai",
        "--target",
        "any",
        "--details",
        "Describe the flow",
        "--json",
    ]);
    assert_eq!(task.code, 0, "{}", task.stderr);
    let task_json = json_out(&task);
    assert_eq!(task_json["kind"], "ai");
    assert_eq!(task_json["source"], "cli");
    assert_eq!(task_json["title"], "Design login");

    let list = ctx.aic(&["task", "list", "demo", "--group", group_id, "--json"]);
    assert_eq!(list.code, 0, "{}", list.stderr);
    assert_eq!(json_out(&list)["tasks"].as_array().unwrap().len(), 1);
}

#[test]
fn command_mixed_forms_are_usage_and_command_source_is_cli() {
    let ctx = ctx();
    let group = ctx.aic(&["task", "group", "add", "demo", "Commands", "--json"]);
    assert_eq!(group.code, 0, "{}", group.stderr);
    let group_id = json_out(&group)["id"].as_str().unwrap().to_string();

    let mixed = ctx.aic(&[
        "task",
        "add",
        "demo",
        &group_id,
        "Run checks",
        "--kind",
        "command",
        "--command",
        "npm test",
        "--script",
        "release",
    ]);
    assert_eq!(mixed.code, 2);

    let command = ctx.aic(&[
        "task",
        "add",
        "demo",
        &group_id,
        "Run",
        "checks",
        "--kind",
        "command",
        "--command",
        "npm test",
        "--cwd",
        "scripts",
        "--timeout",
        "300",
        "--json",
    ]);
    assert_eq!(command.code, 0, "{}", command.stderr);
    let task = json_out(&command);
    assert_eq!(task["kind"], "command");
    assert_eq!(task["source"], "cli");
    assert_eq!(task["command"]["line"], "npm test");
    assert_eq!(task["command"]["working_dir"], "scripts");
    assert_eq!(task["command"]["timeout_seconds"], 300);
}
