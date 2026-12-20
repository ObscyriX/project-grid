use std::fs;
use std::path::PathBuf;

use aic_store::{
    is_thinking_level, parse_plan, recommended_limits, script_from_skill, slug, CardFile, Limits, NewCard, NewProject,
    PlanState, Store, StoreError,
};
use serde_json::json;
use tempfile::TempDir;

fn store() -> (TempDir, Store) {
    let dir = TempDir::new().unwrap();
    let store = Store::new(dir.path());
    (dir, store)
}

fn project(store: &Store, name: &str) -> aic_store::Project {
    store
        .create_project(NewProject { name: name.into(), ..NewProject::default() })
        .unwrap()
}

fn card(name: &str) -> NewCard {
    NewCard { name: name.into(), created_by: "human".into(), ..NewCard::default() }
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
    assert_eq!(recommended_limits(1), Limits { max_cards: 4, max_running: 2 });
    assert_eq!(recommended_limits(6), Limits { max_cards: 12, max_running: 6 });
    assert_eq!(recommended_limits(64), Limits { max_cards: 16, max_running: 8 });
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
    assert_eq!((main.id.as_str(), main.engine.as_str(), main.device.as_str()), ("main", "pi", "local"));
    assert_eq!(main.created_by, "human");
    assert_eq!(main.parent, None);
    assert_eq!(main.thinking, None);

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
        ignore.lines().any(|l| l.trim() == "cards/*/system-prompt.md"),
        "the prompt file the tool writes for the engine is not saved to git"
    );

    assert_eq!(store.load_project("order-sync").unwrap(), made);
    assert_eq!(store.list_projects().unwrap(), vec![made]);
}

#[test]
fn project_names_must_be_usable_and_unique() {
    let (_dir, store) = store();
    project(&store, "Alpha");
    assert!(matches!(
        store.create_project(NewProject { name: "alpha".into(), ..NewProject::default() }),
        Err(StoreError::NameTaken(_))
    ));
    assert!(matches!(
        store.create_project(NewProject { name: " ! ".into(), ..NewProject::default() }),
        Err(StoreError::Invalid(_))
    ));
    assert!(matches!(store.load_project("missing"), Err(StoreError::NotFound(_))));
    assert_eq!(store.list_projects().unwrap().len(), 1);
}

#[test]
fn projects_are_listed_by_name_and_broken_folders_are_skipped() {
    let (dir, store) = store();
    project(&store, "Zeta");
    project(&store, "alpha");
    fs::create_dir_all(dir.path().join("projects").join("junk")).unwrap();
    let names: Vec<String> = store.list_projects().unwrap().into_iter().map(|p| p.name).collect();
    assert_eq!(names, ["alpha", "Zeta"]);
}

#[test]
fn saving_a_project_keeps_changes() {
    let (_dir, store) = store();
    let mut p = project(&store, "Alpha");
    p.group = Some("team".into());
    p.remote = Some("https://example.com/x.git".into());
    p.lead_can_add_cards = true;
    p.limits = Limits { max_cards: 2, max_running: 1 };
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
            },
        )
        .unwrap();
    assert_eq!(worker.id, "worker-a");
    assert_eq!(worker.parent.as_deref(), Some("main"));
    assert_eq!(worker.created_by, "lead");
    assert_eq!(worker.thinking.as_deref(), Some("high"));
    assert_eq!((worker.engine.as_str(), worker.device.as_str()), ("pi", "local"));
    assert!(store.card_dir("alpha", "worker-a").is_dir());

    assert!(matches!(store.add_card("alpha", card("worker a")), Err(StoreError::NameTaken(_))));
    assert!(matches!(store.add_card("alpha", card("??")), Err(StoreError::Invalid(_))));
    assert!(matches!(
        store.add_card("alpha", NewCard { parent: Some("nobody".into()), ..card("B") }),
        Err(StoreError::NotFound(_))
    ));

    let mut changed = worker.clone();
    changed.model = Some("gw/large".into());
    changed.name = "Renamed".into();
    changed.thinking = Some("xhigh".into());
    store.update_card("alpha", changed.clone()).unwrap();
    let loaded = store.load_project("alpha").unwrap();
    assert_eq!(loaded.cards.iter().find(|c| c.id == "worker-a"), Some(&changed));

    store.remove_card("alpha", "worker-a").unwrap();
    assert_eq!(store.load_project("alpha").unwrap().cards.len(), 1);
    assert!(matches!(store.remove_card("alpha", "worker-a"), Err(StoreError::NotFound(_))));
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
    assert!(matches!(store.remove_card("alpha", "main"), Err(StoreError::InUse(_))), "the only card");

    store
        .add_card("alpha", NewCard { parent: Some("main".into()), ..card("Worker") })
        .unwrap();
    assert!(matches!(store.remove_card("alpha", "main"), Err(StoreError::InUse(_))), "it has a worker");
    assert_eq!(store.load_project("alpha").unwrap().cards.len(), 2);

    store.remove_card("alpha", "worker").unwrap();
    assert!(matches!(store.remove_card("alpha", "main"), Err(StoreError::InUse(_))));
}

#[test]
fn the_card_limit_is_enforced() {
    let (_dir, store) = store();
    let mut p = project(&store, "Alpha");
    p.limits = Limits { max_cards: 2, max_running: 1 };
    store.save_project(&p).unwrap();

    store.add_card("alpha", card("one")).unwrap();
    assert!(matches!(store.add_card("alpha", card("two")), Err(StoreError::LimitReached(_))));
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
        store.write_card_file("alpha", "main", file, "hello\n").unwrap();
        assert_eq!(store.read_card_file("alpha", "main", file).unwrap(), "hello\n");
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

    let first = store.append_event("alpha", "main", &json!({"type": "a"})).unwrap();
    let second = store.append_event("alpha", "main", &json!({"type": "b"})).unwrap();
    assert_eq!((first.seq, second.seq), (1, 2));
    assert!(first.at_ms > 1_600_000_000_000);
    assert_eq!(first.event, json!({"type": "a"}));

    assert_eq!(store.read_events("alpha", "main", 0).unwrap(), vec![first, second.clone()]);
    assert_eq!(store.read_events("alpha", "main", 1).unwrap(), vec![second]);
    assert!(store.read_events("alpha", "main", 2).unwrap().is_empty());
    assert!(store.chat_dir("alpha", "main").join("events.jsonl").is_file());

    let reopened = Store::new(dir.path());
    let third = reopened.append_event("alpha", "main", &json!({"type": "c"})).unwrap();
    assert_eq!(third.seq, 3);
    assert_eq!(reopened.read_events("alpha", "main", 0).unwrap().len(), 3);
}

#[test]
fn each_card_has_its_own_event_numbers() {
    let (_dir, store) = store();
    project(&store, "Alpha");
    store.add_card("alpha", card("other")).unwrap();
    store.append_event("alpha", "main", &json!({})).unwrap();
    assert_eq!(store.append_event("alpha", "other", &json!({})).unwrap().seq, 1);
    assert!(store.read_events("alpha", "nobody", 0).is_err());
}

#[test]
fn scripts_are_listed_from_the_project_and_the_card() {
    let (_dir, store) = store();
    project(&store, "Alpha");
    let shared = store.project_dir("alpha").join("scripts");
    let private = store.card_dir("alpha", "main").join("scripts");
    assert_eq!(store.script_dirs("alpha", "main"), vec![shared.clone(), private.clone()]);

    fs::create_dir_all(shared.join("deploy")).unwrap();
    fs::write(
        shared.join("deploy").join("SKILL.md"),
        "---\nname: deploy\ndescription: Deploys the app. Use after tests pass.\n---\n\n# Deploy\n",
    )
    .unwrap();
    fs::create_dir_all(private.join("lint")).unwrap();
    fs::write(private.join("lint").join("SKILL.md"), "---\r\nname: lint\r\ndescription: \"Runs the linter\"\r\n---\r\n").unwrap();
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
    source_store.write_card_file("shared-one", "main", CardFile::Notes, "remember").unwrap();
    source_store.append_event("shared-one", "main", &json!({})).unwrap();
    let source = source_store.project_dir("shared-one");

    let (_dir2, target) = store();
    let imported = target.import_project(&source).unwrap();
    assert_eq!(imported.id, "shared-one");
    assert_eq!(target.read_card_file("shared-one", "main", CardFile::Notes).unwrap(), "remember");
    assert!(target.read_events("shared-one", "main", 0).unwrap().is_empty(), "chats are not copied");
    assert!(target.project_dir("shared-one").join("chats").is_dir());

    assert!(matches!(target.import_project(&source), Err(StoreError::NameTaken(_))));
    let empty = TempDir::new().unwrap();
    assert!(matches!(target.import_project(empty.path()), Err(StoreError::NotAProject(_))));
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
    assert_eq!((plain.name.as_str(), plain.description.as_str(), plain.shared), ("lint", "", false));
}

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

    let chat = store.create_project_chat("demo", Some("Debug session")).unwrap();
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
    let reloaded = Store::new(dir.path()).load_project_chat("demo", &chat.id).unwrap();
    assert_eq!(reloaded.title, "Status check");
    assert_eq!(reloaded.messages[0].text, "status");

    store.delete_project_chat("demo", &chat.id).unwrap();
    assert!(store.list_project_chats("demo").unwrap().is_empty());
}
