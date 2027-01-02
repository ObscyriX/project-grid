use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use aic_agent::{AgentProcessLifecycle, AgentProcessOwner};
use aic_host::{ProcessKind, ProcessRegistry, SystemProcessTracker};

const POLL_MS: u64 = 10;
const DEADLINE_SECS: u64 = 10;

#[test]
fn process_helper() {
    let Ok(role) = env::var("AIC_PROCESS_HELPER_ROLE") else {
        return;
    };
    let dir = PathBuf::from(env::var("AIC_PROCESS_HELPER_DIR").expect("helper folder"));
    publish_value(
        &dir,
        &format!("pid-{role}"),
        &std::process::id().to_string(),
    );

    let deadline = Instant::now() + Duration::from_secs(30);
    let mut children = Vec::new();
    loop {
        if dir.join("release").exists() {
            let _ = fs::write(dir.join(format!("released-{role}")), b"");
            break;
        }
        if Instant::now() >= deadline {
            break;
        }
        if role == "root" {
            if dir.join("spawn-inside").exists() && !dir.join("started-inside").exists() {
                children.push(spawn_helper(&dir, "background"));
                fs::write(dir.join("started-inside"), b"").expect("mark inside child");
            }
            if dir.join("spawn-separate").exists() && !dir.join("started-separate").exists() {
                children.push(spawn_helper(&dir, "separate"));
                fs::write(dir.join("started-separate"), b"").expect("mark separate child");
            }
            if dir.join("spawn-outside").exists() && !dir.join("started-outside").exists() {
                children.push(spawn_helper(&dir, "outside"));
                fs::write(dir.join("started-outside"), b"").expect("mark outside child");
            }
        } else if role == "background"
            && dir.join("spawn-late").exists()
            && !dir.join("started-late").exists()
        {
            children.push(spawn_helper(&dir, "leaf"));
            fs::write(dir.join("started-late"), b"").expect("mark late child");
        } else if role == "leaf"
            && dir.join("spawn-grand").exists()
            && !dir.join("started-grand").exists()
        {
            children.push(spawn_helper(&dir, "grand"));
            fs::write(dir.join("started-grand"), b"").expect("mark grandchild");
        }
        if dir.join(format!("exit-{role}")).exists() {
            break;
        }
        publish_value(&dir, &format!("alive-{role}"), &now_ms().to_string());
        thread::sleep(Duration::from_millis(POLL_MS));
    }
    for child in children {
        std::mem::forget(child);
    }
    let _ = fs::remove_file(dir.join(format!("pid-{role}")));
}

fn publish_value(dir: &Path, name: &str, value: &str) {
    let temporary = dir.join(format!("{name}-tmp"));
    let published = dir.join(name);
    fs::write(&temporary, value).expect("write helper value");
    fs::rename(&temporary, &published).expect("publish helper value");
}

fn spawn_helper(dir: &Path, role: &str) -> std::process::Child {
    Command::new(env::current_exe().expect("current test executable"))
        .args(["--exact", "process_helper", "--nocapture"])
        .env("AIC_PROCESS_HELPER_ROLE", role)
        .env("AIC_PROCESS_HELPER_DIR", dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("start helper child")
}

struct Tree {
    dir: PathBuf,
    root: tokio::process::Child,
    _temp: tempfile::TempDir,
}

impl Tree {
    async fn start(
        tracker: &SystemProcessTracker,
        owner: AgentProcessOwner,
    ) -> (Self, aic_agent::EngineProcess) {
        let temp = tempfile::tempdir().expect("create helper folder");
        let dir = temp.path().to_path_buf();
        let mut command =
            tokio::process::Command::new(env::current_exe().expect("current test executable"));
        command
            .args(["--exact", "process_helper", "--nocapture"])
            .env("AIC_PROCESS_HELPER_ROLE", "root")
            .env("AIC_PROCESS_HELPER_DIR", &dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        let prepared = tracker.prepare(&mut command);
        let root = command.spawn().expect("start root helper");
        wait_for(&dir.join("pid-root"), "root helper");
        let tree = Self {
            dir,
            root,
            _temp: temp,
        };
        let attachment = tracker.attach(&tree.root, prepared, owner);
        assert!(
            attachment.engine.tracking,
            "{:?}",
            attachment.tracking_error
        );
        (tree, attachment.engine)
    }

    fn trigger(&self, name: &str, pid_name: &str) -> u32 {
        fs::write(self.dir.join(name), b"").expect("write trigger");
        let path = self.dir.join(format!("pid-{pid_name}"));
        wait_for(&path, pid_name);
        fs::read_to_string(path)
            .expect("read helper pid")
            .trim()
            .parse()
            .expect("parse helper pid")
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::write(self.dir.join("release"), b"");
        let expected = [
            ("released-root", "root"),
            ("released-background", "background"),
            ("released-separate", "separate"),
            ("released-outside", "outside"),
            ("released-leaf", "leaf"),
            ("released-grand", "grand"),
        ];
        for (marker, started) in expected {
            let was_started = match started {
                "root" => true,
                "background" => self.dir.join("started-inside").exists(),
                "outside" => self.dir.join("started-outside").exists(),
                "leaf" => self.dir.join("started-late").exists(),
                "grand" => self.dir.join("started-grand").exists(),
                "separate" => self.dir.join("started-separate").exists(),
                _ => false,
            };
            if was_started {
                let path = self.dir.join(marker);
                let pid_path = self.dir.join(format!("pid-{started}"));
                let deadline = Instant::now() + Duration::from_secs(DEADLINE_SECS);
                while !path.exists() && pid_path.exists() && Instant::now() < deadline {
                    thread::sleep(Duration::from_millis(POLL_MS));
                }
            }
        }
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            match self.root.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) => thread::sleep(Duration::from_millis(POLL_MS)),
                Err(_) => break,
            }
        }
        if self.root.try_wait().ok().flatten().is_none() {
            let _ = self.root.start_kill();
        }
    }
}

fn wait_for(path: &Path, name: &str) {
    let deadline = Instant::now() + Duration::from_secs(DEADLINE_SECS);
    while !path.exists() {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {name} at {}",
            path.display()
        );
        thread::sleep(Duration::from_millis(POLL_MS));
    }
}

fn wait_until(mut condition: impl FnMut() -> bool, name: &str) {
    let deadline = Instant::now() + Duration::from_secs(DEADLINE_SECS);
    while !condition() {
        assert!(Instant::now() < deadline, "timed out waiting for {name}");
        thread::sleep(Duration::from_millis(POLL_MS));
    }
}

fn owner() -> AgentProcessOwner {
    AgentProcessOwner {
        project_id: "project-a".into(),
        card_id: "card-a".into(),
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[cfg(any(windows, unix))]
async fn setup_engine() -> (Tree, Arc<SystemProcessTracker>, aic_agent::EngineProcess) {
    let tracker = Arc::new(SystemProcessTracker::new().expect("create process tracker"));
    let (tree, engine) = Tree::start(&tracker, owner()).await;
    (tree, tracker, engine)
}

#[cfg(any(windows, unix))]
fn snapshots(tracker: &SystemProcessTracker) -> Vec<aic_host::ProcessSnapshot> {
    tracker.snapshot().expect("process snapshot")
}

#[tokio::test]
#[cfg(any(windows, unix))]
async fn classifies_only_shell_window_process_as_background() {
    let (tree, tracker, engine) = setup_engine().await;
    tracker.command_started(&owner(), "run-1", now_ms());
    let inside_pid = tree.trigger("spawn-inside", "background");
    tracker.command_finished(&owner(), "run-1", now_ms());
    let outside_pid = tree.trigger("spawn-outside", "outside");

    wait_until(
        || {
            let rows = snapshots(&tracker);
            rows.iter()
                .any(|row| row.kind == ProcessKind::Background && row.members[0].pid == inside_pid)
                && rows
                    .iter()
                    .find(|row| {
                        row.kind == ProcessKind::Engine
                            && row
                                .members
                                .iter()
                                .any(|item| item.pid == engine.identity.pid)
                    })
                    .is_some_and(|row| row.members.iter().any(|item| item.pid == outside_pid))
        },
        "inside child classified as Background and outside child as engine-owned",
    );
}

#[tokio::test]
#[cfg(any(windows, unix))]
async fn process_snapshot_names_are_basename_only() {
    let (tree, tracker, _engine) = setup_engine().await;
    tracker.command_started(&owner(), "run-1", now_ms());
    tree.trigger("spawn-inside", "background");
    tracker.command_finished(&owner(), "run-1", now_ms());
    let expected = env::current_exe()
        .expect("current test executable")
        .file_stem()
        .expect("test executable stem")
        .to_string_lossy()
        .into_owned();
    wait_until(
        || {
            snapshots(&tracker).iter().any(|row| {
                row.kind == ProcessKind::Background
                    && row.name == expected
                    && !row.name.contains(std::path::MAIN_SEPARATOR)
                    && !row.name.to_ascii_lowercase().ends_with(".exe")
            })
        },
        "Background process name",
    );
}

#[tokio::test]
#[cfg(any(windows, unix))]
async fn late_descendant_of_background_process_stays_in_same_row() {
    let (tree, tracker, _engine) = setup_engine().await;
    tracker.command_started(&owner(), "run-1", now_ms());
    let background_pid = tree.trigger("spawn-inside", "background");
    tracker.command_finished(&owner(), "run-1", now_ms());
    let late_pid = tree.trigger("spawn-late", "leaf");

    wait_until(
        || {
            snapshots(&tracker).iter().any(|row| {
                row.kind == ProcessKind::Background
                    && row
                        .members
                        .first()
                        .is_some_and(|item| item.pid == background_pid)
                    && row.members.iter().any(|item| item.pid == late_pid)
                    && row.members.len() == 2
            })
        },
        "late descendant to remain in its Background row",
    );
}

#[tokio::test]
#[cfg(any(windows, unix))]
async fn whole_tree_started_inside_one_window_is_one_deterministic_row() {
    for round in 0..20 {
        let (tree, tracker, _engine) = setup_engine().await;
        tracker.command_started(&owner(), &format!("run-{round}"), now_ms());
        let top_pid = tree.trigger("spawn-inside", "background");
        let leaf_pid = tree.trigger("spawn-late", "leaf");
        let grand_pid = tree.trigger("spawn-grand", "grand");
        tracker.command_finished(&owner(), &format!("run-{round}"), now_ms());

        let id = wait_for_background_tree(&tracker, &[top_pid, leaf_pid, grand_pid], round);
        tracker
            .stop_background(&id)
            .await
            .unwrap_or_else(|error| panic!("round {round}: stop tree: {error}"));
        wait_until(
            || snapshots(&tracker).iter().all(|row| row.id != id),
            "single Background tree to stop",
        );
        for name in ["pid-background", "pid-leaf", "pid-grand"] {
            let _ = fs::remove_file(tree.dir.join(name));
        }
    }
}

fn wait_for_background_tree(
    tracker: &SystemProcessTracker,
    expected_pids: &[u32],
    round: usize,
) -> String {
    let deadline = Instant::now() + Duration::from_secs(DEADLINE_SECS);
    loop {
        let rows = snapshots(tracker)
            .into_iter()
            .filter(|row| row.kind == ProcessKind::Background)
            .collect::<Vec<_>>();
        if rows.len() == 1 && rows[0].members.len() == expected_pids.len() {
            assert_eq!(
                rows[0].members[0].pid, expected_pids[0],
                "round {round}: the top-most process is not first"
            );
            let members = rows[0]
                .members
                .iter()
                .map(|member| member.pid)
                .collect::<Vec<_>>();
            assert_eq!(
                members
                    .into_iter()
                    .collect::<std::collections::HashSet<_>>(),
                expected_pids
                    .iter()
                    .copied()
                    .collect::<std::collections::HashSet<_>>(),
                "round {round}: one window/tree produced split or missing members"
            );
            return rows[0].id.clone();
        }
        assert!(
            Instant::now() < deadline,
            "round {round}: timed out waiting for one three-process Background row: {rows:?}"
        );
        thread::sleep(Duration::from_millis(POLL_MS));
    }
}

#[tokio::test]
#[cfg(any(windows, unix))]
async fn separate_processes_started_inside_one_window_are_two_background_rows() {
    let (tree, tracker, _engine) = setup_engine().await;
    tracker.command_started(&owner(), "run-1", now_ms());
    let first = tree.trigger("spawn-inside", "background");
    let second = tree.trigger("spawn-separate", "separate");
    tracker.command_finished(&owner(), "run-1", now_ms());

    wait_until(
        || {
            let rows = snapshots(&tracker)
                .into_iter()
                .filter(|row| row.kind == ProcessKind::Background)
                .collect::<Vec<_>>();
            rows.len() == 2
                && rows.iter().any(|row| row.members[0].pid == first)
                && rows.iter().any(|row| row.members[0].pid == second)
        },
        "two independent processes from one window",
    );
}

#[tokio::test]
#[cfg(any(windows, unix))]
async fn engine_end_with_an_open_command_preserves_a_stoppable_background_row() {
    let (tree, tracker, engine) = setup_engine().await;
    tracker.command_started(&owner(), "foreground-1", now_ms());
    let child_pid = tree.trigger("spawn-inside", "background");
    wait_for(
        &tree.dir.join("alive-background"),
        "Background helper heartbeat",
    );

    fs::write(tree.dir.join("exit-root"), b"").expect("end engine helper");
    wait_until(
        || !tree.dir.join("pid-root").exists(),
        "engine helper to exit with its command still open",
    );
    tracker.engine_ended(&engine);

    wait_until(
        || {
            snapshots(&tracker).iter().any(|row| {
                row.kind == ProcessKind::Background
                    && row.members[0].pid == child_pid
                    && row.owner == owner()
            })
        },
        "foreground child to become Background after engine end",
    );
    let id = snapshots(&tracker)
        .into_iter()
        .find(|row| row.kind == ProcessKind::Background && row.members[0].pid == child_pid)
        .expect("Background row")
        .id;
    tracker
        .stop_background(&id)
        .await
        .expect("stop Background from ended engine");
    wait_until(
        || snapshots(&tracker).iter().all(|row| row.id != id),
        "Background row to end",
    );
    let _ = fs::remove_file(tree.dir.join("pid-background"));
}

#[tokio::test]
#[cfg(any(windows, unix))]
async fn invalid_prepared_process_keeps_an_untracked_engine_row_until_it_ends() {
    use aic_agent::PreparedProcess;

    let tracker = Arc::new(SystemProcessTracker::new().expect("create process tracker"));
    let temp = tempfile::tempdir().expect("create helper folder");
    let dir = temp.path().to_path_buf();
    let mut command =
        tokio::process::Command::new(env::current_exe().expect("current test executable"));
    command
        .args(["--exact", "process_helper", "--nocapture"])
        .env("AIC_PROCESS_HELPER_ROLE", "root")
        .env("AIC_PROCESS_HELPER_DIR", &dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let mut child = command.spawn().expect("spawn helper");
    wait_for(&dir.join("pid-root"), "root helper");
    let attachment = tracker.attach(
        &child,
        PreparedProcess(Box::new("not a prepared OS resource")),
        owner(),
    );
    assert!(!attachment.engine.tracking);
    assert!(attachment.tracking_error.is_some());
    wait_until(
        || {
            snapshots(&tracker).iter().any(|row| {
                row.kind == ProcessKind::Engine
                    && row.owner == owner()
                    && !row.tracking
                    && row.members[0] == attachment.engine.identity
            })
        },
        "untracked engine row after invalid attach",
    );
    assert!(
        snapshots(&tracker)
            .iter()
            .all(|row| row.kind != ProcessKind::Background),
        "an invalid attach has no Background rows"
    );

    fs::write(dir.join("exit-root"), b"").expect("end root helper");
    child.wait().await.expect("wait for helper");
    tracker.engine_ended(&attachment.engine);
    wait_until(
        || snapshots(&tracker).iter().all(|row| row.owner != owner()),
        "untracked engine row to disappear when its process ends",
    );
}

#[tokio::test]
#[cfg(any(windows, unix))]
async fn stopping_background_stops_its_entire_tracked_tree() {
    let (tree, tracker, _engine) = setup_engine().await;
    tracker.command_started(&owner(), "run-1", now_ms());
    tree.trigger("spawn-inside", "background");
    tracker.command_finished(&owner(), "run-1", now_ms());
    tree.trigger("spawn-late", "leaf");
    wait_until(
        || {
            snapshots(&tracker)
                .iter()
                .any(|row| row.kind == ProcessKind::Background && row.members.len() == 2)
        },
        "Background tree",
    );

    let id = snapshots(&tracker)
        .into_iter()
        .find(|row| row.kind == ProcessKind::Background)
        .expect("Background row")
        .id;
    tracker.stop_background(&id).await.expect("stop tree");
    wait_until(
        || snapshots(&tracker).iter().all(|row| row.id != id),
        "Background row to disappear",
    );
    let _ = fs::remove_file(tree.dir.join("pid-background"));
    let _ = fs::remove_file(tree.dir.join("pid-leaf"));
}

#[tokio::test]
#[cfg(any(windows, unix))]
async fn snapshot_answers_while_background_stop_is_waiting() {
    let (tree, tracker, _engine) = setup_engine().await;
    tracker.command_started(&owner(), "run-1", now_ms());
    tree.trigger("spawn-inside", "background");
    tracker.command_finished(&owner(), "run-1", now_ms());
    wait_until(
        || {
            snapshots(&tracker)
                .iter()
                .any(|row| row.kind == ProcessKind::Background)
        },
        "Background row",
    );
    let id = snapshots(&tracker)
        .into_iter()
        .find(|row| row.kind == ProcessKind::Background)
        .expect("Background row")
        .id;
    let stop = {
        let tracker = tracker.clone();
        let id = id.clone();
        tokio::spawn(async move { tracker.stop_background(&id).await })
    };
    tokio::task::yield_now().await;
    tokio::time::timeout(Duration::from_secs(1), async {
        tokio::task::spawn_blocking({
            let tracker = tracker.clone();
            move || tracker.snapshot()
        })
        .await
        .expect("snapshot task")
    })
    .await
    .expect("snapshot blocked behind stop")
    .expect("process snapshot");
    stop.await.expect("stop task").expect("Background stop");
}

#[tokio::test]
#[cfg(any(windows, unix))]
async fn concurrent_snapshots_keep_one_stoppable_background_id() {
    let (tree, tracker, _engine) = setup_engine().await;
    tracker.command_started(&owner(), "run-1", now_ms());
    tree.trigger("spawn-inside", "background");
    tracker.command_finished(&owner(), "run-1", now_ms());
    wait_until(
        || {
            snapshots(&tracker)
                .iter()
                .any(|row| row.kind == ProcessKind::Background)
        },
        "Background row before concurrent snapshots",
    );

    let ids = std::thread::scope(|scope| {
        let tracker = &tracker;
        let mut handles = Vec::new();
        for _ in 0..8 {
            handles.push(scope.spawn(move || {
                (0..25)
                    .map(|_| {
                        snapshots(tracker)
                            .into_iter()
                            .find(|row| row.kind == ProcessKind::Background)
                            .expect("Background row")
                            .id
                    })
                    .collect::<Vec<_>>()
            }));
        }
        handles
            .into_iter()
            .flat_map(|handle| handle.join().expect("snapshot thread"))
            .collect::<Vec<_>>()
    });
    assert!(!ids.is_empty(), "concurrent snapshots returned no IDs");
    let expected = &ids[0];
    assert!(
        ids.iter().all(|id| id == expected),
        "one Background row changed opaque ID between concurrent snapshots"
    );

    tracker
        .stop_background(expected)
        .await
        .expect("stable Background ID remains stoppable");
    wait_until(
        || {
            snapshots(&tracker)
                .iter()
                .all(|row| row.id.as_str() != expected)
        },
        "stopped Background row to disappear",
    );
    let _ = fs::remove_file(tree.dir.join("pid-background"));
}

#[tokio::test]
#[cfg(any(windows, unix))]
async fn stop_succeeds_after_a_descendant_has_exited() {
    let (tree, tracker, _engine) = setup_engine().await;
    tracker.command_started(&owner(), "run-1", now_ms());
    tree.trigger("spawn-inside", "background");
    tracker.command_finished(&owner(), "run-1", now_ms());
    tree.trigger("spawn-late", "leaf");
    wait_until(
        || {
            snapshots(&tracker)
                .iter()
                .any(|row| row.kind == ProcessKind::Background && row.members.len() == 2)
        },
        "Background tree",
    );
    let id = snapshots(&tracker)
        .into_iter()
        .find(|row| row.kind == ProcessKind::Background)
        .expect("Background row")
        .id;

    fs::write(tree.dir.join("exit-leaf"), b"").expect("request leaf exit");
    wait_until(
        || !tree.dir.join("pid-leaf").exists(),
        "leaf helper to exit before the identity preflight",
    );
    tracker
        .stop_background(&id)
        .await
        .expect("an exited descendant counts as stopped");
    wait_until(
        || snapshots(&tracker).iter().all(|row| row.id != id),
        "Background root to stop after its leaf exited",
    );
    let _ = fs::remove_file(tree.dir.join("pid-background"));
}

#[tokio::test]
#[cfg(any(windows, unix))]
async fn orderly_engine_end_keeps_background_until_the_child_ends() {
    let (tree, tracker, engine) = setup_engine().await;
    tracker.command_started(&owner(), "run-1", now_ms());
    tree.trigger("spawn-inside", "background");
    tracker.command_finished(&owner(), "run-1", now_ms());
    wait_for(
        &tree.dir.join("alive-background"),
        "Background helper heartbeat",
    );
    wait_until(
        || {
            snapshots(&tracker)
                .iter()
                .any(|row| row.kind == ProcessKind::Background)
        },
        "Background row before orderly engine end",
    );

    fs::write(tree.dir.join("exit-root"), b"").expect("end engine helper");
    wait_until(
        || !tree.dir.join("pid-root").exists(),
        "engine helper to exit orderly",
    );
    tracker.engine_ended(&engine);
    let id = snapshots(&tracker)
        .into_iter()
        .find(|row| row.kind == ProcessKind::Background)
        .expect("Background row after engine end")
        .id;
    assert!(
        snapshots(&tracker)
            .iter()
            .any(|row| row.kind == ProcessKind::Background && row.id == id),
        "orderly engine end removed its Background row"
    );

    fs::write(tree.dir.join("exit-background"), b"").expect("end Background helper");
    wait_until(
        || !tree.dir.join("pid-background").exists(),
        "Background helper to end",
    );
    wait_until(
        || snapshots(&tracker).iter().all(|row| row.id != id),
        "Background row to disappear after its child ends",
    );
}

#[tokio::test]
#[cfg(any(windows, unix))]
async fn ending_one_engine_preserves_another_engines_rows() {
    let tracker = Arc::new(SystemProcessTracker::new().expect("create process tracker"));
    let first_owner = owner();
    let second_owner = AgentProcessOwner {
        project_id: "project-b".into(),
        card_id: "card-b".into(),
    };
    let (first, first_engine) = Tree::start(&tracker, first_owner.clone()).await;
    let (second, _second_engine) = Tree::start(&tracker, second_owner.clone()).await;

    tracker.command_started(&first_owner, "first-run", now_ms());
    first.trigger("spawn-inside", "background");
    tracker.command_finished(&first_owner, "first-run", now_ms());
    tracker.command_started(&second_owner, "second-run", now_ms());
    second.trigger("spawn-inside", "background");
    tracker.command_finished(&second_owner, "second-run", now_ms());
    wait_until(
        || {
            snapshots(&tracker)
                .iter()
                .filter(|row| row.kind == ProcessKind::Background)
                .count()
                == 2
        },
        "two Background rows",
    );
    let second_id = snapshots(&tracker)
        .into_iter()
        .find(|row| row.kind == ProcessKind::Background && row.owner == second_owner)
        .expect("second Background row")
        .id;

    fs::write(first.dir.join("exit-root"), b"").expect("end first engine helper");
    wait_until(
        || !first.dir.join("pid-root").exists(),
        "first engine helper to end",
    );
    tracker.engine_ended(&first_engine);
    let first_id = snapshots(&tracker)
        .into_iter()
        .find(|row| row.kind == ProcessKind::Background && row.owner == first_owner)
        .expect("first Background row")
        .id;
    tracker
        .stop_background(&first_id)
        .await
        .expect("stop first engine Background");
    wait_until(
        || {
            let rows = snapshots(&tracker);
            rows.iter().all(|row| row.id != first_id)
                && rows
                    .iter()
                    .any(|row| row.kind == ProcessKind::Background && row.id == second_id)
        },
        "second engine row to remain unchanged after first engine ends",
    );
    let _ = fs::remove_file(first.dir.join("pid-background"));
}

#[test]
#[cfg(any(windows, unix))]
fn process_stop_action_protects_reused_pids() {
    use aic_agent::AgentProcessIdentity;
    use aic_host::{process_stop_action, ProcessStopAction};

    let stored = AgentProcessIdentity {
        pid: 123,
        started_ms: 100,
    };
    assert_eq!(
        process_stop_action(stored, Some(stored)),
        ProcessStopAction::Stop
    );
    assert_eq!(process_stop_action(stored, None), ProcessStopAction::Gone);
    assert_eq!(
        process_stop_action(
            stored,
            Some(AgentProcessIdentity {
                pid: 123,
                started_ms: 101,
            }),
        ),
        ProcessStopAction::NotOurs,
    );
}

#[tokio::test]
#[cfg(any(windows, unix))]
async fn unknown_background_id_cannot_stop_any_process() {
    let (_tree, tracker, _engine) = setup_engine().await;
    assert!(tracker
        .stop_background("opaque-id-not-owned-by-this-registry")
        .await
        .is_err());
}

#[tokio::test]
#[cfg(unix)]
async fn forced_engine_stop_terminates_the_process_group() {
    let (tree, tracker, engine) = setup_engine().await;
    tracker.command_started(&owner(), "run-1", now_ms());
    tree.trigger("spawn-inside", "background");
    tracker.command_finished(&owner(), "run-1", now_ms());
    tracker
        .force_stop_tree(&engine)
        .await
        .expect("force-stop process group");
    wait_until(
        || snapshots(&tracker).is_empty(),
        "whole Linux process group to stop",
    );
    let _ = fs::remove_file(tree.dir.join("pid-root"));
    let _ = fs::remove_file(tree.dir.join("pid-background"));
}

#[tokio::test]
#[cfg(windows)]
async fn forced_engine_stop_terminates_the_job_object() {
    let (tree, tracker, engine) = setup_engine().await;
    tracker.command_started(&owner(), "run-1", now_ms());
    tree.trigger("spawn-inside", "background");
    tracker.command_finished(&owner(), "run-1", now_ms());
    tracker
        .force_stop_tree(&engine)
        .await
        .expect("force-stop Windows Job Object");
    wait_until(
        || snapshots(&tracker).is_empty(),
        "whole Windows Job Object to stop",
    );
    let _ = fs::remove_file(tree.dir.join("pid-root"));
    let _ = fs::remove_file(tree.dir.join("pid-background"));
}

#[tokio::test]
#[cfg(windows)]
async fn dropping_job_handle_does_not_stop_background_process() {
    let (tree, tracker, _engine) = setup_engine().await;
    tracker.command_started(&owner(), "run-1", now_ms());
    tree.trigger("spawn-inside", "background");
    tracker.command_finished(&owner(), "run-1", now_ms());
    wait_for(
        &tree.dir.join("alive-background"),
        "Background helper heartbeat",
    );
    wait_until(
        || {
            snapshots(&tracker)
                .iter()
                .any(|row| row.kind == ProcessKind::Background)
        },
        "Background row before dropping the Job handle",
    );
    let row_id = snapshots(&tracker)
        .into_iter()
        .find(|row| row.kind == ProcessKind::Background)
        .expect("Background row")
        .id;
    drop(tracker);

    let verifier = Arc::new(SystemProcessTracker::new().expect("replacement tracker"));
    assert!(verifier.stop_background(&row_id).await.is_err());
    let alive = tree.dir.join("alive-background");
    let before = fs::read_to_string(&alive).expect("read background heartbeat");
    wait_until(
        || {
            fs::read_to_string(&alive)
                .map(|after| after != before)
                .unwrap_or(false)
        },
        "Background helper to keep running after the Job handle closes",
    );
}
