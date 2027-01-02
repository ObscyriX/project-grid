/*
 * Engine-install contract fixed by these tests.
 *
 * core/agent/src/lib.rs:
 *   pub struct NodeStatus {
 *       pub ok: bool,
 *       pub version: Option<String>,
 *       pub minimum: String,
 *       pub error: Option<String>,
 *   }
 *   pub struct EngineStatus {
 *       pub state: String,
 *       pub required_version: String,
 *       pub installed_version: Option<String>,
 *       pub node: NodeStatus,
 *       pub error: Option<String>,
 *   }
 *   pub struct EngineInstallResult { pub status: EngineStatus }
 *   #[async_trait] pub trait EngineAdministration: Send + Sync {
 *       async fn status(&self) -> Result<EngineStatus, AgentError>;
 *       async fn install(&self) -> Result<EngineInstallResult, AgentError>;
 *       async fn remove(&self) -> Result<(), AgentError>;
 *   }
 *   pub struct EngineLaunch {
 *       pub command: Vec<String>,
 *       pub env: Vec<(String, String)>,
 *   }
 *   pub trait EngineLaunchResolver: Send + Sync {
 *       fn resolve_launch(
 *           &self,
 *           root: &Path,
 *           is_local: bool,
 *           configured_command: Option<&[String]>,
 *       ) -> Result<EngineLaunch, AgentError>;
 *   }
 *
 * core/pi/src/install.rs and exports in core/pi/src/lib.rs:
 *   pub const PORTABLE_ENGINE_VERSION: &str = "1.12.0";
 *   pub async fn check_node(command: &[String]) -> NodeStatus;
 *   pub async fn verify_install(
 *       root: &Path,
 *       node_command: &[String],
 *   ) -> Result<String, AgentError>;
 *   pub fn portable_entry(root: &Path) -> Result<PathBuf, AgentError>;
 *   pub struct PiPortableEngine;
 *   impl PiPortableEngine {
 *       pub fn new(root: PathBuf) -> Self;
 *       pub fn with_commands(
 *           root: PathBuf,
 *           node_command: Vec<String>,
 *           install_command: Vec<String>,
 *       ) -> Self;
 *   }
 *   PiPortableEngine implements EngineAdministration.
 *
 * core/pi/src/engine.rs:
 *   PiEngine implements EngineLaunchResolver. Stand-ins are injected through
 *   PiPortableEngine::with_commands: the first vector is the complete command used as
 *   "node", and the second is the complete command used instead of the package installer.
 */

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use aic_agent::{EngineAdministration, EngineLaunchResolver};
use aic_pi::{
    check_node, portable_entry, verify_install, PiEngine, PiPortableEngine, PORTABLE_ENGINE_VERSION,
};

static NEXT_DIR: AtomicU64 = AtomicU64::new(1);

struct TestDir(PathBuf);

impl TestDir {
    fn new(label: &str) -> Self {
        let number = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let path = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!(
                "test-engine-install-{label}-{}-{number}",
                std::process::id()
            ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct StandIns {
    dir: TestDir,
    node: Vec<String>,
    install: Vec<String>,
}

impl StandIns {
    fn new(label: &str) -> Self {
        let dir = TestDir::new(label);
        let node = write_node_stand_in(dir.path());
        let install = write_install_stand_in(dir.path());
        std::fs::write(dir.path().join("node-version.txt"), "v22.19.0\n").unwrap();
        std::fs::write(dir.path().join("node-mode.txt"), "ok\n").unwrap();
        std::fs::write(dir.path().join("install-mode.txt"), "ok\n").unwrap();
        Self { dir, node, install }
    }

    fn root(&self) -> PathBuf {
        self.dir.path().join("home")
    }

    fn engine(&self) -> PiPortableEngine {
        PiPortableEngine::with_commands(self.root(), self.node.clone(), self.install.clone())
    }

    fn set_node_version(&self, version: &str) {
        std::fs::write(self.dir.path().join("node-version.txt"), version).unwrap();
    }

    fn set_node_mode(&self, mode: &str) {
        std::fs::write(self.dir.path().join("node-mode.txt"), mode).unwrap();
    }

    fn set_install_mode(&self, mode: &str) {
        std::fs::write(self.dir.path().join("install-mode.txt"), mode).unwrap();
    }

    fn install_args(&self) -> Vec<String> {
        let path = self.dir.path().join("install-args.txt");
        std::fs::read_to_string(path)
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    fn installed_file(&self, name: &str) -> PathBuf {
        self.root()
            .join("engine")
            .join("runtime")
            .join("node_modules")
            .join("@earendil-works")
            .join("pi-coding-agent")
            .join(name)
    }
}

#[cfg(unix)]
fn write_node_stand_in(dir: &Path) -> Vec<String> {
    let script = dir.join("node-stand-in.sh");
    let control = format!("'{}'", dir.to_string_lossy().replace('\'', "'\"'\"'"));
    std::fs::write(
        &script,
        format!(
            r#"#!/bin/sh
control={control}
mode=$(cat "$control/node-mode.txt")
if [ "$1" = "--version" ]; then
    if [ "$mode" = "missing" ]; then exit 127; fi
    cat "$control/node-version.txt"
    exit 0
fi
if [ "$mode" = "entry-fail" ]; then
    echo "stand-in launcher failed" >&2
    exit 8
fi
entry=$1
[ -f "$entry" ] || exit 7
echo "stand-in portable {version}"
"#,
            version = PORTABLE_ENGINE_VERSION,
            control = control,
        ),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    let mut permissions = std::fs::metadata(&script).unwrap().permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(&script, permissions).unwrap();
    vec!["sh".into(), script.to_string_lossy().into_owned()]
}

#[cfg(windows)]
fn write_node_stand_in(dir: &Path) -> Vec<String> {
    let script = dir.join("node-stand-in.ps1");
    let control = dir.to_string_lossy().replace('\'', "''");
    std::fs::write(
        &script,
        format!(
            r#"$control = '{control}'
$mode = (Get-Content "$control\node-mode.txt" -Raw).Trim()
if ($args.Count -gt 0 -and $args[0] -eq '--version') {{
    if ($mode -eq 'missing') {{ exit 127 }}
    Get-Content "$control\node-version.txt"
    exit 0
}}
if ($mode -eq 'entry-fail') {{
    [Console]::Error.WriteLine('stand-in launcher failed')
    exit 8
}}
if ($args.Count -eq 0 -or -not (Test-Path $args[0] -PathType Leaf)) {{ exit 7 }}
Write-Output 'stand-in portable {version}'
"#,
            version = PORTABLE_ENGINE_VERSION,
            control = control,
        ),
    )
    .unwrap();
    vec![
        "powershell.exe".into(),
        "-NoProfile".into(),
        "-NonInteractive".into(),
        "-ExecutionPolicy".into(),
        "Bypass".into(),
        "-File".into(),
        script.to_string_lossy().into_owned(),
    ]
}

#[cfg(unix)]
fn write_install_stand_in(dir: &Path) -> Vec<String> {
    let script = dir.join("install-stand-in.sh");
    let control = format!("'{}'", dir.to_string_lossy().replace('\'', "'\"'\"'"));
    std::fs::write(
        &script,
        format!(
            r#"#!/bin/sh
control={control}
: > "$control/install-args.txt"
for arg in "$@"; do printf '%s\n' "$arg" >> "$control/install-args.txt"; done
printf '%s\n' "${{NODE_OPTIONS-}}" > "$control/node-options.txt"
if [ "${{NODE_TLS_REJECT_UNAUTHORIZED+x}}" = x ]; then echo set; else echo unset; fi > "$control/tls-reject.txt"
mode=$(cat "$control/install-mode.txt")
if [ "$mode" = "block" ]; then
    while [ ! -f "$control/release.txt" ]; do sleep 0.02; done
fi
case "$mode" in
    command-fail) echo "registry command failed with EIO" >&2; exit 9 ;;
    certificate-fail) echo "@earendil-works/pi-coding-agent certificate: UNABLE_TO_GET_ISSUER_CERT_LOCALLY" >&2; exit 10 ;;
    network-fail) echo "registry request failed: ECONNRESET" >&2; exit 11 ;;
    disk-fail) echo "install failed: ENOSPC: no space left on device" >&2; exit 12 ;;
esac
prefix=
while [ "$#" -gt 0 ]; do
    if [ "$1" = "--prefix" ]; then shift; prefix=$1; fi
    shift
done
package="$prefix/node_modules/@earendil-works/pi-coding-agent"
mkdir -p "$package/custom"
version='{version}'
if [ "$mode" = "wrong-version" ]; then version='9.9.9'; fi
printf '{{"name":"@earendil-works/pi-coding-agent","version":"%s","bin":{{"pi":"custom/stand-in-entry.js"}}}}\n' "$version" > "$package/package.json"
if [ "$mode" != "missing-entry" ]; then
    printf 'stand-in entry\n' > "$package/custom/stand-in-entry.js"
fi
"#,
            version = PORTABLE_ENGINE_VERSION,
            control = control,
        ),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    let mut permissions = std::fs::metadata(&script).unwrap().permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(&script, permissions).unwrap();
    vec!["sh".into(), script.to_string_lossy().into_owned()]
}

#[cfg(windows)]
fn write_install_stand_in(dir: &Path) -> Vec<String> {
    let script = dir.join("install-stand-in.ps1");
    let control = dir.to_string_lossy().replace('\'', "''");
    std::fs::write(
        &script,
        format!(
            r#"$control = '{control}'
Set-Content "$control\install-args.txt" -Value @($args)
if ([string]::IsNullOrEmpty($env:NODE_OPTIONS)) {{
    Set-Content "$control\node-options.txt" -Value ''
}} else {{
    Set-Content "$control\node-options.txt" -Value $env:NODE_OPTIONS
}}
if (Test-Path Env:NODE_TLS_REJECT_UNAUTHORIZED) {{
    Set-Content "$control\tls-reject.txt" -Value 'set'
}} else {{
    Set-Content "$control\tls-reject.txt" -Value 'unset'
}}
$mode = (Get-Content "$control\install-mode.txt" -Raw).Trim()
if ($mode -eq 'block') {{
    while (-not (Test-Path "$control\release.txt")) {{ Start-Sleep -Milliseconds 20 }}
}}
switch ($mode) {{
    'command-fail' {{ [Console]::Error.WriteLine('registry command failed with EIO'); exit 9 }}
    'certificate-fail' {{ [Console]::Error.WriteLine('@earendil-works/pi-coding-agent certificate: UNABLE_TO_GET_ISSUER_CERT_LOCALLY'); exit 10 }}
    'network-fail' {{ [Console]::Error.WriteLine('registry request failed: ECONNRESET'); exit 11 }}
    'disk-fail' {{ [Console]::Error.WriteLine('install failed: ENOSPC: no space left on device'); exit 12 }}
}}
$prefixIndex = [Array]::IndexOf($args, '--prefix')
if ($prefixIndex -lt 0) {{ exit 20 }}
$prefix = $args[$prefixIndex + 1]
$package = Join-Path $prefix 'node_modules\@earendil-works\pi-coding-agent'
New-Item (Join-Path $package 'custom') -ItemType Directory -Force | Out-Null
$version = '{version}'
if ($mode -eq 'wrong-version') {{ $version = '9.9.9' }}
@{{ name = '@earendil-works/pi-coding-agent'; version = $version; bin = @{{ pi = 'custom/stand-in-entry.js' }} }} |
    ConvertTo-Json -Depth 5 |
    Set-Content (Join-Path $package 'package.json')
if ($mode -ne 'missing-entry') {{
    Set-Content (Join-Path $package 'custom\stand-in-entry.js') -Value 'stand-in entry'
}}
"#,
            version = PORTABLE_ENGINE_VERSION,
            control = control,
        ),
    )
    .unwrap();
    vec![
        "powershell.exe".into(),
        "-NoProfile".into(),
        "-NonInteractive".into(),
        "-ExecutionPolicy".into(),
        "Bypass".into(),
        "-File".into(),
        script.to_string_lossy().into_owned(),
    ]
}

fn assert_node_error(text: Option<&str>) {
    let error = text.expect("Node.js check has an explanation");
    assert!(error.to_ascii_lowercase().contains("node"), "{error:?}");
}

#[tokio::test]
async fn status_only_observes_and_reports_node_failures() {
    let stand_in = StandIns::new("status");
    let engine = stand_in.engine();

    let status = engine.status().await.expect("status");
    assert_eq!(status.state, "missing");
    assert_eq!(status.required_version, PORTABLE_ENGINE_VERSION);
    assert_eq!(status.installed_version, None);
    assert_eq!(status.error, None);
    assert!(
        stand_in.install_args().is_empty(),
        "status starts no install"
    );

    let missing = check_node(&["definitely-no-such-node-command-aic".into()]).await;
    assert!(!missing.ok);
    assert_eq!(missing.version, None);
    assert_node_error(missing.error.as_deref());

    for output in ["not-a-version\n", "v22\n", "v22.18.9\n"] {
        stand_in.set_node_version(output);
        let node = check_node(&stand_in.node).await;
        assert!(!node.ok, "{output:?}");
        assert_node_error(node.error.as_deref());
    }

    for output in ["v22.19.0\n", "v22.19.1\n", "v23.0.0\n", "v26.0.0\n"] {
        stand_in.set_node_version(output);
        let node = check_node(&stand_in.node).await;
        assert!(node.ok, "{output:?}: {:?}", node.error);
        assert_eq!(node.minimum, "22.19.0");
        assert_eq!(node.error, None);
    }
}

#[tokio::test]
async fn a_successful_install_is_pinned_safe_and_read_from_package_metadata() {
    let stand_in = StandIns::new("success");
    let engine = stand_in.engine();
    let result = engine.install().await.expect("install finishes");
    assert_eq!(result.status.state, "ready");
    assert_eq!(
        result.status.installed_version.as_deref(),
        Some(PORTABLE_ENGINE_VERSION)
    );
    assert_eq!(result.status.error, None);

    let staging = stand_in.root().join("engine").join(".installing");
    assert_eq!(
        stand_in.install_args(),
        [
            "install".to_string(),
            "--ignore-scripts".to_string(),
            "--prefix".to_string(),
            staging.to_string_lossy().into_owned(),
            format!(
                "@earendil-works/pi-coding-agent@{}",
                PORTABLE_ENGINE_VERSION
            ),
        ]
    );
    let joined = stand_in.install_args().join(" ");
    assert!(!joined.split_whitespace().any(|arg| arg == "-g"));
    assert!(!joined.contains("strict-ssl"));
    assert!(!joined.contains('~'));
    assert!(!joined.contains('^'));

    let options = std::fs::read_to_string(stand_in.dir.path().join("node-options.txt")).unwrap();
    assert!(
        options
            .split_whitespace()
            .any(|word| word == "--use-system-ca"),
        "{options:?}"
    );
    assert_eq!(
        std::fs::read_to_string(stand_in.dir.path().join("tls-reject.txt"))
            .unwrap()
            .trim(),
        "unset"
    );

    let entry = portable_entry(&stand_in.root()).expect("bin entry");
    assert_eq!(entry, stand_in.installed_file("custom/stand-in-entry.js"));
    assert!(entry.is_absolute(), "{}", entry.display());
    assert!(entry.is_file());
    assert!(!entry.to_string_lossy().contains(".bin"));
    assert_eq!(
        verify_install(&stand_in.root(), &stand_in.node)
            .await
            .expect("installed copy verifies"),
        PORTABLE_ENGINE_VERSION
    );

    let launch = PiEngine
        .resolve_launch(&stand_in.root(), true, None)
        .expect("ready portable launch");
    assert_eq!(
        launch.command,
        ["node".to_string(), entry.to_string_lossy().into_owned()]
    );
    assert_eq!(
        launch.env,
        [(
            "PI_CODING_AGENT_DIR".to_string(),
            stand_in
                .root()
                .join("engine")
                .join("agent")
                .to_string_lossy()
                .into_owned(),
        )]
    );
}

#[tokio::test]
async fn an_unproven_install_ends_failed() {
    for (name, mode) in [
        ("wrong-version", "wrong-version"),
        ("missing-entry", "missing-entry"),
        ("entry-fails", "entry-fails"),
    ] {
        let stand_in = StandIns::new(name);
        stand_in.set_install_mode(mode);
        if mode == "entry-fails" {
            stand_in.set_node_mode("entry-fail");
        }
        let result = stand_in
            .engine()
            .install()
            .await
            .expect("verification failure is a status");
        assert_eq!(result.status.state, "failed", "{mode}");
        assert!(
            !result.status.error.as_deref().unwrap_or("").is_empty(),
            "{mode}"
        );
    }
}

#[tokio::test]
async fn a_failed_reinstall_keeps_the_ready_copy_and_sanitizes_only_its_cause() {
    for (mode, cause) in [
        ("command-fail", "EIO"),
        ("certificate-fail", "UNABLE_TO_GET_ISSUER_CERT_LOCALLY"),
        ("network-fail", "ECONNRESET"),
        ("disk-fail", "ENOSPC"),
    ] {
        let stand_in = StandIns::new(mode);
        let engine = stand_in.engine();
        let first = engine.install().await.expect("first install");
        assert_eq!(first.status.state, "ready");
        let entry = portable_entry(&stand_in.root()).expect("entry");
        std::fs::write(&entry, "original ready copy\n").unwrap();

        stand_in.set_install_mode(mode);
        let failed = engine.install().await.expect("failed result is reported");
        assert_eq!(failed.status.state, "failed", "{mode}");
        let error = failed.status.error.as_deref().unwrap_or("");
        assert!(error.contains(cause), "{mode}: {error:?}");
        assert!(
            !error.contains("@earendil-works/pi-coding-agent"),
            "{mode}: {error:?}"
        );

        assert_eq!(
            verify_install(&stand_in.root(), &stand_in.node)
                .await
                .expect("previous copy remains usable"),
            PORTABLE_ENGINE_VERSION
        );
        assert_eq!(
            std::fs::read_to_string(portable_entry(&stand_in.root()).unwrap()).unwrap(),
            "original ready copy\n"
        );
    }
}

#[tokio::test]
async fn removal_keeps_the_isolated_agent_folder() {
    let stand_in = StandIns::new("remove");
    let engine = stand_in.engine();
    engine.install().await.expect("installed");

    let agent = stand_in.root().join("engine").join("agent");
    std::fs::create_dir_all(&agent).unwrap();
    std::fs::write(agent.join("sign-in.json"), "keep me").unwrap();
    engine.remove().await.expect("remove");

    assert!(
        !stand_in.root().join("engine").join("runtime").exists(),
        "the runtime is removed"
    );
    assert_eq!(
        std::fs::read_to_string(agent.join("sign-in.json")).unwrap(),
        "keep me"
    );
    assert_eq!(engine.status().await.unwrap().state, "missing");
}

#[tokio::test]
async fn resolution_prefers_human_then_local_portable_then_path() {
    let stand_in = StandIns::new("resolution");
    let engine = stand_in.engine();
    engine.install().await.expect("portable is ready");
    let root = stand_in.root();
    let entry = portable_entry(&root).unwrap();

    let human = vec!["human-engine".to_string(), "--flag".to_string()];
    let local_human = PiEngine
        .resolve_launch(&root, true, Some(&human))
        .expect("human command resolves");
    assert_eq!(local_human.command, human);
    assert!(local_human.env.is_empty());

    let local_portable = PiEngine
        .resolve_launch(&root, true, None)
        .expect("portable resolves");
    assert_eq!(
        local_portable.command,
        vec!["node".to_string(), entry.to_string_lossy().into_owned()]
    );
    assert_eq!(
        local_portable.env,
        [(
            "PI_CODING_AGENT_DIR".to_string(),
            root.join("engine")
                .join("agent")
                .to_string_lossy()
                .into_owned(),
        )]
    );

    let remote = PiEngine
        .resolve_launch(&root, false, None)
        .expect("remote PATH command");
    assert_eq!(remote.command, ["pi".to_string()]);
    assert!(
        remote.env.is_empty(),
        "a remote card gets no local portable env"
    );

    let remote_command = vec!["remote-command".to_string()];
    let remote_configured = PiEngine
        .resolve_launch(&root, false, Some(&remote_command))
        .expect("remote configured command");
    assert_eq!(remote_configured.command, remote_command);
    assert!(remote_configured.env.is_empty());

    let without_portable = TestDir::new("path-only");
    let path = PiEngine
        .resolve_launch(without_portable.path(), true, None)
        .expect("PATH fallback");
    assert_eq!(path.command, ["pi".to_string()]);
    assert!(path.env.is_empty());
}
