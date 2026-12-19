use std::fs;
use std::path::Path;
use std::process::Command;

use aic_vcs::{ChangedFile, Git, VcsError};
use tempfile::TempDir;

fn repo() -> (TempDir, Git) {
    let dir = TempDir::new().unwrap();
    let git = Git::new(dir.path());
    git.init().unwrap();
    (dir, git)
}

fn bare_remote() -> TempDir {
    let dir = TempDir::new().unwrap();
    let ok = Command::new("git")
        .args(["init", "--bare", "--quiet"])
        .arg(dir.path())
        .status()
        .unwrap()
        .success();
    assert!(ok);
    dir
}

fn url(dir: &TempDir) -> String {
    dir.path().to_string_lossy().replace('\\', "/")
}

fn write(dir: &Path, name: &str, text: &str) {
    fs::write(dir.join(name), text).unwrap();
}

fn changed(path: &str, state: &str) -> ChangedFile {
    ChangedFile { path: path.into(), state: state.into() }
}

#[test]
fn git_is_available_here() {
    assert!(Git::available());
}

#[test]
fn a_plain_folder_is_not_a_repo() {
    let dir = TempDir::new().unwrap();
    let git = Git::new(dir.path());
    assert!(!git.is_repo());
    let status = git.status().unwrap();
    assert!(!status.is_repo);
    assert!(status.changed.is_empty());
    assert_eq!(git.commit("x"), Err(VcsError::NotARepo));
    assert_eq!(git.push(), Err(VcsError::NotARepo));
}

#[test]
fn init_makes_a_repo_and_is_safe_to_repeat() {
    let (_dir, git) = repo();
    assert!(git.is_repo());
    git.init().unwrap();
    let status = git.status().unwrap();
    assert!(status.is_repo);
    assert_eq!(status.remote, None);
    assert_eq!((status.ahead, status.behind), (None, None));
}

#[test]
fn status_lists_new_modified_and_deleted_files() {
    let (dir, git) = repo();
    write(dir.path(), "keep.md", "one");
    write(dir.path(), "gone.md", "one");
    fs::create_dir(dir.path().join("sub dir")).unwrap();
    write(&dir.path().join("sub dir"), "inner.md", "one");

    let mut first = git.status().unwrap().changed;
    first.sort_by(|a, b| a.path.cmp(&b.path));
    assert_eq!(
        first,
        [changed("gone.md", "new"), changed("keep.md", "new"), changed("sub dir/inner.md", "new")]
    );

    let hash = git.commit("first").unwrap();
    assert!(hash.len() >= 7 && hash.chars().all(|c| c.is_ascii_hexdigit()));
    let clean = git.status().unwrap();
    assert!(clean.changed.is_empty());
    assert!(clean.branch.is_some());

    write(dir.path(), "keep.md", "two");
    fs::remove_file(dir.path().join("gone.md")).unwrap();
    let mut second = git.status().unwrap().changed;
    second.sort_by(|a, b| a.path.cmp(&b.path));
    assert_eq!(second, [changed("gone.md", "deleted"), changed("keep.md", "modified")]);
}

#[test]
fn committing_nothing_is_reported() {
    let (dir, git) = repo();
    assert_eq!(git.commit("empty"), Err(VcsError::NothingToCommit));
    write(dir.path(), "a.md", "one");
    git.commit("first").unwrap();
    assert_eq!(git.commit("again"), Err(VcsError::NothingToCommit));
    assert!(matches!(git.commit("  "), Err(VcsError::Failed(_))));
}

#[test]
fn ignored_files_are_not_committed() {
    let (dir, git) = repo();
    write(dir.path(), ".gitignore", "chats/\n");
    fs::create_dir(dir.path().join("chats")).unwrap();
    write(&dir.path().join("chats"), "log.jsonl", "{}");
    let status = git.status().unwrap();
    assert_eq!(status.changed, [changed(".gitignore", "new")]);
}

#[test]
fn remote_actions_need_a_remote() {
    let (dir, git) = repo();
    write(dir.path(), "a.md", "one");
    git.commit("first").unwrap();
    assert_eq!(git.push(), Err(VcsError::NoRemote));
    assert_eq!(git.fetch(), Err(VcsError::NoRemote));
    assert_eq!(git.pull(), Err(VcsError::NoRemote));
}

#[test]
fn push_clone_fetch_and_pull_round_trip() {
    let remote = bare_remote();
    let (dir, git) = repo();
    write(dir.path(), "a.md", "one");
    git.commit("first").unwrap();

    git.set_remote(&url(&remote)).unwrap();
    assert_eq!(git.status().unwrap().remote, Some(url(&remote)));
    git.set_remote(&url(&remote)).unwrap();
    git.push().unwrap();
    let pushed = git.status().unwrap();
    assert_eq!((pushed.ahead, pushed.behind), (Some(0), Some(0)));

    let other_dir = TempDir::new().unwrap();
    let other_path = other_dir.path().join("copy");
    let other = Git::clone_into(&url(&remote), &other_path).unwrap();
    assert!(other.is_repo());
    assert_eq!(fs::read_to_string(other_path.join("a.md")).unwrap(), "one");

    write(&other_path, "b.md", "from the other side");
    other.commit("second").unwrap();
    assert_eq!(other.status().unwrap().ahead, Some(1));
    other.push().unwrap();

    git.fetch().unwrap();
    let behind = git.status().unwrap();
    assert_eq!((behind.ahead, behind.behind), (Some(0), Some(1)));
    git.pull().unwrap();
    assert_eq!(fs::read_to_string(dir.path().join("b.md")).unwrap(), "from the other side");
    assert_eq!(git.status().unwrap().behind, Some(0));
}

#[test]
fn pull_refuses_when_both_sides_have_moved() {
    let remote = bare_remote();
    let (dir, git) = repo();
    write(dir.path(), "a.md", "one");
    git.commit("first").unwrap();
    git.set_remote(&url(&remote)).unwrap();
    git.push().unwrap();

    let other_dir = TempDir::new().unwrap();
    let other_path = other_dir.path().join("copy");
    let other = Git::clone_into(&url(&remote), &other_path).unwrap();
    write(&other_path, "b.md", "theirs");
    other.commit("theirs").unwrap();
    other.push().unwrap();

    write(dir.path(), "c.md", "mine");
    git.commit("mine").unwrap();

    assert!(matches!(git.pull(), Err(VcsError::Failed(_))));
    assert!(matches!(git.push(), Err(VcsError::Failed(_))));
    assert!(!dir.path().join("b.md").exists());
    let status = git.status().unwrap();
    assert_eq!((status.ahead, status.behind), (Some(1), Some(1)));
    assert!(status.changed.is_empty(), "a refused pull leaves no half-done merge");
}

#[test]
fn clone_of_a_bad_address_fails() {
    let dest = TempDir::new().unwrap();
    assert!(matches!(
        Git::clone_into("no-such-place/at-all.git", &dest.path().join("x")),
        Err(VcsError::Failed(_))
    ));
}
