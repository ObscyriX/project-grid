use std::env;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use aic_debug::DebugLog;
use aic_pi::{build_command, EventKind, PiSession, SessionSpec};
use aic_server::{serve, Runtime, RuntimeOptions, ServeOptions};
use aic_store::Store;
use tokio::time::{timeout, Instant};

#[tokio::main]
async fn main() {
    if let Err(message) = run().await {
        let code = if message.starts_with("usage:") { 2 } else { 1 };
        eprintln!("aic-server: {message}");
        std::process::exit(code);
    }
}

async fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let first = args.next();
    if matches!(first.as_deref(), Some("--help" | "-h")) {
        print_help();
        return Ok(());
    }
    if first.as_deref() == Some("check") {
        return check(args.collect()).await;
    }
    server(first.into_iter().chain(args)).await
}

async fn server(arguments: impl Iterator<Item = String>) -> Result<(), String> {
    let mut arguments = arguments.peekable();
    let mut port = 8790_u16;
    let mut root = Store::default_root();
    let mut ui = None;
    let mut lan = None;
    let mut debug_dir = None;
    let mut engine_command = vec!["pi".to_string()];
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--port" => {
                port = next(&mut arguments, "--port")?
                    .parse()
                    .map_err(|_| usage("--port needs a number"))?;
            }
            "--root" => root = PathBuf::from(next(&mut arguments, "--root")?),
            "--ui" => ui = Some(PathBuf::from(next(&mut arguments, "--ui")?)),
            "--lan" => lan = Some(true),
            "--no-lan" => lan = Some(false),
            "--debug-dir" => debug_dir = Some(PathBuf::from(next(&mut arguments, "--debug-dir")?)),
            "--engine-command" => {
                engine_command = command_arguments(&mut arguments)?;
                if engine_command.is_empty() {
                    return Err(usage("--engine-command needs a command"));
                }
            }
            _ => return Err(usage(format!("unknown argument: {argument}"))),
        }
    }

    let store = Arc::new(Store::new(root.clone()));
    let mut options = RuntimeOptions::with_pi(engine_command);
    if let Some(dir) = debug_dir {
        let debug = DebugLog::start(&dir, true)
            .map_err(|error| format!("could not start debug log in {}: {error}", dir.display()))?;
        if let Some(run_dir) = debug.run_dir() {
            eprintln!("debug log: {}", run_dir.display());
        }
        options.debug = debug;
    }
    let runtime = Runtime::new(store, options);
    let handle = serve(
        runtime,
        ServeOptions {
            addr: format!("127.0.0.1:{port}")
                .parse()
                .map_err(|error| format!("invalid listen address: {error}"))?,
            token: None,
            ui_dir: ui,
            info_dir: Some(root),
            lan,
            lan_addrs: None,
        },
    )
    .await
    .map_err(|error| format!("could not listen on port {port}: {error}"))?;
    println!("http://{}/?token={}", handle.addr, handle.token);
    let lan_urls = handle.lan_urls().await;
    for url in &lan_urls {
        println!("{url}/?token={}", handle.token);
    }
    if !lan_urls.is_empty() {
        eprintln!("warning: network access uses unencrypted HTTP; anyone watching the network can take the token");
    }
    tokio::signal::ctrl_c()
        .await
        .map_err(|error| format!("could not wait for Ctrl+C: {error}"))?;
    handle.shutdown().await;
    Ok(())
}

async fn check(arguments: Vec<String>) -> Result<(), String> {
    let mut index = 0;
    let mut engine_command = vec!["pi".to_string()];
    let mut model = None;
    let mut out = PathBuf::from("pi-check.jsonl");
    while index < arguments.len() {
        match arguments[index].as_str() {
            "--engine-command" => {
                index += 1;
                let start = index;
                while index < arguments.len() && !arguments[index].starts_with("--") {
                    index += 1;
                }
                engine_command = arguments[start..index].to_vec();
                if engine_command.is_empty() {
                    return Err(usage("--engine-command needs a command"));
                }
            }
            "--model" => {
                index += 1;
                model = Some(
                    arguments
                        .get(index)
                        .ok_or_else(|| usage("--model needs a value"))?
                        .clone(),
                );
                index += 1;
            }
            "--out" => {
                index += 1;
                out = PathBuf::from(
                    arguments
                        .get(index)
                        .ok_or_else(|| usage("--out needs a path"))?
                        .clone(),
                );
                index += 1;
            }
            value => return Err(usage(format!("unknown argument: {value}"))),
        }
    }

    if let Some(parent) = out.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    static NEXT_CHECK: AtomicU64 = AtomicU64::new(1);
    let session_dir = env::temp_dir().join(format!(
        "aic-check-{}-{}",
        std::process::id(),
        NEXT_CHECK.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&session_dir).map_err(|error| error.to_string())?;
    let command = build_command(&SessionSpec {
        pi_command: engine_command,
        working_dir: env::current_dir().map_err(|error| error.to_string())?,
        session_id: "aic-check".to_string(),
        session_dir: session_dir.clone(),
        model,
        tools: None,
        thinking: None,
        system_prompt_file: None,
        replace_system_prompt: false,
        skill_dirs: Vec::new(),
        env: Vec::new(),
    })
    .map_err(|error| error.to_string())?;
    let (session, mut events) = PiSession::start(command)
        .await
        .map_err(|error| error.to_string())?;
    session
        .prompt("Reply with one word: ready")
        .await
        .map_err(|error| error.to_string())?;

    let mut file = std::fs::File::create(&out).map_err(|error| error.to_string())?;
    let deadline = Instant::now() + Duration::from_secs(120);
    let result = timeout(Duration::from_secs(120), async {
        while let Some(event) = events.recv().await {
            match event.kind {
                EventKind::Pi(record) => {
                    let settled =
                        record.get("type").and_then(|kind| kind.as_str()) == Some("agent_settled");
                    writeln!(file, "{}", record).map_err(|error| error.to_string())?;
                    file.flush().map_err(|error| error.to_string())?;
                    if settled {
                        return Ok(());
                    }
                }
                EventKind::BadRecord(text) => {
                    return Err(format!("engine sent an invalid record: {text}"));
                }
                EventKind::Exited { code, stderr_tail } => {
                    return Err(format!(
                        "engine exited before settling (code {code:?}): {stderr_tail}"
                    ));
                }
            }
            if Instant::now() >= deadline {
                return Err("timed out waiting for agent_settled".to_string());
            }
        }
        Err("engine stopped before agent_settled".to_string())
    })
    .await
    .map_err(|_| "timed out waiting for agent_settled".to_string())?;

    let stop = session.stop(Duration::from_secs(2)).await;
    let _ = std::fs::remove_dir_all(&session_dir);
    result?;
    stop.map_err(|error| error.to_string())?;
    Ok(())
}

fn next(
    arguments: &mut std::iter::Peekable<impl Iterator<Item = String>>,
    option: &str,
) -> Result<String, String> {
    arguments
        .next()
        .ok_or_else(|| usage(format!("{option} needs a value")))
}

fn command_arguments(
    arguments: &mut std::iter::Peekable<impl Iterator<Item = String>>,
) -> Result<Vec<String>, String> {
    let mut command = Vec::new();
    while arguments
        .peek()
        .is_some_and(|argument| !argument.starts_with("--"))
    {
        command.push(arguments.next().expect("peeked argument"));
    }
    Ok(command)
}

fn usage(message: impl Into<String>) -> String {
    format!("usage: {}; run aic-server --help for help", message.into())
}

fn print_help() {
    println!(
        r#"Usage:
  aic-server [--port N] [--root DIR] [--ui DIR] [--lan | --no-lan] [--debug-dir DIR] [--engine-command CMD...]
  aic-server check [--engine-command CMD...] [--model M] [--out FILE]

Options:
  --port N                  Listening port (default 8790)
  --root DIR                Store root (default: the aic store root)
  --ui DIR                  Built UI folder
  --lan                     Allow other devices on the network to connect
  --no-lan                  Listen only on loopback
  --debug-dir DIR           Write a searchable debug log under DIR
  --engine-command CMD...   Command used to start the engine (default: pi)
  --model M                 Model for the check command
  --out FILE                JSONL output for the check command (default: pi-check.jsonl)
  -h, --help                Show this help

Examples:
  aic-server --engine-command fake-pi
  aic-server --engine-command cmd /c pi"#
    );
}
