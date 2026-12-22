use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Once};
use std::time::{Duration, Instant};

use aic_debug::DebugLog;
use aic_host::{Host, HostCommand, HostError, LocalHost};
use aic_server::{
    AssignmentStatus, CardState, DefaultHosts, HostProvider, Runtime, RuntimeError, RuntimeOptions,
};
use aic_store::{Card, CardFile, Device, Limits, NewCard, NewProject, Project, Store};
use serde_json::Value;
use tempfile::TempDir;

const WAIT: Duration = Duration::from_secs(20);

/// The fake Pi program built by the `aic-pi` package.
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

struct Env {
    _dir: TempDir,
    store: Arc<Store>,
    rt: Arc<Runtime>,
}

fn env_with(change: impl FnOnce(&mut RuntimeOptions)) -> Env {
    let dir = TempDir::new().unwrap();
    let store = Arc::new(Store::new(dir.path()));
    let mut options = RuntimeOptions::with_pi(vec![fake_pi()]);
    change(&mut options);
    let rt = Runtime::new(store.clone(), options);
    Env {
        _dir: dir,
        store,
        rt,
    }
}

fn env() -> Env {
    env_with(|_| {})
}

impl Env {
    /// A project "p" whose first card plays `scenario`.
    fn project(&self, scenario: &str) -> Project {
        let project = self
            .store
            .create_project(NewProject {
                name: "p".into(),
                ..NewProject::default()
            })
            .unwrap();
        self.set_scenario("main", scenario);
        project
    }

    fn set_scenario(&self, card: &str, scenario: &str) {
        let mut c = self.card(card);
        c.model = Some(format!("scenario:{scenario}"));
        self.store.update_card("p", c).unwrap();
    }

    fn card(&self, id: &str) -> Card {
        let project = self.store.load_project("p").unwrap();
        project
            .cards
            .into_iter()
            .find(|c| c.id == id)
            .expect("card exists")
    }

    fn worker(&self, name: &str, scenario: &str) -> Card {
        self.store
            .add_card(
                "p",
                NewCard {
                    name: name.into(),
                    model: Some(format!("scenario:{scenario}")),
                    parent: Some("main".into()),
                    created_by: "human".into(),
                    ..NewCard::default()
                },
            )
            .unwrap()
    }

    fn log(&self, card: &str) -> Vec<Value> {
        self.store
            .read_events("p", card, 0)
            .unwrap()
            .into_iter()
            .map(|e| e.event)
            .collect()
    }

    fn of_type(&self, card: &str, kind: &str) -> Vec<Value> {
        self.log(card)
            .into_iter()
            .filter(|e| e["type"] == kind)
            .collect()
    }

    fn texts(&self, card: &str, kind: &str) -> Vec<String> {
        self.of_type(card, kind)
            .iter()
            .map(|e| e["text"].as_str().unwrap_or("").to_string())
            .collect()
    }

    fn state(&self, card: &str) -> CardState {
        self.rt.status("p", card).unwrap().state
    }

    async fn until(&self, what: &str, done: impl Fn(&Env) -> bool) {
        let deadline = Instant::now() + WAIT;
        while !done(self) {
            assert!(Instant::now() < deadline, "timed out waiting for: {what}");
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }

    /// Waits until `card` has settled `n` runs and is idle again.
    async fn runs(&self, card: &str, n: usize) {
        self.until(&format!("{card} to settle {n} run(s)"), |e| {
            e.of_type(card, "run_settled").len() >= n && e.state(card) == CardState::Idle
        })
        .await;
    }
}

fn in_order(have: &[String], want: &[&str]) -> bool {
    let mut rest = have.iter();
    want.iter().all(|w| rest.any(|h| h == w))
}

fn types(events: &[Value]) -> Vec<String> {
    events
        .iter()
        .map(|e| e["type"].as_str().unwrap_or("").to_string())
        .collect()
}

const TWO_TASKS: &str = "Splitting the work.\n\n```aic-assign\nto: worker-a\ntask: task one\n```\n\n```aic-assign\nto: Worker B\ntask: task two\n```\n";

#[tokio::test]
async fn a_message_starts_a_stopped_card_and_the_run_is_logged() {
    let env = env();
    env.project("echo");
    assert_eq!(env.state("main"), CardState::Stopped);
    assert!(!env.rt.any_running("p"));
    let mut live = env.rt.subscribe();

    env.rt.send("p", "main", "hello there").await.unwrap();
    env.runs("main", 1).await;

    let status = env.rt.status("p", "main").unwrap();
    assert_eq!(status.state, CardState::Idle);
    assert_eq!(status.action, None);
    assert_eq!(status.last_reply.as_deref(), Some("hello there"));
    assert_eq!((status.input_tokens, status.output_tokens), (100, 5));
    assert!(status.running_tools.is_empty());
    assert_eq!(status.detail, None);
    assert!(env.rt.any_running("p"));

    let stored = env.store.read_events("p", "main", 0).unwrap();
    let seqs: Vec<u64> = stored.iter().map(|e| e.seq).collect();
    assert_eq!(seqs, (1..=stored.len() as u64).collect::<Vec<_>>());
    assert_eq!(status.last_seq, stored.len() as u64);

    let kinds = types(&env.log("main"));
    assert!(in_order(
        &kinds,
        &[
            "run_started",
            "user_message",
            "text_delta",
            "assistant_message",
            "usage",
            "run_settled"
        ]
    ));
    let states: Vec<String> = env
        .of_type("main", "state")
        .iter()
        .map(|e| e["state"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(states, ["idle", "running", "idle"]);

    let mut seen = Vec::new();
    while let Ok(envelope) = live.try_recv() {
        seen.push(envelope);
    }
    assert_eq!(
        seen.len(),
        stored.len(),
        "every logged event is also sent live"
    );
    for (envelope, event) in seen.iter().zip(&stored) {
        assert_eq!(
            (envelope.project.as_str(), envelope.card.as_str()),
            ("p", "main")
        );
        assert_eq!((envelope.seq, &envelope.event), (event.seq, &event.event));
    }
}

#[tokio::test]
async fn unknown_projects_and_cards_are_not_found() {
    let env = env();
    env.project("echo");
    assert!(matches!(
        env.rt.status("p", "nobody"),
        Err(RuntimeError::NotFound(_))
    ));
    assert!(matches!(
        env.rt.status("nope", "main"),
        Err(RuntimeError::NotFound(_))
    ));
    assert!(matches!(
        env.rt.send("p", "nobody", "x").await,
        Err(RuntimeError::NotFound(_))
    ));
    assert!(matches!(
        env.rt.start_card("nope", "main").await,
        Err(RuntimeError::NotFound(_))
    ));
    assert!(env.rt.assignments("nope").is_empty());
}

#[tokio::test]
async fn a_tool_call_is_logged_and_cleared() {
    let env = env();
    env.project("tool");
    env.rt.send("p", "main", "go").await.unwrap();
    env.runs("main", 1).await;

    let kinds = types(&env.log("main"));
    assert!(in_order(
        &kinds,
        &[
            "tool_started",
            "tool_output",
            "tool_finished",
            "assistant_message"
        ]
    ));
    let status = env.rt.status("p", "main").unwrap();
    assert!(status.running_tools.is_empty());
    assert_eq!(status.last_reply.as_deref(), Some("Done."));
}

#[tokio::test]
async fn abort_ends_the_run_and_keeps_the_agent() {
    let env = env();
    env.project("slow");
    env.rt.send("p", "main", "go").await.unwrap();
    env.until("the card to be replying", |e| {
        let s = e.rt.status("p", "main").unwrap();
        s.state == CardState::Running && s.action.as_deref() == Some("replying")
    })
    .await;

    env.rt.abort("p", "main").await.unwrap();
    env.runs("main", 1).await;
    assert_eq!(env.of_type("main", "run_settled")[0]["aborted"], true);
    assert!(env.rt.any_running("p"), "the agent process is still there");
}

#[tokio::test]
async fn stop_ends_the_agent_and_a_later_message_carries_on() {
    let env = env();
    env.project("echo");
    env.rt.send("p", "main", "one").await.unwrap();
    env.runs("main", 1).await;

    env.rt.stop_card("p", "main").await.unwrap();
    let stopped = env.rt.status("p", "main").unwrap();
    assert_eq!(
        (stopped.state, stopped.detail.clone()),
        (CardState::Stopped, None)
    );
    assert!(!env.rt.any_running("p"));
    let kinds = types(&env.log("main"));
    assert_eq!(&kinds[kinds.len() - 2..], ["exited", "state"]);
    env.rt.stop_card("p", "main").await.unwrap();

    env.rt.send("p", "main", "two").await.unwrap();
    env.runs("main", 2).await;
    let status = env.rt.status("p", "main").unwrap();
    assert!(status.last_seq > stopped.last_seq);
    assert_eq!(status.last_reply.as_deref(), Some("two"));
    assert_eq!(status.input_tokens, 200, "usage adds up across restarts");
}

#[tokio::test]
async fn a_crash_marks_the_card_failed_with_the_reason() {
    let env = env();
    env.project("crash");
    env.rt.send("p", "main", "go").await.unwrap();
    env.until("the card to fail", |e| e.state("main") == CardState::Failed)
        .await;
    let status = env.rt.status("p", "main").unwrap();
    assert!(status
        .detail
        .unwrap_or_default()
        .contains("simulated crash"));
    assert_eq!(status.action, None);
    assert!(!env.rt.any_running("p"));
}

#[tokio::test]
async fn the_running_limit_is_enforced() {
    let env = env();
    let mut project = env.project("echo");
    project = env.store.load_project(&project.id).unwrap();
    project.limits = Limits {
        max_cards: 8,
        max_running: 1,
    };
    env.store.save_project(&project).unwrap();
    env.store
        .add_card(
            "p",
            NewCard {
                name: "second".into(),
                created_by: "human".into(),
                ..NewCard::default()
            },
        )
        .unwrap();
    env.set_scenario("second", "echo");

    env.rt.start_card("p", "main").await.unwrap();
    env.rt.start_card("p", "main").await.unwrap();
    assert!(matches!(
        env.rt.start_card("p", "second").await,
        Err(RuntimeError::Limit(_))
    ));
    assert!(matches!(
        env.rt.send("p", "second", "x").await,
        Err(RuntimeError::Limit(_))
    ));

    env.rt.stop_card("p", "main").await.unwrap();
    env.rt.start_card("p", "second").await.unwrap();
    assert_eq!(env.state("second"), CardState::Idle);
}

#[tokio::test]
async fn the_plan_is_logged_when_it_changes_and_only_then() {
    let env = env();
    env.project("echo");
    env.store
        .write_card_file(
            "p",
            "main",
            CardFile::Plan,
            "- [x] read the code\n- [~] write tests\n- [ ] ship\n",
        )
        .unwrap();

    env.rt.send("p", "main", "one").await.unwrap();
    env.until("the first plan event", |e| {
        e.of_type("main", "plan").len() == 1
    })
    .await;
    let plan = &env.of_type("main", "plan")[0];
    assert_eq!(plan["items"].as_array().unwrap().len(), 3);
    assert_eq!(
        plan["items"][1],
        serde_json::json!({"text": "write tests", "state": "doing"})
    );
    assert!(plan["text"].as_str().unwrap().contains("ship"));

    env.runs("main", 1).await;
    env.rt.send("p", "main", "two").await.unwrap();
    env.runs("main", 2).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(
        env.of_type("main", "plan").len(),
        1,
        "an unchanged plan is not logged again"
    );

    env.store
        .write_card_file("p", "main", CardFile::Plan, "- [x] all done\n")
        .unwrap();
    env.rt.send("p", "main", "three").await.unwrap();
    env.until("the second plan event", |e| {
        e.of_type("main", "plan").len() == 2
    })
    .await;
}

#[tokio::test]
async fn the_system_prompt_has_the_cards_prompt_then_the_tools_rules() {
    let env = env();
    env.project("echo");
    env.worker("Worker A", "echo");
    env.store
        .write_card_file("p", "main", CardFile::Prompt, "You are the planner.")
        .unwrap();

    let lead = env.rt.system_prompt("p", "main").await.unwrap();
    assert!(lead.starts_with("You are the planner."));
    let plan_path = env.store.card_file_path("p", "main", CardFile::Plan);
    assert!(
        lead.contains(&plan_path.to_string_lossy().to_string()),
        "the rules name the plan file"
    );
    assert!(lead.contains("aic-assign") && lead.contains("Worker A"));
    assert!(!lead.contains("aic-new-card"));

    let worker = env.rt.system_prompt("p", "worker-a").await.unwrap();
    assert!(!worker.contains("aic-assign"));
    assert!(worker.contains("plan.md"));

    env.rt.start_card("p", "main").await.unwrap();
    let written =
        std::fs::read_to_string(env.store.card_dir("p", "main").join("system-prompt.md")).unwrap();
    assert_eq!(written, lead);
}

#[tokio::test]
async fn a_lead_hands_out_two_tasks_and_gets_both_reports() {
    let env = env();
    env.project("echo");
    env.worker("Worker A", "echo");
    env.worker("Worker B", "echo");

    env.rt.send("p", "main", TWO_TASKS).await.unwrap();
    env.until("both assignments to be reported", |e| {
        let all = e.rt.assignments("p");
        all.len() == 2 && all.iter().all(|a| a.status == AssignmentStatus::Reported)
    })
    .await;
    env.until("the lead to have read both reports", |e| {
        e.of_type("main", "assistant_message").len() == 3 && e.state("main") == CardState::Idle
    })
    .await;

    assert_eq!(env.texts("worker-a", "user_message"), ["task one"]);
    assert_eq!(env.texts("worker-b", "user_message"), ["task two"]);

    let to_lead = env.texts("main", "user_message");
    assert_eq!(to_lead.len(), 3);
    assert!(to_lead[1..]
        .iter()
        .any(|t| t.contains("Worker A") && t.contains("task one")));
    assert!(to_lead[1..]
        .iter()
        .any(|t| t.contains("Worker B") && t.contains("task two")));

    let all = env.rt.assignments("p");
    let mut pairs: Vec<(&str, &str, &str)> = all
        .iter()
        .map(|a| (a.lead.as_str(), a.worker.as_str(), a.task.as_str()))
        .collect();
    pairs.sort();
    assert_eq!(
        pairs,
        [
            ("main", "worker-a", "task one"),
            ("main", "worker-b", "task two")
        ]
    );
    assert!(all
        .iter()
        .all(|a| a.finished_ms.is_some() && a.project == "p"));

    let mut statuses: Vec<String> = env
        .of_type("main", "assignment")
        .iter()
        .map(|e| e["status"].as_str().unwrap().to_string())
        .collect();
    statuses.sort();
    assert_eq!(statuses, ["reported", "reported", "sent", "sent"]);
    assert_eq!(env.state("worker-a"), CardState::Idle);
}

#[tokio::test]
async fn an_unknown_worker_is_reported_back_to_the_lead() {
    let env = env();
    env.project("echo");
    env.worker("Worker A", "echo");
    env.rt
        .send("p", "main", "```aic-assign\nto: nobody-here\ntask: x\n```")
        .await
        .unwrap();
    env.until("the problem message", |e| {
        e.texts("main", "user_message").len() == 2
    })
    .await;
    assert!(env.texts("main", "user_message")[1].contains("nobody-here"));
    assert!(env.rt.assignments("p").is_empty());
    assert_eq!(env.state("worker-a"), CardState::Stopped);
}

#[tokio::test]
async fn blocks_in_a_workers_reply_do_nothing() {
    let env = env();
    env.project("echo");
    env.worker("Worker A", "echo");
    env.worker("Worker B", "echo");
    env.rt
        .send(
            "p",
            "worker-a",
            "```aic-assign\nto: worker-b\ntask: sneaky\n```",
        )
        .await
        .unwrap();
    env.runs("worker-a", 1).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(env.rt.assignments("p").is_empty());
    assert_eq!(env.state("worker-b"), CardState::Stopped);
    assert_eq!(env.texts("worker-a", "user_message").len(), 1);
}

#[tokio::test]
async fn a_lead_adds_a_card_only_when_that_is_switched_on() {
    let env = env();
    env.project("echo");
    let block = "```aic-new-card\nname: Tester\nmodel: scenario:echo\ntools: read, bash\nprompt: You test things.\n```";

    env.rt.send("p", "main", block).await.unwrap();
    env.until("the refusal", |e| {
        e.texts("main", "user_message").len() == 2
    })
    .await;
    assert_eq!(env.store.load_project("p").unwrap().cards.len(), 1);

    let mut project = env.store.load_project("p").unwrap();
    project.lead_can_add_cards = true;
    env.store.save_project(&project).unwrap();
    env.runs("main", 1).await;
    env.rt.send("p", "main", block).await.unwrap();
    env.until("the new card", |e| {
        e.store.load_project("p").unwrap().cards.len() == 2
    })
    .await;

    let tester = env.card("tester");
    assert_eq!(tester.name, "Tester");
    assert_eq!(tester.parent.as_deref(), Some("main"));
    assert_eq!(tester.created_by, "lead");
    assert_eq!(tester.model.as_deref(), Some("scenario:echo"));
    assert_eq!(
        tester.tools,
        Some(vec!["read".to_string(), "bash".to_string()])
    );
    assert_eq!(
        env.store
            .read_card_file("p", "tester", CardFile::Prompt)
            .unwrap(),
        "You test things."
    );
}

#[tokio::test]
async fn a_lead_cannot_assign_without_end() {
    let env = env_with(|options| options.max_chain = 1);
    env.project("echo");
    env.worker("Worker A", "echo");
    env.worker("Worker B", "echo");

    env.rt.send("p", "main", TWO_TASKS).await.unwrap();
    env.until("one report and one refusal", |e| {
        e.texts("main", "user_message").len() == 3
    })
    .await;
    assert_eq!(env.rt.assignments("p").len(), 1);
    assert_eq!(env.state("worker-b"), CardState::Stopped);

    env.runs("worker-a", 1).await;
    env.until("the lead to be idle", |e| {
        e.state("main") == CardState::Idle
    })
    .await;
    env.rt
        .send(
            "p",
            "main",
            "```aic-assign\nto: worker-b\ntask: after a human message\n```",
        )
        .await
        .unwrap();
    env.until("a second assignment", |e| e.rt.assignments("p").len() == 2)
        .await;
}

#[tokio::test]
async fn models_are_listed_and_the_choice_is_saved() {
    let env = env();
    env.project("basic");
    let mut card = env.card("main");
    card.model = None;
    env.store.update_card("p", card).unwrap();

    let models = env.rt.models("p", "main").await.unwrap();
    assert_eq!(
        models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
        ["fake-small", "fake-large"]
    );
    assert_eq!(
        env.state("main"),
        CardState::Idle,
        "listing models starts the card"
    );

    env.rt
        .set_model("p", "main", "fake", "fake-large")
        .await
        .unwrap();
    assert_eq!(env.card("main").model.as_deref(), Some("fake/fake-large"));

    assert!(matches!(
        env.rt.set_model("p", "main", "fake", "nope").await,
        Err(RuntimeError::Agent(_))
    ));
    assert_eq!(env.card("main").model.as_deref(), Some("fake/fake-large"));

    env.rt.stop_card("p", "main").await.unwrap();
    env.rt
        .set_model("p", "main", "fake", "fake-small")
        .await
        .unwrap();
    assert_eq!(env.card("main").model.as_deref(), Some("fake/fake-small"));
    assert_eq!(
        env.state("main"),
        CardState::Stopped,
        "a stopped card is not started to set a model"
    );
}

#[tokio::test]
async fn reasoning_effort_is_saved_sent_and_used_at_start() {
    let (_logs, env, run) = debug_env();
    env.project("echo");

    assert!(matches!(
        env.rt
            .set_thinking("p", "main", Some("extreme".into()))
            .await,
        Err(RuntimeError::Invalid(_))
    ));
    assert!(matches!(
        env.rt
            .set_thinking("p", "nobody", Some("high".into()))
            .await,
        Err(RuntimeError::NotFound(_))
    ));
    assert_eq!(env.card("main").thinking, None);

    env.rt
        .set_thinking("p", "main", Some("high".into()))
        .await
        .unwrap();
    assert_eq!(env.card("main").thinking.as_deref(), Some("high"));
    assert_eq!(
        env.state("main"),
        CardState::Stopped,
        "a stopped card is not started to set reasoning effort"
    );
    assert!(matches!(
        env.rt
            .set_thinking("p", "main", Some("maximal".into()))
            .await,
        Err(RuntimeError::Invalid(_))
    ));
    assert_eq!(env.card("main").thinking.as_deref(), Some("high"));

    env.rt.start_card("p", "main").await.unwrap();
    let all = log_lines(&run.join("all.jsonl"));
    let starts = named(&all, "card.start");
    let start = starts.last().unwrap();
    assert_eq!(start["data"]["thinking"], "high");
    let launches = named(&all, "engine.launch");
    let launch = launches.last().unwrap();
    let args: Vec<&str> = launch["data"]["args"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(
        args.windows(2).any(|pair| pair == ["--thinking", "high"]),
        "the launch carries the saved level: {args:?}"
    );

    env.rt
        .set_thinking("p", "main", Some("low".into()))
        .await
        .unwrap();
    assert_eq!(env.card("main").thinking.as_deref(), Some("low"));
    let engine = log_lines(&run.join("engine").join("p.main.jsonl"));
    assert!(
        engine.iter().any(|line| {
            line["dir"] == "to"
                && line["record"]["type"] == "set_thinking_level"
                && line["record"]["level"] == "low"
        }),
        "the live agent receives the new level: {engine:?}"
    );
    env.rt.stop_card("p", "main").await.unwrap();
}

#[tokio::test]
async fn clearing_reasoning_effort_restarts_an_idle_agent_and_waits_for_a_running_one() {
    let env = env();
    env.project("slow");
    env.rt
        .set_thinking("p", "main", Some("high".into()))
        .await
        .unwrap();
    env.rt.start_card("p", "main").await.unwrap();
    assert_eq!(env.state("main"), CardState::Idle);

    env.rt.set_thinking("p", "main", None).await.unwrap();
    assert_eq!(env.card("main").thinking, None);
    env.until("the idle agent to restart", |e| {
        e.of_type("main", "exited").len() == 1 && e.state("main") == CardState::Idle
    })
    .await;

    env.rt
        .set_thinking("p", "main", Some("high".into()))
        .await
        .unwrap();
    env.rt.send("p", "main", "go").await.unwrap();
    env.until("the run to start", |e| {
        e.state("main") == CardState::Running
    })
    .await;
    env.rt.set_thinking("p", "main", None).await.unwrap();
    assert_eq!(env.card("main").thinking, None);
    assert_eq!(
        env.state("main"),
        CardState::Running,
        "the run is not interrupted"
    );
    assert_eq!(
        env.of_type("main", "exited").len(),
        1,
        "no restart while the run is in progress"
    );

    env.rt.abort("p", "main").await.unwrap();
    env.until("the restart after the run settles", |e| {
        e.of_type("main", "exited").len() == 2 && e.state("main") == CardState::Idle
    })
    .await;
    env.rt.stop_card("p", "main").await.unwrap();
}

#[tokio::test]
async fn changing_the_prompt_restarts_a_running_agent() {
    let env = env();
    env.project("echo");

    env.rt
        .set_prompt("p", "main", "First rules.")
        .await
        .unwrap();
    assert_eq!(
        env.state("main"),
        CardState::Stopped,
        "a stopped card stays stopped"
    );
    assert_eq!(
        env.rt
            .card_file("p", "main", CardFile::Prompt)
            .await
            .unwrap(),
        "First rules."
    );

    env.rt.start_card("p", "main").await.unwrap();
    env.rt
        .set_prompt("p", "main", "Second rules.")
        .await
        .unwrap();
    env.until("the restart", |e| {
        e.of_type("main", "exited").len() == 1 && e.state("main") == CardState::Idle
    })
    .await;
    let written =
        std::fs::read_to_string(env.store.card_dir("p", "main").join("system-prompt.md")).unwrap();
    assert!(written.starts_with("Second rules."));
}

#[tokio::test]
async fn a_prompt_changed_during_a_run_takes_effect_after_it() {
    let env = env();
    env.project("slow");
    env.rt.send("p", "main", "go").await.unwrap();
    env.until("the run to start", |e| {
        e.state("main") == CardState::Running
    })
    .await;

    env.rt
        .set_prompt("p", "main", "Later rules.")
        .await
        .unwrap();
    assert_eq!(
        env.state("main"),
        CardState::Running,
        "the run is not interrupted"
    );
    assert!(env.of_type("main", "exited").is_empty());

    env.rt.abort("p", "main").await.unwrap();
    env.until("the restart after the run", |e| {
        e.of_type("main", "exited").len() == 1 && e.state("main") == CardState::Idle
    })
    .await;
}

#[tokio::test]
async fn shutdown_stops_every_card() {
    let env = env();
    env.project("echo");
    env.worker("Worker A", "echo");
    env.rt.start_card("p", "main").await.unwrap();
    env.rt.start_card("p", "worker-a").await.unwrap();
    env.rt.shutdown().await;
    assert_eq!(env.state("main"), CardState::Stopped);
    assert_eq!(env.state("worker-a"), CardState::Stopped);
}

#[tokio::test]
async fn reset_project_status_and_chats() {
    let env = env();
    let project = env.project("echo");
    env.rt.send(&project.id, "main", "hello world").await.unwrap();
    env.runs("main", 1).await;
    assert!(env.rt.status(&project.id, "main").unwrap().last_reply.is_some());

    let cleared = env.rt.reset_project_status(&project.id).await.unwrap();
    assert_eq!(cleared, vec!["main".to_string()]);
    let status = env.rt.status(&project.id, "main").unwrap();
    assert_eq!(status.last_reply, None);
    assert_eq!(status.last_error, None);
    assert_eq!(status.detail, None);

    let reset = env.rt.reset_project_chats(&project.id).await.unwrap();
    assert_eq!(reset, vec!["main".to_string()]);
    assert!(!env.of_type("main", "session_reset").is_empty());
}

/// Stands in for another device: commands still run here, but its files live under `root`.
struct StandIn {
    root: PathBuf,
}

#[async_trait::async_trait]
impl Host for StandIn {
    fn label(&self) -> String {
        "box".to_string()
    }
    fn wrap(&self, cmd: HostCommand) -> Result<HostCommand, HostError> {
        Ok(HostCommand {
            cwd: None,
            env: Vec::new(),
            ..cmd
        })
    }
    fn join(&self, base: &str, parts: &[&str]) -> String {
        LocalHost.join(base, parts)
    }
    async fn home(&self) -> Result<String, HostError> {
        Ok(self.root.to_string_lossy().into_owned())
    }
    async fn read_file(&self, path: &str) -> Result<Option<String>, HostError> {
        LocalHost.read_file(path).await
    }
    async fn write_file(&self, path: &str, text: &str) -> Result<(), HostError> {
        LocalHost.write_file(path, text).await
    }
    async fn list_dirs(&self, path: &str) -> Result<Vec<String>, HostError> {
        LocalHost.list_dirs(path).await
    }
    async fn ensure_dir(&self, path: &str) -> Result<(), HostError> {
        LocalHost.ensure_dir(path).await
    }
}

struct Hosts {
    root: PathBuf,
}

impl HostProvider for Hosts {
    fn host_for(&self, project: &Project, card: &Card) -> Result<Arc<dyn Host>, String> {
        if card.device == "box" {
            Ok(Arc::new(StandIn {
                root: self.root.clone(),
            }))
        } else {
            DefaultHosts.host_for(project, card)
        }
    }
}

#[tokio::test]
async fn a_card_on_another_device_uses_that_devices_files_and_command() {
    let remote = TempDir::new().unwrap();
    let root = remote.path().to_path_buf();
    let env = env_with(|options| options.hosts = Arc::new(Hosts { root: root.clone() }));
    let mut project = env.project("echo");
    project = env.store.load_project(&project.id).unwrap();
    project.devices.push(Device {
        id: "box".into(),
        host: "box".into(),
        os: "linux".into(),
        engine_command: None,
    });
    project.cards[0].device = "box".into();
    env.store.save_project(&project).unwrap();

    let card_dir = root
        .join(".aic")
        .join("projects")
        .join("p")
        .join("cards")
        .join("main");
    std::fs::create_dir_all(&card_dir).unwrap();
    std::fs::write(card_dir.join("plan.md"), "- [ ] remote step\n").unwrap();

    env.rt.send("p", "main", "over there").await.unwrap();
    env.runs("main", 1).await;
    assert_eq!(
        env.rt.status("p", "main").unwrap().last_reply.as_deref(),
        Some("over there")
    );

    assert!(
        card_dir.join("system-prompt.md").is_file(),
        "the prompt is written on the card's device"
    );
    assert!(!env
        .store
        .card_dir("p", "main")
        .join("system-prompt.md")
        .exists());
    let prompt = std::fs::read_to_string(card_dir.join("system-prompt.md")).unwrap();
    assert!(prompt.contains(&card_dir.join("plan.md").to_string_lossy().to_string()));

    env.until("the remote plan", |e| e.of_type("main", "plan").len() == 1)
        .await;
    assert_eq!(
        env.of_type("main", "plan")[0]["items"][0]["text"],
        "remote step"
    );
    assert_eq!(
        env.rt.card_file("p", "main", CardFile::Plan).await.unwrap(),
        "- [ ] remote step\n"
    );
    assert!(
        !env.log("main").is_empty(),
        "the event log stays on the core's device"
    );
}

#[tokio::test]
async fn a_device_that_is_not_in_the_project_is_not_found() {
    let env = env();
    let mut project = env.project("echo");
    project = env.store.load_project(&project.id).unwrap();
    project.cards[0].device = "ghost".into();
    env.store.save_project(&project).unwrap();
    assert!(matches!(
        env.rt.start_card("p", "main").await,
        Err(RuntimeError::NotFound(_))
    ));
}

/// An environment whose project "p" has its first card on the stand-in device "box".
fn remote_env(scenario: &str, change: impl FnOnce(&mut RuntimeOptions)) -> (TempDir, Env, PathBuf) {
    let remote = TempDir::new().unwrap();
    let root = remote.path().to_path_buf();
    let hosts_root = root.clone();
    let env = env_with(move |options| {
        options.hosts = Arc::new(Hosts { root: hosts_root });
        change(options);
    });
    let mut project = env.project(scenario);
    project = env.store.load_project(&project.id).unwrap();
    project.devices.push(Device {
        id: "box".into(),
        host: "box".into(),
        os: "linux".into(),
        engine_command: None,
    });
    project.cards[0].device = "box".into();
    env.store.save_project(&project).unwrap();
    let project_dir = root.join(".aic").join("projects").join("p");
    (remote, env, project_dir)
}

#[tokio::test]
async fn an_agent_on_another_device_is_restarted_after_it_drops() {
    let short = Duration::from_millis(50);
    let (_remote, env, _dir) = remote_env("crash", |options| {
        options.restart_delays = vec![short, short]
    });

    env.rt.send("p", "main", "one").await.unwrap();
    env.until("the first restart", |e| {
        e.of_type("main", "exited").len() == 1 && e.state("main") == CardState::Idle
    })
    .await;
    let notices = env.texts("main", "notice");
    assert!(
        notices
            .iter()
            .any(|t| t.contains("box") && t.contains("1 of 2")),
        "a notice says which device dropped and which try this is: {notices:?}"
    );
    assert!(env.rt.any_running("p"));

    env.rt.send("p", "main", "two").await.unwrap();
    env.until("the second restart", |e| {
        e.of_type("main", "exited").len() == 2 && e.state("main") == CardState::Idle
    })
    .await;

    env.rt.send("p", "main", "three").await.unwrap();
    env.until("giving up", |e| e.state("main") == CardState::Failed)
        .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        env.of_type("main", "exited").len(),
        3,
        "no restart after the last try"
    );
    assert!(env
        .rt
        .status("p", "main")
        .unwrap()
        .detail
        .unwrap_or_default()
        .contains("simulated crash"));

    env.rt.start_card("p", "main").await.unwrap();
    assert_eq!(
        env.state("main"),
        CardState::Idle,
        "the human can still start it by hand"
    );
}

#[tokio::test]
async fn a_run_that_settles_resets_the_restart_count() {
    let short = Duration::from_millis(50);
    let (_remote, env, _dir) = remote_env("crash", |options| options.restart_delays = vec![short]);

    env.rt.send("p", "main", "one").await.unwrap();
    env.until("the restart", |e| {
        e.of_type("main", "exited").len() == 1 && e.state("main") == CardState::Idle
    })
    .await;

    env.rt.stop_card("p", "main").await.unwrap();
    env.set_scenario("main", "echo");
    env.rt.send("p", "main", "fine now").await.unwrap();
    env.until("a settled run", |e| {
        e.of_type("main", "run_settled").len() == 1 && e.state("main") == CardState::Idle
    })
    .await;
    let exits = env.of_type("main", "exited").len();

    env.rt.stop_card("p", "main").await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        env.state("main"),
        CardState::Stopped,
        "a stop the human asked for is never restarted"
    );
    assert_eq!(env.of_type("main", "exited").len(), exits + 1);

    env.set_scenario("main", "crash");
    env.rt.send("p", "main", "again").await.unwrap();
    env.until("a restart is allowed again", |e| {
        e.of_type("main", "exited").len() == exits + 2 && e.state("main") == CardState::Idle
    })
    .await;
}

#[tokio::test]
async fn an_agent_on_this_device_is_not_restarted() {
    let env = env_with(|options| options.restart_delays = vec![Duration::from_millis(50)]);
    env.project("crash");
    env.rt.send("p", "main", "go").await.unwrap();
    env.until("the card to fail", |e| e.state("main") == CardState::Failed)
        .await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(env.state("main"), CardState::Failed);
    assert_eq!(env.of_type("main", "exited").len(), 1);
}

#[tokio::test]
async fn files_of_a_card_on_another_device_can_be_brought_home() {
    let (_remote, env, project_dir) = remote_env("echo", |_| {});
    env.worker("Local Worker", "echo");
    let card_dir = project_dir.join("cards").join("main");
    std::fs::create_dir_all(&card_dir).unwrap();
    std::fs::write(card_dir.join("notes.md"), "remote notes").unwrap();
    std::fs::write(card_dir.join("plan.md"), "- [ ] remote step\n").unwrap();
    env.store
        .write_card_file("p", "main", CardFile::NotesDetail, "kept")
        .unwrap();
    env.store
        .write_card_file("p", "local-worker", CardFile::Notes, "local notes")
        .unwrap();

    assert_eq!(env.rt.sync_remote_files("p").await.unwrap(), ["main"]);
    assert_eq!(
        env.store
            .read_card_file("p", "main", CardFile::Notes)
            .unwrap(),
        "remote notes"
    );
    assert_eq!(
        env.store
            .read_card_file("p", "main", CardFile::Plan)
            .unwrap(),
        "- [ ] remote step\n"
    );
    assert_eq!(
        env.store
            .read_card_file("p", "main", CardFile::NotesDetail)
            .unwrap(),
        "kept",
        "a file the device does not have leaves the copy here alone"
    );
    assert_eq!(
        env.store
            .read_card_file("p", "local-worker", CardFile::Notes)
            .unwrap(),
        "local notes"
    );

    assert!(matches!(
        env.rt.sync_remote_files("nope").await,
        Err(RuntimeError::NotFound(_))
    ));
    let local = env_with(|_| {});
    local.project("echo");
    assert!(local.rt.sync_remote_files("p").await.unwrap().is_empty());
}

#[tokio::test]
async fn scripts_are_listed_from_the_cards_own_device() {
    let (_remote, env, project_dir) = remote_env("echo", |_| {});
    env.worker("Local Worker", "echo");

    let shared = project_dir.join("scripts").join("deploy");
    std::fs::create_dir_all(&shared).unwrap();
    std::fs::write(
        shared.join("SKILL.md"),
        "---\nname: deploy\ndescription: Ships it\n---\n",
    )
    .unwrap();
    let own = project_dir
        .join("cards")
        .join("main")
        .join("scripts")
        .join("lint");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(
        own.join("SKILL.md"),
        "---\nname: lint\ndescription: Runs the linter\n---\n",
    )
    .unwrap();
    std::fs::create_dir_all(project_dir.join("scripts").join("no-skill-file")).unwrap();

    let remote_scripts = env.rt.scripts("p", "main").await.unwrap();
    let seen: Vec<(&str, &str, bool)> = remote_scripts
        .iter()
        .map(|s| (s.name.as_str(), s.description.as_str(), s.shared))
        .collect();
    assert_eq!(
        seen,
        [
            ("deploy", "Ships it", true),
            ("lint", "Runs the linter", false)
        ]
    );
    assert_eq!(remote_scripts[0].path, shared);

    let here = env
        .store
        .project_dir("p")
        .join("scripts")
        .join("local-only");
    std::fs::create_dir_all(&here).unwrap();
    std::fs::write(
        here.join("SKILL.md"),
        "---\nname: local-only\ndescription: On this device\n---\n",
    )
    .unwrap();
    let local_scripts = env.rt.scripts("p", "local-worker").await.unwrap();
    assert_eq!(
        local_scripts
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>(),
        ["local-only"]
    );

    assert!(matches!(
        env.rt.scripts("p", "nobody").await,
        Err(RuntimeError::NotFound(_))
    ));
}

#[tokio::test]
async fn a_device_can_be_checked() {
    let (_remote, env, _dir) = remote_env("echo", |_| {});

    let here = env.rt.check_device("p", "local").await.unwrap();
    assert!(here.ok, "{here:?}");
    assert!(here
        .engine
        .as_deref()
        .unwrap_or_default()
        .starts_with("fake-pi "));
    assert_eq!(here.error, None);

    let there = env.rt.check_device("p", "box").await.unwrap();
    assert!(there.ok && there.engine.is_some(), "{there:?}");

    assert!(matches!(
        env.rt.check_device("p", "ghost").await,
        Err(RuntimeError::NotFound(_))
    ));
    assert!(matches!(
        env.rt.check_device("nope", "local").await,
        Err(RuntimeError::NotFound(_))
    ));
    assert_eq!(
        env.state("main"),
        CardState::Stopped,
        "checking starts no agent"
    );
}

#[tokio::test]
async fn a_device_without_the_engine_fails_its_check() {
    let env = env_with(|options| {
        options.engine_commands.insert(
            "pi".to_string(),
            vec!["no-such-program-aic-test".to_string()],
        );
    });
    env.project("echo");
    let check = env.rt.check_device("p", "local").await.unwrap();
    assert!(!check.ok);
    assert_eq!(check.engine, None);
    assert!(!check.error.unwrap_or_default().is_empty());
}

#[tokio::test]
async fn a_devices_own_engine_command_is_the_one_checked() {
    let (_remote, env, _dir) = remote_env("echo", |_| {});
    let mut project = env.store.load_project("p").unwrap();
    project.devices[0].engine_command = Some(vec!["no-such-program-aic-test".to_string()]);
    env.store.save_project(&project).unwrap();
    assert!(!env.rt.check_device("p", "box").await.unwrap().ok);
    assert!(env.rt.check_device("p", "local").await.unwrap().ok);
}

/// An environment in debug mode, and the folder of its run.
fn debug_env() -> (TempDir, Env, PathBuf) {
    let logs = TempDir::new().unwrap();
    let debug = DebugLog::start(logs.path(), false).unwrap();
    let run = debug.run_dir().unwrap();
    let env = env_with(move |options| options.debug = debug);
    (logs, env, run)
}

fn log_lines(path: &std::path::Path) -> Vec<Value> {
    std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .lines()
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("not JSON ({e}): {l}")))
        .collect()
}

fn named<'a>(lines: &'a [Value], event: &str) -> Vec<&'a Value> {
    lines.iter().filter(|l| l["event"] == event).collect()
}

#[tokio::test]
async fn debug_mode_logs_a_cards_life_and_what_the_engine_said() {
    let (_logs, env, run) = debug_env();
    env.project("echo");
    env.rt.send("p", "main", "hello debug").await.unwrap();
    env.runs("main", 1).await;
    env.rt.stop_card("p", "main").await.unwrap();
    env.until("the exit to be logged", |_| {
        !named(&log_lines(&run.join("all.jsonl")), "engine.exit").is_empty()
    })
    .await;

    let all = log_lines(&run.join("all.jsonl"));
    for event in [
        "card.start",
        "engine.launch",
        "card.state",
        "card.stop",
        "engine.exit",
    ] {
        let found = named(&all, event);
        assert!(!found.is_empty(), "{event} should be logged");
        assert!(
            found
                .iter()
                .all(|l| l["project"] == "p" && l["card"] == "main"),
            "{event} names its card"
        );
        assert!(
            found
                .iter()
                .all(|l| !l["msg"].as_str().unwrap_or_default().is_empty()),
            "{event} has a sentence"
        );
    }
    let launch = named(&all, "engine.launch")[0];
    assert!(launch["data"]["program"]
        .as_str()
        .unwrap()
        .contains("fake-pi"));
    assert!(launch["data"]["args"]
        .as_array()
        .unwrap()
        .iter()
        .any(|a| a == "--mode"));
    assert_eq!(named(&all, "card.start")[0]["data"]["device"], "local");
    let states: Vec<&str> = named(&all, "card.state")
        .iter()
        .map(|l| l["data"]["state"].as_str().unwrap())
        .collect();
    for state in ["idle", "running", "stopped"] {
        assert!(states.contains(&state), "got {states:?}");
    }
    let exit = named(&all, "engine.exit")[0];
    assert_eq!(
        (exit["level"].as_str(), exit["data"]["code"].as_i64()),
        (Some("info"), Some(0)),
        "an asked-for stop is not an error"
    );
    assert!(named(&all, "card.start")[0]["seq"].as_u64() < launch["seq"].as_u64());

    let errors = std::fs::read_to_string(run.join("errors.jsonl")).unwrap();
    assert_eq!(
        errors, "",
        "a run with no fault writes nothing to the error file"
    );

    let engine = log_lines(&run.join("engine").join("p.main.jsonl"));
    assert_eq!(engine[0]["dir"], "launch");
    assert_eq!(engine.last().unwrap()["dir"], "exit");
    assert!(engine.iter().any(|l| l["dir"] == "to"
        && l["record"]["type"] == "prompt"
        && l["record"]["message"] == "hello debug"));
    assert!(engine
        .iter()
        .any(|l| l["dir"] == "from" && l["record"]["type"] == "agent_settled"));
    assert!(
        !all.iter().any(|l| l.to_string().contains("agent_settled")),
        "engine records stay out of the main file"
    );
}

#[tokio::test]
async fn in_debug_mode_a_crash_is_in_the_error_file_with_its_reason() {
    let (_logs, env, run) = debug_env();
    env.project("crash");
    env.rt.send("p", "main", "go").await.unwrap();
    env.until("the card to fail", |e| e.state("main") == CardState::Failed)
        .await;
    env.until("the failure to be logged", |_| {
        let errors = log_lines(&run.join("errors.jsonl"));
        !named(&errors, "engine.exit").is_empty() && !named(&errors, "card.state").is_empty()
    })
    .await;

    let errors = log_lines(&run.join("errors.jsonl"));
    let exit = named(&errors, "engine.exit")[0];
    assert_eq!(
        (exit["level"].as_str(), exit["card"].as_str()),
        (Some("error"), Some("main"))
    );
    assert!(exit["data"]["stderr"]
        .as_str()
        .unwrap()
        .contains("simulated crash"));
    let failed = named(&errors, "card.state")[0];
    assert_eq!(
        (failed["level"].as_str(), failed["data"]["state"].as_str()),
        (Some("error"), Some("failed"))
    );
    assert!(failed["data"]["detail"]
        .as_str()
        .unwrap()
        .contains("simulated crash"));

    let all = log_lines(&run.join("all.jsonl"));
    for line in &errors {
        assert!(
            all.contains(line),
            "every error is in the main file too, as the same line"
        );
    }
}

#[tokio::test]
async fn in_debug_mode_hand_offs_are_logged_with_who_and_why() {
    let (_logs, env, run) = debug_env();
    env.project("echo");
    env.worker("Worker A", "echo");

    env.rt
        .send("p", "main", "```aic-assign\nto: nobody-here\ntask: x\n```")
        .await
        .unwrap();
    env.until("the problem message", |e| {
        e.texts("main", "user_message").len() == 2
    })
    .await;
    env.runs("main", 2).await;
    env.rt
        .send(
            "p",
            "main",
            "```aic-assign\nto: worker-a\ntask: task one\n```",
        )
        .await
        .unwrap();
    env.until("the report", |e| {
        let all = e.rt.assignments("p");
        all.len() == 1 && all[0].status == AssignmentStatus::Reported
    })
    .await;
    env.until("the report to be logged", |_| {
        !named(&log_lines(&run.join("all.jsonl")), "handoff.report").is_empty()
    })
    .await;

    let all = log_lines(&run.join("all.jsonl"));
    let rejected = named(&all, "handoff.rejected")[0];
    assert_eq!(
        (rejected["level"].as_str(), rejected["card"].as_str()),
        (Some("warn"), Some("main"))
    );
    assert_eq!(rejected["data"]["to"], "nobody-here");
    assert!(!rejected["data"]["reason"].as_str().unwrap().is_empty());
    assert!(log_lines(&run.join("errors.jsonl")).contains(rejected));

    let assign = named(&all, "handoff.assign")[0];
    assert_eq!(
        (assign["project"].as_str(), assign["card"].as_str()),
        (Some("p"), Some("main")),
        "the entry is the lead's"
    );
    assert_eq!(
        (
            assign["data"]["to"].as_str(),
            assign["data"]["task"].as_str()
        ),
        (Some("worker-a"), Some("task one"))
    );
    let report = named(&all, "handoff.report")[0];
    assert_eq!(
        (report["card"].as_str(), report["data"]["from"].as_str()),
        (Some("main"), Some("worker-a"))
    );
    assert_eq!(report["data"]["id"], assign["data"]["id"]);
    assert_eq!(report["data"]["status"], "reported");
    assert!(
        run.join("engine").join("p.worker-a.jsonl").is_file(),
        "each card has its own engine file"
    );
}

#[tokio::test]
async fn a_failed_model_call_is_kept_on_the_card_until_its_next_run() {
    let env = env();
    env.project("error");
    env.rt.send("p", "main", "hi").await.unwrap();
    env.runs("main", 1).await;

    let status = env.rt.status("p", "main").unwrap();
    assert_eq!(
        status.state,
        CardState::Idle,
        "the agent is fine; only the model call failed"
    );
    assert!(
        status
            .last_error
            .as_deref()
            .unwrap_or_default()
            .starts_with("404"),
        "{status:?}"
    );
    assert_eq!(
        (status.last_reply, status.detail, status.action),
        (None, None, None)
    );
    let logged = env.texts("main", "model_error");
    assert_eq!(logged.len(), 1);
    assert_eq!(Some(logged[0].as_str()), status.last_error.as_deref());
    assert!(env.rt.any_running("p"), "the agent is still alive");

    env.rt.stop_card("p", "main").await.unwrap();
    assert!(
        env.rt.status("p", "main").unwrap().last_error.is_some(),
        "stopping does not hide the failure"
    );
    env.set_scenario("main", "echo");
    env.rt.send("p", "main", "better").await.unwrap();
    env.runs("main", 2).await;
    let status = env.rt.status("p", "main").unwrap();
    assert_eq!(
        (status.last_error, status.last_reply.as_deref()),
        (None, Some("better"))
    );
}

#[tokio::test]
async fn a_workers_failed_model_call_reaches_the_lead_as_a_failure() {
    let env = env();
    env.project("echo");
    env.worker("Worker A", "error");
    env.rt
        .send(
            "p",
            "main",
            "```aic-assign\nto: worker-a\ntask: task one\n```",
        )
        .await
        .unwrap();
    env.until("the assignment to fail", |e| {
        let all = e.rt.assignments("p");
        all.len() == 1 && all[0].status == AssignmentStatus::Failed
    })
    .await;
    env.until("the lead to be told", |e| {
        e.texts("main", "user_message").len() == 2
    })
    .await;

    let told = &env.texts("main", "user_message")[1];
    assert!(told.contains("Worker A"), "says who: {told}");
    assert!(
        told.contains("404"),
        "says why, in the provider's words: {told}"
    );
    assert!(
        !told.contains("```aic-"),
        "and cannot be mistaken for a block: {told}"
    );
    assert_eq!(
        env.state("worker-a"),
        CardState::Idle,
        "the worker's agent did not crash"
    );
    assert!(env.rt.assignments("p")[0].finished_ms.is_some());
}

#[tokio::test]
async fn in_debug_mode_a_failed_model_call_is_in_the_error_file() {
    let (_logs, env, run) = debug_env();
    env.project("error");
    env.rt.send("p", "main", "hi").await.unwrap();
    env.runs("main", 1).await;
    env.until("the failure to be logged", |_| {
        !named(&log_lines(&run.join("errors.jsonl")), "engine.model_error").is_empty()
    })
    .await;

    let errors = log_lines(&run.join("errors.jsonl"));
    let failed = named(&errors, "engine.model_error")[0];
    assert_eq!(
        (
            failed["level"].as_str(),
            failed["project"].as_str(),
            failed["card"].as_str()
        ),
        (Some("error"), Some("p"), Some("main"))
    );
    assert!(failed["data"]["error"].as_str().unwrap().starts_with("404"));
    assert_eq!(failed["data"]["model"], "scenario:error");
    assert!(
        failed["msg"].as_str().unwrap().contains("404"),
        "the sentence states the fact: {}",
        failed["msg"]
    );

    let all = log_lines(&run.join("all.jsonl"));
    let states = named(&all, "card.state");
    assert!(
        states.iter().all(|l| l["msg"]
            .as_str()
            .unwrap()
            .contains(l["data"]["state"].as_str().unwrap())),
        "each sentence names the state"
    );
    assert!(named(&all, "engine.launch")[0]["msg"]
        .as_str()
        .unwrap()
        .contains("fake-pi"));
}

/// The session IDs the engine of `card` was launched with, in order.
fn launched_sessions(run: &Path, card: &str) -> Vec<String> {
    named(&log_lines(&run.join("all.jsonl")), "engine.launch")
        .iter()
        .filter(|line| line["card"] == card)
        .map(|line| {
            let args = line["data"]["args"].as_array().unwrap();
            let flag = args
                .iter()
                .position(|arg| arg == "--session-id")
                .expect("the engine is given a session ID");
            args[flag + 1].as_str().unwrap().to_string()
        })
        .collect()
}

#[tokio::test]
async fn a_new_session_stops_the_card_clears_its_chat_and_keeps_its_files() {
    let (_logs, env, run) = debug_env();
    env.project("echo");
    env.store
        .write_card_file("p", "main", CardFile::Notes, "kept notes")
        .unwrap();
    env.store
        .write_card_file("p", "main", CardFile::NotesDetail, "kept detail")
        .unwrap();
    env.store
        .write_card_file("p", "main", CardFile::Plan, "- [x] kept step\n")
        .unwrap();
    let script = env.store.card_dir("p", "main").join("scripts").join("keep");
    std::fs::create_dir_all(&script).unwrap();
    std::fs::write(
        script.join("SKILL.md"),
        "---\nname: keep\ndescription: Kept on disk\n---\n",
    )
    .unwrap();

    // A run gives the card a chat, a last reply and a session of its own.
    env.rt.send("p", "main", "first").await.unwrap();
    env.runs("main", 1).await;
    let status = env.rt.status("p", "main").unwrap();
    assert_eq!(status.last_reply.as_deref(), Some("first"));
    assert_eq!(launched_sessions(&run, "main"), ["main".to_string()]);

    // On an idle card, a new session starts a new session ID and clears the reply.
    env.rt.new_session("p", "main").await.unwrap();
    let status = env.rt.status("p", "main").unwrap();
    assert_eq!(status.state, CardState::Idle);
    assert_eq!((status.last_reply, status.last_error), (None, None));
    assert_eq!(
        launched_sessions(&run, "main"),
        ["main".to_string(), "main-1".to_string()],
        "a fresh session is a new session ID"
    );
    let states: Vec<String> = env
        .of_type("main", "state")
        .iter()
        .map(|e| e["state"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        states,
        ["idle", "running", "idle", "stopped", "idle"],
        "the new session logs its state"
    );

    // The card's notes, detailed notes, plan and scripts stay on disk.
    assert_eq!(
        env.rt
            .card_file("p", "main", CardFile::Notes)
            .await
            .unwrap(),
        "kept notes"
    );
    assert_eq!(
        env.rt
            .card_file("p", "main", CardFile::NotesDetail)
            .await
            .unwrap(),
        "kept detail"
    );
    assert_eq!(
        env.rt.card_file("p", "main", CardFile::Plan).await.unwrap(),
        "- [x] kept step\n"
    );
    let scripts = env.rt.scripts("p", "main").await.unwrap();
    assert_eq!(
        (scripts[0].name.as_str(), scripts[0].shared),
        ("keep", false)
    );

    // On a running card, a new session stops it first, then starts fresh.
    env.set_scenario("main", "wait");
    env.rt.restart_card("p", "main").await.unwrap();
    env.rt.send("p", "main", "second").await.unwrap();
    env.until("the run to be going", |e| {
        e.state("main") == CardState::Running
    })
    .await;
    env.rt.new_session("p", "main").await.unwrap();
    let status = env.rt.status("p", "main").unwrap();
    assert_eq!(status.state, CardState::Idle);
    assert_eq!(status.last_reply, None, "the stopped run left no reply");
    assert_eq!(
        launched_sessions(&run, "main"),
        [
            "main".to_string(),
            "main-1".to_string(),
            "main-1".to_string(),
            "main-2".to_string()
        ],
        "restart keeps the session, then new_session starts a new one"
    );
    let states: Vec<String> = env
        .of_type("main", "state")
        .iter()
        .map(|e| e["state"].as_str().unwrap().to_string())
        .collect();
    assert!(
        in_order(&states, &["running", "stopped", "idle"]),
        "a running card is stopped before the fresh session: {states:?}"
    );
}

#[tokio::test]
async fn an_assign_block_starts_a_fresh_worker_session_unless_it_says_continue() {
    let (_logs, env, run) = debug_env();
    env.project("echo");
    env.worker("Worker A", "echo");

    let reported = |count| {
        env.rt
            .assignments("p")
            .iter()
            .filter(|a| a.status == AssignmentStatus::Reported)
            .count()
            == count
    };

    // An assign block without a session key is fresh: the worker's chat starts
    // over, on a new session ID.
    env.rt
        .send("p", "main", "```aic-assign\nto: worker-a\ntask: one\n```")
        .await
        .unwrap();
    env.until("the first report", |_| reported(1)).await;
    assert_eq!(
        launched_sessions(&run, "worker-a"),
        ["worker-a-1".to_string()],
        "fresh is the default"
    );

    // session: continue keeps the session the worker just used.
    env.rt
        .send(
            "p",
            "main",
            "```aic-assign\nto: worker-a\nsession: continue\ntask: two\n```",
        )
        .await
        .unwrap();
    env.until("the second report", |_| reported(2)).await;
    assert_eq!(
        launched_sessions(&run, "worker-a"),
        ["worker-a-1".to_string()],
        "continue does not reset the session"
    );

    // session: fresh starts yet another one.
    env.rt
        .send(
            "p",
            "main",
            "```aic-assign\nto: worker-a\nsession: fresh\ntask: three\n```",
        )
        .await
        .unwrap();
    env.until("the third report", |_| reported(3)).await;
    assert_eq!(
        launched_sessions(&run, "worker-a"),
        ["worker-a-1".to_string(), "worker-a-2".to_string()],
        "fresh resets the session"
    );
}
