use aic_host::{
    ssh_home_command, ssh_list_dirs_command, ssh_mkdir_command, ssh_read_command, ssh_wrap, ssh_write_commands, Host,
    HostCommand, HostError, LocalHost, Os, SshHost, SshTarget,
};
use tempfile::TempDir;

fn linux() -> SshTarget {
    SshTarget { host: "dev@build-box".into(), os: Os::Linux }
}

fn windows() -> SshTarget {
    SshTarget { host: "winbox".into(), os: Os::Windows }
}

fn pi(cwd: &str, env: &[(&str, &str)], extra: &[&str]) -> HostCommand {
    let mut args = vec!["--mode".to_string(), "rpc".to_string()];
    args.extend(extra.iter().map(|a| a.to_string()));
    HostCommand {
        program: "pi".into(),
        args,
        cwd: Some(cwd.into()),
        env: env.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
    }
}

fn ssh(host: &str, remote: &str) -> HostCommand {
    HostCommand {
        program: "ssh".into(),
        args: vec!["-T".into(), "-o".into(), "BatchMode=yes".into(), host.into(), remote.into()],
        cwd: None,
        env: Vec::new(),
    }
}

#[test]
fn os_names() {
    assert_eq!(Os::parse("linux"), Ok(Os::Linux));
    assert_eq!(Os::parse("Windows"), Ok(Os::Windows));
    assert!(Os::parse("plan9").is_err());
}

#[test]
fn linux_commands_are_single_quoted() {
    let wrapped = ssh_wrap(&pi("/home/dev/my repo", &[], &["--session-id", "card-1"]), &linux()).unwrap();
    assert_eq!(
        wrapped,
        ssh(
            "dev@build-box",
            "cd '/home/dev/my repo' && exec 'pi' '--mode' 'rpc' '--session-id' 'card-1'"
        )
    );
}

#[test]
fn linux_environment_and_quotes_are_escaped() {
    let wrapped = ssh_wrap(&pi("/w", &[("KEY", "it's $HOME")], &["a'b"]), &linux()).unwrap();
    assert_eq!(
        wrapped.args[4],
        "cd '/w' && exec env 'KEY=it'\\''s $HOME' 'pi' '--mode' 'rpc' 'a'\\''b'"
    );
}

#[test]
fn a_command_without_a_folder_has_no_cd() {
    let mut cmd = pi("/w", &[], &[]);
    cmd.cwd = None;
    assert_eq!(ssh_wrap(&cmd, &linux()).unwrap().args[4], "exec 'pi' '--mode' 'rpc'");
    assert_eq!(ssh_wrap(&cmd, &windows()).unwrap().args[4], "\"pi\" \"--mode\" \"rpc\"");
}

#[test]
fn windows_commands_are_double_quoted_for_cmd() {
    let wrapped = ssh_wrap(
        &pi("C:\\Users\\dev\\my repo", &[("KEY", "value 1")], &["--session-dir", "C:\\chats"]),
        &windows(),
    )
    .unwrap();
    assert_eq!(
        wrapped,
        ssh(
            "winbox",
            "cd /d \"C:\\Users\\dev\\my repo\" && set \"KEY=value 1\" && \"pi\" \"--mode\" \"rpc\" \"--session-dir\" \"C:\\chats\""
        )
    );
}

#[test]
fn text_that_cannot_be_quoted_is_refused() {
    for bad in ["say \"hi\"", "100%", "a&b", "a|b", "a^b", "a<b", "a>b", "two\nlines"] {
        let cmd = pi("C:\\w", &[], &[bad]);
        assert!(
            matches!(ssh_wrap(&cmd, &windows()), Err(HostError::Unsafe(_))),
            "{bad:?} should be refused for Windows"
        );
    }
    assert!(matches!(ssh_wrap(&pi("/w", &[], &["two\nlines"]), &linux()), Err(HostError::Unsafe(_))));
    assert!(matches!(ssh_wrap(&pi("/w", &[("BAD NAME", "x")], &[]), &linux()), Err(HostError::Unsafe(_))));
    assert!(ssh_wrap(&pi("/w", &[], &["a&b|c \"q\" 100%"]), &linux()).is_ok());

    let mut dashed = linux();
    dashed.host = "-oProxyCommand=evil".into();
    assert!(matches!(ssh_wrap(&pi("/w", &[], &[]), &dashed), Err(HostError::Unsafe(_))));
}

#[test]
fn reading_a_remote_file() {
    assert_eq!(
        ssh_read_command("/home/dev/.aic/it's/plan.md", &linux()).unwrap(),
        ssh(
            "dev@build-box",
            "if [ -f '/home/dev/.aic/it'\\''s/plan.md' ]; then cat -- '/home/dev/.aic/it'\\''s/plan.md'; else exit 3; fi"
        )
    );
    assert_eq!(
        ssh_read_command("C:\\Users\\dev\\.aic\\plan.md", &windows()).unwrap(),
        ssh(
            "winbox",
            "if exist \"C:\\Users\\dev\\.aic\\plan.md\" (type \"C:\\Users\\dev\\.aic\\plan.md\") else (exit /b 3)"
        )
    );
}

#[test]
fn writing_a_remote_file_makes_the_folder_then_copies() {
    let steps = ssh_write_commands("C:\\tmp\\up.txt", "/home/dev/.aic/cards/main/prompt.md", &linux()).unwrap();
    assert_eq!(steps.len(), 2);
    assert_eq!(steps[0], ssh("dev@build-box", "mkdir -p -- '/home/dev/.aic/cards/main'"));
    assert_eq!(steps[1].program, "scp");
    assert_eq!(
        steps[1].args,
        ["-q", "-B", "C:\\tmp\\up.txt", "dev@build-box:/home/dev/.aic/cards/main/prompt.md"]
    );

    let steps = ssh_write_commands("/tmp/up.txt", "C:\\Users\\dev\\.aic\\prompt.md", &windows()).unwrap();
    assert_eq!(steps[0], ssh("winbox", "if not exist \"C:\\Users\\dev\\.aic\" mkdir \"C:\\Users\\dev\\.aic\""));
    assert_eq!(steps[1].args, ["-q", "-B", "/tmp/up.txt", "winbox:C:/Users/dev/.aic/prompt.md"]);
}

#[test]
fn asking_for_the_home_folder() {
    assert_eq!(ssh_home_command(&linux()), ssh("dev@build-box", "printf %s \"$HOME\""));
    assert_eq!(ssh_home_command(&windows()), ssh("winbox", "echo %USERPROFILE%"));
}

#[test]
fn paths_are_joined_the_way_the_device_writes_them() {
    let on_linux = SshHost { target: linux() };
    assert_eq!(on_linux.join("/home/dev", &[".aic", "projects", "p"]), "/home/dev/.aic/projects/p");
    assert_eq!(on_linux.join("/home/dev/", &["x"]), "/home/dev/x");
    let on_windows = SshHost { target: windows() };
    assert_eq!(on_windows.join("C:\\Users\\dev", &[".aic", "p"]), "C:\\Users\\dev\\.aic\\p");
    assert_eq!(on_linux.label(), "dev@build-box");
    assert_eq!(LocalHost.label(), "local");

    let local = LocalHost.join("base", &["a", "b"]);
    assert_eq!(std::path::PathBuf::from(local), std::path::Path::new("base").join("a").join("b"));
}

#[test]
fn ssh_host_wraps_and_local_host_does_not() {
    let cmd = pi("/w", &[], &[]);
    assert_eq!(LocalHost.wrap(cmd.clone()), Ok(cmd.clone()));
    assert_eq!(SshHost { target: linux() }.wrap(cmd.clone()), ssh_wrap(&cmd, &linux()));
}

#[tokio::test]
async fn local_files_are_read_and_written() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("deep").join("er").join("plan.md");
    let path = path.to_string_lossy().into_owned();

    assert_eq!(LocalHost.read_file(&path).await, Ok(None));
    LocalHost.write_file(&path, "- [ ] one\n").await.unwrap();
    assert_eq!(LocalHost.read_file(&path).await, Ok(Some("- [ ] one\n".to_string())));
    LocalHost.write_file(&path, "changed").await.unwrap();
    assert_eq!(LocalHost.read_file(&path).await, Ok(Some("changed".to_string())));

    let home = LocalHost.home().await.unwrap();
    assert!(std::path::Path::new(&home).is_dir());
}

#[tokio::test]
async fn an_unreachable_ssh_host_fails_without_hanging() {
    let host = SshHost { target: SshTarget { host: "aic-test-no-such-host.invalid".into(), os: Os::Linux } };
    let read = tokio::time::timeout(std::time::Duration::from_secs(60), host.read_file("/tmp/x")).await;
    assert!(matches!(read, Ok(Err(HostError::Failed(_)))));
}

#[test]
fn listing_the_folders_in_a_remote_folder() {
    assert_eq!(
        ssh_list_dirs_command("/home/dev/it's/scripts", &linux()).unwrap(),
        ssh(
            "dev@build-box",
            "if [ -d '/home/dev/it'\\''s/scripts' ]; then cd '/home/dev/it'\\''s/scripts' && for d in */; do if [ -d \"$d\" ]; then printf '%s\\n' \"${d%/}\"; fi; done; fi"
        )
    );
    assert_eq!(
        ssh_list_dirs_command("C:\\Users\\dev\\.aic\\scripts", &windows()).unwrap(),
        ssh(
            "winbox",
            "if exist \"C:\\Users\\dev\\.aic\\scripts\" dir /b /ad \"C:\\Users\\dev\\.aic\\scripts\""
        )
    );
    assert!(matches!(ssh_list_dirs_command("C:\\a&b", &windows()), Err(HostError::Unsafe(_))));
}

#[tokio::test]
async fn local_folders_are_listed_and_a_missing_one_is_empty() {
    let dir = TempDir::new().unwrap();
    for name in ["beta", "Alpha", "gamma"] {
        std::fs::create_dir(dir.path().join(name)).unwrap();
    }
    std::fs::write(dir.path().join("a-file.txt"), "x").unwrap();
    let path = dir.path().to_string_lossy().into_owned();

    assert_eq!(LocalHost.list_dirs(&path).await, Ok(vec!["Alpha".to_string(), "beta".to_string(), "gamma".to_string()]));
    let missing = dir.path().join("nope").to_string_lossy().into_owned();
    assert_eq!(LocalHost.list_dirs(&missing).await, Ok(Vec::new()));
}

#[test]
fn remote_folder_creation_commands() {
    assert_eq!(
        ssh_mkdir_command("/home/dev/.aic/it's/work", &linux()).unwrap(),
        ssh("dev@build-box", "mkdir -p -- '/home/dev/.aic/it'\\''s/work'")
    );
    assert_eq!(
        ssh_mkdir_command("C:\\Users\\dev\\.aic\\work", &windows()).unwrap(),
        ssh(
            "winbox",
            "if not exist \"C:\\Users\\dev\\.aic\\work\" mkdir \"C:\\Users\\dev\\.aic\\work\""
        )
    );
    assert!(matches!(
        ssh_mkdir_command("C:\\a&b", &windows()),
        Err(HostError::Unsafe(_))
    ));
}

#[tokio::test]
async fn local_ensure_dir_creates_missing_parents() {
    let dir = TempDir::new().unwrap();
    let target = dir.path().join("projects").join("demo").join("work");
    let target_str = target.to_string_lossy().into_owned();

    assert!(!target.exists());
    LocalHost.ensure_dir(&target_str).await.unwrap();
    assert!(target.is_dir());
    LocalHost.ensure_dir(&target_str).await.unwrap();
    assert!(target.is_dir());
}
