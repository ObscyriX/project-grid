use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Barrier};

use aic_store::{
    is_thinking_level, parse_plan, recommended_limits, script_from_skill, slug, CardFile, CardKind,
    Limits, NewCard, NewProject, PlanState, Store, StoreError,
};
use serde_json::json;
use tempfile::TempDir;

/*
Prompt storage contract fixed by these tests:

pub type PromptOverrides = BTreeMap<String, String>;

pub fn load_global_prompts(&self) -> Result<PromptOverrides, StoreError>;
pub fn save_global_prompts(
    &self,
    prompts: &PromptOverrides,
) -> Result<(), StoreError>;
pub fn load_project_prompts(
    &self,
    project: &str,
) -> Result<PromptOverrides, StoreError>;
pub fn save_project_prompts(
    &self,
    project: &str,
    prompts: &PromptOverrides,
) -> Result<(), StoreError>;

`Card` no longer has a `replace_system_prompt` field. Serde's default unknown-field
handling leaves an old `replace_system_prompt` member loadable but ignores it.

Card-kind contract fixed by these tests:

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardKind { #[default] Ai, Runner }

`Card` has `pub kind: CardKind` with `#[serde(default)]`, and `NewCard` has
`pub kind: CardKind`. A new card, including every old `NewCard::default()`, is
`Ai`. A Runner has an empty `engine`, `model`, `tools` and `thinking`; only its
name, parent, kind, device and working directory are mutable. Store rejects
runner engine/model/tools/thinking values and `write_card_file(Prompt, ...)`.
*/

fn store() -> (TempDir, Store) {
    let dir = TempDir::new().unwrap();
    let store = Store::new(dir.path());
    (dir, store)
}

fn project(store: &Store, name: &str) -> aic_store::Project {
    store
        .create_project(NewProject {
            name: name.into(),
            ..NewProject::default()
        })
        .unwrap()
}

fn card(name: &str) -> NewCard {
    NewCard {
        name: name.into(),
        created_by: "human".into(),
        ..NewCard::default()
    }
}

#[test]
fn slug_makes_safe_ids() {
    assert_eq!(slug("My First Project!"), "my-first-project");
    assert_eq!(slug("  a__b  "), "a-b");
    assert_eq!(slug("Worker.2"), "worker-2");
    assert_eq!(slug("***"), "");
}

#[test]
fn recommended_limits_follow_the_processor_count() {
    assert_eq!(
        recommended_limits(1),
        Limits {
            max_cards: 4,
            max_running: 2
        }
    );
    assert_eq!(
        recommended_limits(6),
        Limits {
            max_cards: 12,
            max_running: 6
        }
    );
    assert_eq!(
        recommended_limits(64),
        Limits {
            max_cards: 16,
            max_running: 8
        }
    );
}

#[test]
fn a_new_project_has_one_card_and_its_folders() {
    let (dir, store) = store();
    let made = store
        .create_project(NewProject {
            name: "Order Sync".into(),
            group: Some("shop".into()),
            working_dir: Some(PathBuf::from("C:/code/shop")),
        })
        .unwrap();

    assert_eq!(made.id, "order-sync");
    assert_eq!(made.name, "Order Sync");
    assert_eq!(made.group.as_deref(), Some("shop"));
    assert!(!made.lead_can_add_cards);
    assert!(made.limits.max_cards >= 4 && made.limits.max_running >= 2);
    assert_eq!(made.cards.len(), 1);
    let main = &made.cards[0];
    assert_eq!(
        (main.id.as_str(), main.engine.as_str(), main.device.as_str()),
        ("main", "pi", "local")
    );
    assert_eq!(main.created_by, "human");
    assert_eq!(main.parent, None);
    assert_eq!(main.thinking, None);
    assert_eq!(main.kind, CardKind::Ai);

    let root = dir.path().join("projects").join("order-sync");
    assert_eq!(store.project_dir("order-sync"), root);
    for sub in ["cards/main", "chats", "scripts", "work"] {
        assert!(root.join(sub).is_dir(), "{sub} should exist");
    }
    assert!(root.join("project.json").is_file());
    let ignore = fs::read_to_string(root.join(".gitignore")).unwrap();
    assert!(ignore.lines().any(|l| l.trim() == "chats/"));
    assert!(ignore.lines().any(|l| l.trim() == "work/"));
    assert!(
        ignore
            .lines()
            .any(|l| l.trim() == "cards/*/system-prompt.md"),
        "the prompt file the tool writes for the engine is not saved to git"
    );

    assert_eq!(store.load_project("order-sync").unwrap(), made);
    assert_eq!(store.list_projects().unwrap(), vec![made]);
}

#[test]
fn new_project_gitignore_includes_tasks_db_files() {
    let (_dir, store) = store();
    project(&store, "Alpha");
    let ignore = fs::read_to_string(store.project_dir("alpha").join(".gitignore")).unwrap();
    for line in ["tasks.db", "tasks.db-wal", "tasks.db-shm"] {
        assert!(
            ignore.lines().any(|candidate| candidate.trim() == line),
            "{line} is private"
        );
    }
}

#[test]
fn existing_gitignore_gets_missing_task_entries_without_reordering() {
    let (_dir, store) = store();
    project(&store, "Alpha");
    let path = store.project_dir("alpha").join(".gitignore");
    fs::write(
        &path,
        "custom-first\n\ntasks.db\ncards/*/system-prompt.md\ncustom-last\n",
    )
    .unwrap();

    store.load_project("alpha").unwrap();
    let updated = fs::read_to_string(&path).unwrap();
    assert!(
        updated.starts_with("custom-first\n\ntasks.db\ncards/*/system-prompt.md\ncustom-last\n")
    );
    assert_eq!(
        updated.lines().filter(|line| *line == "tasks.db").count(),
        1
    );
    let task_wal = updated.find("tasks.db-wal").unwrap();
    let task_shm = updated.find("tasks.db-shm").unwrap();
    assert!(task_wal > updated.find("custom-last").unwrap());
    assert!(task_shm > task_wal);
}

#[test]
fn project_names_must_be_usable_and_unique() {
    let (_dir, store) = store();
    project(&store, "Alpha");
    assert!(matches!(
        store.create_project(NewProject {
            name: "alpha".into(),
            ..NewProject::default()
        }),
        Err(StoreError::NameTaken(_))
    ));
    assert!(matches!(
        store.create_project(NewProject {
            name: " ! ".into(),
            ..NewProject::default()
        }),
        Err(StoreError::Invalid(_))
    ));
    assert!(matches!(
        store.load_project("missing"),
        Err(StoreError::NotFound(_))
    ));
    assert_eq!(store.list_projects().unwrap().len(), 1);
}

#[test]
fn projects_are_listed_by_name_and_broken_folders_are_skipped() {
    let (dir, store) = store();
    project(&store, "Zeta");
    project(&store, "alpha");
    fs::create_dir_all(dir.path().join("projects").join("junk")).unwrap();
    let names: Vec<String> = store
        .list_projects()
        .unwrap()
        .into_iter()
        .map(|p| p.name)
        .collect();
    assert_eq!(names, ["alpha", "Zeta"]);
}

#[test]
fn saving_a_project_keeps_changes() {
    let (_dir, store) = store();
    let mut p = project(&store, "Alpha");
    p.group = Some("team".into());
    p.remote = Some("https://example.com/x.git".into());
    p.lead_can_add_cards = true;
    p.limits = Limits {
        max_cards: 2,
        max_running: 1,
    };
    store.save_project(&p).unwrap();
    assert_eq!(store.load_project("alpha").unwrap(), p);
}

#[test]
fn cards_can_be_added_changed_and_removed() {
    let (_dir, store) = store();
    project(&store, "Alpha");

    let worker = store
        .add_card(
            "alpha",
            NewCard {
                name: "Worker A".into(),
                model: Some("gw/small".into()),
                tools: Some(vec!["read".into()]),
                parent: Some("main".into()),
                created_by: "lead".into(),
                thinking: Some("high".into()),
                kind: CardKind::Ai,
            },
        )
        .unwrap();
    assert_eq!(worker.id, "worker-a");
    assert_eq!(worker.parent.as_deref(), Some("main"));
    assert_eq!(worker.created_by, "lead");
    assert_eq!(worker.thinking.as_deref(), Some("high"));
    assert_eq!(
        (worker.engine.as_str(), worker.device.as_str()),
        ("pi", "local")
    );
    assert!(store.card_dir("alpha", "worker-a").is_dir());

    assert!(matches!(
        store.add_card("alpha", card("worker a")),
        Err(StoreError::NameTaken(_))
    ));
    assert!(matches!(
        store.add_card("alpha", card("??")),
        Err(StoreError::Invalid(_))
    ));
    assert!(matches!(
        store.add_card(
            "alpha",
            NewCard {
                parent: Some("nobody".into()),
                ..card("B")
            }
        ),
        Err(StoreError::NotFound(_))
    ));

    let mut changed = worker.clone();
    changed.model = Some("gw/large".into());
    changed.name = "Renamed".into();
    changed.thinking = Some("xhigh".into());
    store.update_card("alpha", changed.clone()).unwrap();
    let loaded = store.load_project("alpha").unwrap();
    assert_eq!(
        loaded.cards.iter().find(|c| c.id == "worker-a"),
        Some(&changed)
    );

    store.remove_card("alpha", "worker-a").unwrap();
    assert_eq!(store.load_project("alpha").unwrap().cards.len(), 1);
    assert!(matches!(
        store.remove_card("alpha", "worker-a"),
        Err(StoreError::NotFound(_))
    ));
}

#[test]
fn card_kind_defaults_to_ai_and_round_trips() {
    let (_dir, store) = store();
    let project = project(&store, "Alpha");
    assert_eq!(project.cards[0].kind, CardKind::Ai);
    assert_eq!(
        serde_json::to_value(&project.cards[0]).unwrap()["kind"],
        "ai"
    );

    let path = store.project_dir("alpha").join("project.json");
    let mut value: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    value["cards"][0].as_object_mut().unwrap().remove("kind");
    fs::write(&path, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
    assert_eq!(
        store.load_project("alpha").unwrap().cards[0].kind,
        CardKind::Ai
    );

    let runner = store
        .add_card(
            "alpha",
            NewCard {
                name: "Checks".into(),
                created_by: "human".into(),
                kind: CardKind::Runner,
                ..NewCard::default()
            },
        )
        .unwrap();
    assert_eq!(runner.kind, CardKind::Runner);
    assert_eq!(
        store
            .load_project("alpha")
            .unwrap()
            .cards
            .into_iter()
            .find(|card| card.id == "checks")
            .unwrap()
            .kind,
        CardKind::Runner
    );
}

#[test]
fn new_runner_accepts_only_runner_fields() {
    let (_dir, store) = store();
    project(&store, "Alpha");
    let runner = store
        .add_card(
            "alpha",
            NewCard {
                name: "Checks".into(),
                parent: Some("main".into()),
                created_by: "human".into(),
                kind: CardKind::Runner,
                ..NewCard::default()
            },
        )
        .unwrap();
    assert_eq!(runner.kind, CardKind::Runner);
    assert!(runner.engine.is_empty());
    assert_eq!(
        (
            runner.model.as_deref(),
            runner.tools.as_deref(),
            runner.thinking.as_deref()
        ),
        (None, None, None)
    );

    let mut updated = runner;
    updated.name = "Fast checks".into();
    updated.device = "local".into();
    updated.working_dir = Some(PathBuf::from("checks"));
    store.update_card("alpha", updated.clone()).unwrap();
    assert_eq!(
        store
            .load_project("alpha")
            .unwrap()
            .cards
            .into_iter()
            .find(|card| card.id == "checks")
            .unwrap(),
        updated
    );
}

#[test]
fn runner_rejects_model_tools_thinking_and_ai_prompt_settings() {
    let (_dir, store) = store();
    project(&store, "Alpha");
    for new in [
        NewCard {
            name: "Model runner".into(),
            model: Some("model".into()),
            created_by: "human".into(),
            kind: CardKind::Runner,
            ..NewCard::default()
        },
        NewCard {
            name: "Tool runner".into(),
            tools: Some(vec!["read".into()]),
            created_by: "human".into(),
            kind: CardKind::Runner,
            ..NewCard::default()
        },
        NewCard {
            name: "Thinking runner".into(),
            thinking: Some("high".into()),
            created_by: "human".into(),
            kind: CardKind::Runner,
            ..NewCard::default()
        },
    ] {
        assert!(matches!(
            store.add_card("alpha", new),
            Err(StoreError::Invalid(_))
        ));
    }

    let runner = store
        .add_card(
            "alpha",
            NewCard {
                name: "Checks".into(),
                created_by: "human".into(),
                kind: CardKind::Runner,
                ..NewCard::default()
            },
        )
        .unwrap();
    for change in [
        |card: &mut aic_store::Card| card.engine = "pi".into(),
        |card: &mut aic_store::Card| card.model = Some("model".into()),
        |card: &mut aic_store::Card| card.tools = Some(vec!["read".into()]),
        |card: &mut aic_store::Card| card.thinking = Some("high".into()),
    ] {
        let mut bad = runner.clone();
        change(&mut bad);
        assert!(matches!(
            store.update_card("alpha", bad),
            Err(StoreError::Invalid(_))
        ));
    }
    assert!(matches!(
        store.write_card_file("alpha", "checks", CardFile::Prompt, "AI only"),
        Err(StoreError::Invalid(_))
    ));
}

#[test]
fn thinking_levels_are_checked() {
    for level in ["off", "minimal", "low", "medium", "high", "xhigh", "max"] {
        assert!(is_thinking_level(level), "{level} should be a level");
    }
    for level in ["", "default", "High", "extra high", "extreme"] {
        assert!(!is_thinking_level(level), "{level:?} should not be a level");
    }
}

#[test]
fn a_card_with_workers_and_the_last_card_cannot_be_removed() {
    let (_dir, store) = store();
    project(&store, "Alpha");
    assert!(
        matches!(
            store.remove_card("alpha", "main"),
            Err(StoreError::InUse(_))
        ),
        "the only card"
    );

    store
        .add_card(
            "alpha",
            NewCard {
                parent: Some("main".into()),
                ..card("Worker")
            },
        )
        .unwrap();
    assert!(
        matches!(
            store.remove_card("alpha", "main"),
            Err(StoreError::InUse(_))
        ),
        "it has a worker"
    );
    assert_eq!(store.load_project("alpha").unwrap().cards.len(), 2);

    store.remove_card("alpha", "worker").unwrap();
    assert!(matches!(
        store.remove_card("alpha", "main"),
        Err(StoreError::InUse(_))
    ));
}

#[test]
fn the_card_limit_is_enforced() {
    let (_dir, store) = store();
    let mut p = project(&store, "Alpha");
    p.limits = Limits {
        max_cards: 2,
        max_running: 1,
    };
    store.save_project(&p).unwrap();

    store.add_card("alpha", card("one")).unwrap();
    assert!(matches!(
        store.add_card("alpha", card("two")),
        Err(StoreError::LimitReached(_))
    ));
}

#[test]
fn card_files_read_empty_until_written() {
    let (_dir, store) = store();
    project(&store, "Alpha");
    for (file, name) in [
        (CardFile::Prompt, "prompt.md"),
        (CardFile::Notes, "notes.md"),
        (CardFile::NotesDetail, "notes-detail.md"),
        (CardFile::Plan, "plan.md"),
    ] {
        assert_eq!(store.read_card_file("alpha", "main", file).unwrap(), "");
        store
            .write_card_file("alpha", "main", file, "hello\n")
            .unwrap();
        assert_eq!(
            store.read_card_file("alpha", "main", file).unwrap(),
            "hello\n"
        );
        let path = store.card_dir("alpha", "main").join(name);
        assert_eq!(store.card_file_path("alpha", "main", file), path);
        assert!(path.is_file());
    }
    assert!(matches!(
        store.read_card_file("alpha", "nobody", CardFile::Plan),
        Err(StoreError::NotFound(_))
    ));
}

#[test]
fn events_are_numbered_and_survive_a_restart() {
    let (dir, store) = store();
    project(&store, "Alpha");

    let first = store
        .append_event("alpha", "main", &json!({"type": "a"}))
        .unwrap();
    let second = store
        .append_event("alpha", "main", &json!({"type": "b"}))
        .unwrap();
    assert_eq!((first.seq, second.seq), (1, 2));
    assert!(first.at_ms > 1_600_000_000_000);
    assert_eq!(first.event, json!({"type": "a"}));

    assert_eq!(
        store.read_events("alpha", "main", 0).unwrap(),
        vec![first, second.clone()]
    );
    assert_eq!(store.read_events("alpha", "main", 1).unwrap(), vec![second]);
    assert!(store.read_events("alpha", "main", 2).unwrap().is_empty());
    assert!(store
        .chat_dir("alpha", "main")
        .join("events.jsonl")
        .is_file());

    let reopened = Store::new(dir.path());
    let third = reopened
        .append_event("alpha", "main", &json!({"type": "c"}))
        .unwrap();
    assert_eq!(third.seq, 3);
    assert_eq!(reopened.read_events("alpha", "main", 0).unwrap().len(), 3);
}

#[test]
fn each_card_has_its_own_event_numbers() {
    let (_dir, store) = store();
    project(&store, "Alpha");
    store.add_card("alpha", card("other")).unwrap();
    store.append_event("alpha", "main", &json!({})).unwrap();
    assert_eq!(
        store
            .append_event("alpha", "other", &json!({}))
            .unwrap()
            .seq,
        1
    );
    assert!(store.read_events("alpha", "nobody", 0).is_err());
}

#[test]
fn scripts_are_listed_from_the_project_and_the_card() {
    let (_dir, store) = store();
    project(&store, "Alpha");
    let shared = store.project_dir("alpha").join("scripts");
    let private = store.card_dir("alpha", "main").join("scripts");
    assert_eq!(
        store.script_dirs("alpha", "main"),
        vec![shared.clone(), private.clone()]
    );

    fs::create_dir_all(shared.join("deploy")).unwrap();
    fs::write(
        shared.join("deploy").join("SKILL.md"),
        "---\nname: deploy\ndescription: Deploys the app. Use after tests pass.\n---\n\n# Deploy\n",
    )
    .unwrap();
    fs::create_dir_all(private.join("lint")).unwrap();
    fs::write(
        private.join("lint").join("SKILL.md"),
        "---\r\nname: lint\r\ndescription: \"Runs the linter\"\r\n---\r\n",
    )
    .unwrap();
    fs::create_dir_all(shared.join("not-a-script")).unwrap();
    fs::create_dir_all(shared.join("no-header")).unwrap();
    fs::write(shared.join("no-header").join("SKILL.md"), "just text").unwrap();

    let scripts = store.list_scripts("alpha", "main").unwrap();
    let seen: Vec<(&str, &str, bool)> = scripts
        .iter()
        .map(|s| (s.name.as_str(), s.description.as_str(), s.shared))
        .collect();
    assert_eq!(
        seen,
        [
            ("deploy", "Deploys the app. Use after tests pass.", true),
            ("no-header", "", true),
            ("lint", "Runs the linter", false),
        ]
    );
    assert_eq!(scripts[0].path, shared.join("deploy"));
}

#[test]
fn plan_text_becomes_items() {
    let items = parse_plan("# Plan\n\n- [ ] first\n- [~] second thing\n  - [x] nested done\n* [X] star\n- plain line\n- [?] odd\n");
    let seen: Vec<(&str, PlanState)> = items.iter().map(|i| (i.text.as_str(), i.state)).collect();
    assert_eq!(
        seen,
        [
            ("first", PlanState::Todo),
            ("second thing", PlanState::Doing),
            ("nested done", PlanState::Done),
            ("star", PlanState::Done),
        ]
    );
    assert!(parse_plan("no checklist here").is_empty());
}

#[test]
fn a_saved_project_can_be_imported() {
    let (_dir, source_store) = store();
    project(&source_store, "Shared One");
    source_store
        .write_card_file("shared-one", "main", CardFile::Notes, "remember")
        .unwrap();
    source_store
        .append_event("shared-one", "main", &json!({}))
        .unwrap();
    let source = source_store.project_dir("shared-one");

    let (_dir2, target) = store();
    let imported = target.import_project(&source).unwrap();
    assert_eq!(imported.id, "shared-one");
    assert_eq!(
        target
            .read_card_file("shared-one", "main", CardFile::Notes)
            .unwrap(),
        "remember"
    );
    assert!(
        target
            .read_events("shared-one", "main", 0)
            .unwrap()
            .is_empty(),
        "chats are not copied"
    );
    assert!(target.project_dir("shared-one").join("chats").is_dir());

    assert!(matches!(
        target.import_project(&source),
        Err(StoreError::NameTaken(_))
    ));
    let empty = TempDir::new().unwrap();
    assert!(matches!(
        target.import_project(empty.path()),
        Err(StoreError::NotAProject(_))
    ));
}

#[test]
fn prompt_override_files_round_trip_as_sparse_maps() {
    let (dir, store) = store();
    project(&store, "Alpha");
    let global = BTreeMap::from([
        ("ask_first".into(), "Ask globally.".into()),
        ("scripts".into(), "".into()),
    ]);
    let project = BTreeMap::from([("notes".into(), "Notes for Alpha.".into())]);

    assert!(store.load_global_prompts().unwrap().is_empty());
    assert!(store.load_project_prompts("alpha").unwrap().is_empty());
    store.save_global_prompts(&global).unwrap();
    store.save_project_prompts("alpha", &project).unwrap();

    assert_eq!(store.load_global_prompts().unwrap(), global);
    assert_eq!(store.load_project_prompts("alpha").unwrap(), project);
    assert!(dir.path().join("prompts.json").is_file());
    assert!(store.project_dir("alpha").join("prompts.json").is_file());
}

#[test]
fn broken_prompt_json_is_an_error_instead_of_an_empty_fallback() {
    let (_dir, store) = store();
    project(&store, "Alpha");
    store
        .save_global_prompts(&BTreeMap::from([("ask_first".into(), "good".into())]))
        .unwrap();
    fs::write(store.root().join("prompts.json"), "{broken").unwrap();

    let error = store.load_global_prompts().unwrap_err();
    assert!(
        error.to_string().contains("prompts") || error.to_string().contains("JSON"),
        "the broken prompt file is visible: {error}"
    );

    fs::write(store.project_dir("alpha").join("prompts.json"), "[]").unwrap();
    assert!(store.load_project_prompts("alpha").is_err());

    fs::remove_file(store.root().join("prompts.json")).unwrap();
    fs::create_dir(store.root().join("prompts.json")).unwrap();
    assert!(store.load_global_prompts().is_err());
}

#[test]
fn an_old_replace_system_prompt_field_loads_and_is_ignored() {
    let (_dir, store) = store();
    project(&store, "Alpha");
    let path = store.project_dir("alpha").join("project.json");
    let mut project_json: serde_json::Value =
        serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    project_json["cards"][0]["replace_system_prompt"] = json!(true);
    fs::write(&path, serde_json::to_vec_pretty(&project_json).unwrap()).unwrap();

    let loaded = store.load_project("alpha").unwrap();
    assert_eq!(loaded.cards[0].id, "main");
    assert_eq!(loaded.cards[0].name, "Main");
    assert!(serde_json::to_value(&loaded.cards[0])
        .unwrap()
        .get("replace_system_prompt")
        .is_none());
}

#[test]
fn clone_template_copies_project_prompt_overrides_only() {
    let (_dir, store) = store();
    project(&store, "Alpha");
    store
        .save_project_prompts(
            "alpha",
            &BTreeMap::from([("ask_first".into(), "Project wording.".into())]),
        )
        .unwrap();
    store
        .write_card_file("alpha", "main", CardFile::Notes, "do not copy")
        .unwrap();

    let cloned = store.clone_project_template("alpha", "Alpha Copy").unwrap();
    assert_eq!(
        store
            .load_project_prompts(&cloned.id)
            .unwrap()
            .get("ask_first")
            .map(String::as_str),
        Some("Project wording.")
    );
    assert_eq!(
        store
            .read_card_file(&cloned.id, "main", CardFile::Notes)
            .unwrap(),
        ""
    );
}

#[test]
fn import_and_clone_omit_tasks_db_wal_and_shm() {
    let (_source_dir, source_store) = store();
    project(&source_store, "Alpha");
    let source = source_store.project_dir("alpha");
    for name in ["tasks.db", "tasks.db-wal", "tasks.db-shm"] {
        fs::write(source.join(name), format!("private {name}")).unwrap();
    }

    let (_import_dir, imported_store) = store();
    let imported = imported_store.import_project(&source).unwrap();
    for name in ["tasks.db", "tasks.db-wal", "tasks.db-shm"] {
        assert!(
            !imported_store.project_dir(&imported.id).join(name).exists(),
            "{name} must not be imported"
        );
    }

    let cloned = source_store
        .clone_project_template("alpha", "Alpha Copy")
        .unwrap();
    for name in ["tasks.db", "tasks.db-wal", "tasks.db-shm"] {
        assert!(
            !source_store.project_dir(&cloned.id).join(name).exists(),
            "{name} must not be cloned"
        );
    }
}

#[test]
fn unused_card_depends_on_stays_readable_but_new_cards_are_empty() {
    let (_dir, store) = store();
    project(&store, "Alpha");
    let path = store.project_dir("alpha").join("project.json");
    let mut value: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    value["cards"][0]["depends_on"] = json!(["legacy-worker"]);
    fs::write(&path, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
    assert_eq!(
        store.load_project("alpha").unwrap().cards[0].depends_on,
        ["legacy-worker"]
    );

    let added = store.add_card("alpha", card("New")).unwrap();
    assert!(added.depends_on.is_empty());
}

#[cfg(unix)]
#[test]
fn a_failed_prompt_replacement_keeps_the_last_good_file() {
    use std::os::unix::fs::PermissionsExt;

    let (_dir, store) = store();
    project(&store, "Alpha");
    let good = BTreeMap::from([("ask_first".into(), "last good".into())]);
    store.save_project_prompts("alpha", &good).unwrap();
    let project_dir = store.project_dir("alpha");
    let mut permissions = fs::metadata(&project_dir).unwrap().permissions();
    permissions.set_mode(0o555);
    fs::set_permissions(&project_dir, permissions).unwrap();

    let result = store.save_project_prompts(
        "alpha",
        &BTreeMap::from([("ask_first".into(), "must not replace".into())]),
    );

    let mut permissions = fs::metadata(&project_dir).unwrap().permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(&project_dir, permissions).unwrap();
    assert!(result.is_err());
    assert_eq!(store.load_project_prompts("alpha").unwrap(), good);
}

#[cfg(windows)]
#[test]
fn a_failed_prompt_replacement_keeps_the_last_good_file() {
    let (_dir, store) = store();
    project(&store, "Alpha");
    let good = BTreeMap::from([("ask_first".into(), "last good".into())]);
    store.save_project_prompts("alpha", &good).unwrap();
    let prompt_file = store.project_dir("alpha").join("prompts.json");
    let mut permissions = fs::metadata(&prompt_file).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&prompt_file, permissions).unwrap();

    let result = store.save_project_prompts(
        "alpha",
        &BTreeMap::from([("ask_first".into(), "must not replace".into())]),
    );

    let mut permissions = fs::metadata(&prompt_file).unwrap().permissions();
    permissions.set_readonly(false);
    fs::set_permissions(&prompt_file, permissions).unwrap();
    assert!(result.is_err());
    assert_eq!(store.load_project_prompts("alpha").unwrap(), good);
}

#[test]
fn default_root_follows_aic_home() {
    std::env::set_var("AIC_HOME", "some-place");
    assert_eq!(Store::default_root(), PathBuf::from("some-place"));
    std::env::remove_var("AIC_HOME");
    assert!(Store::default_root().ends_with(".aic"));
}

#[test]
fn a_script_is_described_by_its_skill_file() {
    let named = script_from_skill(
        "deploy",
        PathBuf::from("/x/deploy"),
        "---\nname: ship-it\ndescription: 'Ships it. Use after tests pass.'\n---\n\n# How\n",
        true,
    );
    assert_eq!(named.name, "ship-it");
    assert_eq!(named.description, "Ships it. Use after tests pass.");
    assert_eq!(named.path, PathBuf::from("/x/deploy"));
    assert!(named.shared);

    let plain = script_from_skill("lint", PathBuf::from("l"), "no header here", false);
    assert_eq!(
        (
            plain.name.as_str(),
            plain.description.as_str(),
            plain.shared
        ),
        ("lint", "", false)
    );
}

/*
Project-chat store contract for m6-03 (fixed by these tests):
- ProjectChatMessage.outcome is optional and round-trips for assistant results.
- A missing outcome in an older thread defaults to None.
- append_project_chat_message_with_thinking_and_outcome(project, id, role, text,
  thinking, outcome) saves an outcome without weakening the existing append API.
- load_project_chat_tail(project, id, limit) returns the thread with only the newest
  `limit` messages, still in oldest-to-newest order.
- Every thread mutation is serialized and atomically replaces the JSON file.
*/
#[test]
fn project_chats_crud_and_persistence() {
    let dir = TempDir::new().unwrap();
    let store = Store::new(dir.path());
    store
        .create_project(NewProject {
            name: "Demo".into(),
            ..Default::default()
        })
        .unwrap();

    assert!(store.list_project_chats("demo").unwrap().is_empty());

    let chat = store
        .create_project_chat("demo", Some("Debug session"))
        .unwrap();
    assert_eq!(chat.title, "Debug session");
    assert!(chat.messages.is_empty());

    let chat = store
        .append_project_chat_message("demo", &chat.id, "user", "status")
        .unwrap();
    assert_eq!(chat.messages.len(), 1);
    assert_eq!(chat.messages[0].role, "user");

    let renamed = store
        .rename_project_chat("demo", &chat.id, "Status check")
        .unwrap();
    assert_eq!(renamed.title, "Status check");

    let list = store.list_project_chats("demo").unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].title, "Status check");
    assert_eq!(list[0].message_count, 1);

    // Survives reopening a fresh Store instance.
    let reloaded = Store::new(dir.path())
        .load_project_chat("demo", &chat.id)
        .unwrap();
    assert_eq!(reloaded.title, "Status check");
    assert_eq!(reloaded.messages[0].text, "status");

    store.delete_project_chat("demo", &chat.id).unwrap();
    assert!(store.list_project_chats("demo").unwrap().is_empty());
}

#[test]
fn project_chat_outcomes_round_trip_and_old_files_still_load() {
    let (dir, store) = store();
    project(&store, "Demo");
    let chat = store.create_project_chat("demo", None).unwrap();
    let path = store
        .project_dir("demo")
        .join("chats")
        .join(format!("{}.json", chat.id));

    fs::write(
        &path,
        serde_json::to_vec_pretty(&json!({
            "id": chat.id,
            "title": chat.title,
            "model": null,
            "thinking": null,
            "created_ms": chat.created_ms,
            "updated_ms": chat.updated_ms,
            "messages": [{
                "role": "assistant",
                "text": "answer",
                "thinking": "work",
                "outcome": "completed",
                "at_ms": 1733234401000u64
            }]
        }))
        .unwrap(),
    )
    .unwrap();

    let loaded = Store::new(dir.path())
        .load_project_chat("demo", &chat.id)
        .unwrap();
    let saved = serde_json::to_value(&loaded).unwrap();
    assert_eq!(saved["messages"][0]["outcome"], "completed");

    let mut old = saved;
    old["messages"][0]
        .as_object_mut()
        .unwrap()
        .remove("outcome");
    fs::write(&path, serde_json::to_vec_pretty(&old).unwrap()).unwrap();
    let old_loaded = Store::new(dir.path())
        .load_project_chat("demo", &chat.id)
        .unwrap();
    assert_eq!(old_loaded.messages.len(), 1);
    assert!(serde_json::to_value(&old_loaded.messages[0]).unwrap()["outcome"].is_null());
}

#[test]
fn concurrent_project_chat_writes_keep_every_message_and_metadata() {
    let (_dir, store) = store();
    project(&store, "Demo");
    let chat = store
        .create_project_chat("demo", Some("Concurrent"))
        .unwrap();
    let store = Arc::new(store);
    let appenders = 40;
    let barrier = Arc::new(Barrier::new(appenders + 3));
    let mut workers = Vec::new();

    for index in 0..appenders {
        let store = store.clone();
        let barrier = barrier.clone();
        let id = chat.id.clone();
        workers.push(std::thread::spawn(move || {
            barrier.wait();
            store
                .append_project_chat_message("demo", &id, "user", &format!("message-{index:02}"))
                .unwrap();
        }));
    }

    let store_for_rename = store.clone();
    let barrier_for_rename = barrier.clone();
    let id = chat.id.clone();
    workers.push(std::thread::spawn(move || {
        barrier_for_rename.wait();
        store_for_rename
            .rename_project_chat("demo", &id, "Renamed during writes")
            .unwrap();
    }));
    let store_for_model = store.clone();
    let barrier_for_model = barrier.clone();
    let id = chat.id.clone();
    workers.push(std::thread::spawn(move || {
        barrier_for_model.wait();
        store_for_model
            .set_project_chat_model("demo", &id, Some("fake/model".into()))
            .unwrap();
    }));
    let store_for_thinking = store.clone();
    let barrier_for_thinking = barrier.clone();
    let id = chat.id.clone();
    workers.push(std::thread::spawn(move || {
        barrier_for_thinking.wait();
        store_for_thinking
            .set_project_chat_thinking("demo", &id, Some("high".into()))
            .unwrap();
    }));

    for worker in workers {
        worker.join().unwrap();
    }

    let path = store
        .project_dir("demo")
        .join("chats")
        .join(format!("{}.json", chat.id));
    let raw = fs::read(&path).unwrap();
    let _: serde_json::Value = serde_json::from_slice(&raw).expect("thread stays valid JSON");
    let saved = store.load_project_chat("demo", &chat.id).unwrap();
    assert_eq!(saved.title, "Renamed during writes");
    assert_eq!(saved.model.as_deref(), Some("fake/model"));
    assert_eq!(saved.thinking.as_deref(), Some("high"));
    assert_eq!(saved.messages.len(), appenders);
    let mut texts: Vec<String> = saved.messages.into_iter().map(|m| m.text).collect();
    texts.sort();
    assert_eq!(
        texts,
        (0..appenders)
            .map(|index| format!("message-{index:02}"))
            .collect::<Vec<_>>()
    );
}

// This test intentionally uses the one new store item named in the contract above.
#[test]
fn project_chat_tail_keeps_the_newest_messages_in_order() {
    let (_dir, store) = store();
    project(&store, "Demo");
    let chat = store.create_project_chat("demo", None).unwrap();
    for text in ["one", "two", "three", "four"] {
        store
            .append_project_chat_message("demo", &chat.id, "user", text)
            .unwrap();
    }

    let tail = store.load_project_chat_tail("demo", &chat.id, 2).unwrap();
    assert_eq!(
        tail.messages
            .iter()
            .map(|m| m.text.as_str())
            .collect::<Vec<_>>(),
        ["three", "four"]
    );
}

/*
Project-delete contract fixed by this test:

pub fn delete_project(&self, project: &str) -> Result<(), StoreError>;

Removes the whole <root>/projects/<project>/ folder: project.json, prompts.json,
cards, chats, scripts, work/, tasks.db and its -wal/-shm files, and .git when the
folder is a repo. The working folder is never touched, wherever it is, and nothing
outside the project folder is touched. NotFound for an unknown project; Io when the
folder cannot be removed. There is no undo. A caller that can race a live engine or
chat turn (the delete route) waits for it first.
*/
#[test]
fn delete_project_removes_the_whole_folder_and_keeps_other_files() {
    let (dir, store) = store();
    // A working folder outside the project folder must survive the deletion.
    let work = dir.path().join("outside-work");
    fs::create_dir_all(&work).unwrap();
    fs::write(work.join("keep.txt"), "code").unwrap();

    store
        .create_project(NewProject {
            name: "Demo".into(),
            working_dir: Some(work.clone()),
            ..NewProject::default()
        })
        .unwrap();

    // Fill the project folder with what a live project holds.
    store
        .write_card_file("demo", "main", CardFile::Prompt, "Be brief.")
        .unwrap();
    store.create_project_chat("demo", Some("chat")).unwrap();
    let helper = store.project_dir("demo").join("scripts").join("helper");
    fs::create_dir_all(&helper).unwrap();
    fs::write(helper.join("SKILL.md"), "---\nname: helper\n---\n").unwrap();
    fs::write(store.project_dir("demo").join("tasks.db"), b"sqlite").unwrap();
    fs::create_dir_all(store.project_dir("demo").join(".git")).unwrap();

    let project_dir = store.project_dir("demo");
    assert!(project_dir.is_dir());

    store.delete_project("demo").unwrap();

    // The whole project folder is gone and nothing outside it was touched.
    assert!(!project_dir.exists());
    assert_eq!(fs::read_to_string(work.join("keep.txt")).unwrap(), "code");
    assert!(store.list_projects().unwrap().is_empty());

    match store.delete_project("demo") {
        Err(StoreError::NotFound(_)) => {}
        other => panic!("expected NotFound, got {other:?}"),
    }
}
