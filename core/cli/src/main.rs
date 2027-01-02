use std::env;
use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

#[derive(Debug)]
struct Parsed {
    json: bool,
    server: Option<String>,
    token: Option<String>,
    wait: bool,
    timeout: u64,
    task_timeout: Option<u64>,
    since: Option<u64>,
    limit: Option<u64>,
    include_deltas: bool,
    no_thinking: bool,
    raw: bool,
    set_dir: Option<String>,
    parent: Option<String>,
    model: Option<String>,
    kind: Option<String>,
    target: Option<String>,
    details: Option<String>,
    depends: Vec<String>,
    related: Vec<String>,
    order: Option<i64>,
    archive_hours: Option<u32>,
    sequence: bool,
    command: Option<String>,
    script: Option<String>,
    cwd: Option<String>,
    group: Option<String>,
    state: Option<String>,
    archived: bool,
    answers: Vec<String>,
    skip: bool,
    card: Option<String>,
    args: Vec<String>,
}

#[derive(Debug)]
struct AppError {
    code: i32,
    message: String,
}

impl AppError {
    fn usage(message: &str) -> AppError {
        AppError {
            code: 2,
            message: format!("usage: {message}"),
        }
    }

    fn server(message: impl Into<String>) -> AppError {
        AppError {
            code: 1,
            message: message.into(),
        }
    }

    fn connection(message: impl Into<String>) -> AppError {
        AppError {
            code: 3,
            message: message.into(),
        }
    }
}

fn fail(error: AppError, json: bool) -> ! {
    if json {
        eprintln!("{}", json!({"error": error.message}));
    } else {
        eprintln!("{}", error.message);
        if error.code == 2 {
            eprintln!("Try 'aic --help' for help.");
        }
    }
    std::process::exit(error.code);
}

fn print_help() {
    print!(
        "aic - client for the AI card server\n\
\n\
Commands:\n\
  aic projects                         List projects and card counts\n\
  aic cards <project>                  List cards and their states\n\
  aic send <project> <card> <message>  Send a message to a card\n\
  aic status <project> <card>          Show card status, costs, tools, and plan\n\
  aic read <project> <card>            Read the card's last reply\n\
  aic read <project> <card> --since N  Read logged events after sequence N\n\
  aic read ... --include-deltas      Include thinking_delta and text_delta events\n\
  aic read ... --limit N             Cap returned events (default: 50)\n\
  aic read ... --raw                 Do not truncate large tool outputs\n\
  aic media <project> [--set DIR]    Show or set the Media Viewer folder and list files\n\
  aic media <project> add <name> <file>\n\
                                     Write a media/HTML/text file into the Media Viewer folder\n\
  aic media <project> rm <path>      Remove a file from the Media Viewer folder\n\
  aic card-add <project> <name> [--parent ID] [--model M]\n\
                                     Create a new card in the project\n\
  aic prompt-set <project> <card> <text>\n\
                                     Write a card's system prompt\n\
  aic model-set <project> <card> <provider/id>\n\
                                     Set a card's model\n\
  aic reset <project> <card>         Start a fresh session (keeps notes, plan, scripts)\n\
  aic wait <project> [--timeout S]   Wait until no card in the project is running\n\
  aic stop <project> <card>            Abort the card's run and keep the agent running\n\
  aic project-delete <project>       Delete the whole project (stops its cards first)\n\
  aic chat list <project>              List User Chat threads\n\
  aic chat new <project> [title]       Create a User Chat thread\n\
  aic chat read <project> <chat>       Read messages and thinking from a User Chat thread\n\
  aic chat send <project> <chat> <msg> Send a message to a User Chat thread\n\
  aic chat rename <project> <chat> <t> Rename a User Chat thread\n\
  aic chat model-set <p> <chat> <m>    Set a User Chat thread's model (or 'default')\n\
  aic chat thinking-set <p> <chat> <l> Set a User Chat thread's thinking level (or 'default')\n\
  aic chat stop <project> <chat>       Abort an active run on a User Chat thread\n\
  aic chat context <project> <chat>    Show User Chat system prompt and snapshot\n\
  aic chat delete <project> <chat>     Delete a User Chat thread\n\
  aic task group add|list|show|restore ...\n\
                                     Manage task groups\n\
  aic task add|list|show|link|done|retry|skip|archive ...\n\
                                     Manage tasks\n\
  aic task question list|show|answer ...\n\
                                     List, show or answer task questions\n\
\n\
Options:\n\
  --help, -h             Print this help\n\
  --json                 Print exactly one JSON value\n\
  --wait                 Wait for send to settle (default timeout: 600 seconds)\n\
  --timeout SECONDS      Set the wait timeout\n\
  --since N              Read events after sequence N\n\
  --include-deltas       Include thinking_delta and text_delta events in --since\n\
  --no-thinking          Omit saved thinking text in 'aic chat read'\n\
  --server URL           Use this server address\n\
  --token TOKEN          Use this access token\n\
  --kind ai|command      Task kind\n\
  --target ID|any        Target card or any available card\n\
  --details TEXT         Task details\n\
  --depends ID...        Task dependencies (repeatable)\n\
  --related ID...        Related tasks (repeatable)\n\
  --order N              Task sort order\n\
  --archive-hours N      Group archive delay\n\
  --sequence             Depend on the previous task in the group\n\
  --command TEXT         Command-line task source\n\
  --script NAME          Saved script task source\n\
  --cwd DIR              Command working directory\n\
  --group ID             Filter tasks by group\n\
  --state STATE          Filter tasks by state\n\
  --archived             Include or operate on archived groups\n\
  --answer N=TEXT        Answer a question item (repeatable)\n\
  --skip                 Use every question recommendation\n\
  --card ID              Filter questions by card\n\
\n\
Server:\n\
  1. --server and --token options\n\
  2. AIC_SERVER and AIC_TOKEN environment variables\n\
  3. server.json in AIC_HOME or .aic in the home folder\n\
\n\
Exit codes:\n\
  0  Success\n\
  1  Server refused the request\n\
  2  Usage error\n\
  3  Server could not be reached or no server was found\n\
  4  Wait timed out\n\
  5  The card's model call failed during a wait\n"
    );
}

fn parse_args(raw: &[String]) -> Result<Parsed, AppError> {
    let mut json = false;
    let mut server = None;
    let mut token = None;
    let mut wait = false;
    let mut timeout = 600u64;
    let mut task_timeout = None;
    let mut since = None;
    let mut limit = None;
    let mut include_deltas = false;
    let mut no_thinking = false;
    let mut raw_output = false;
    let mut set_dir = None;
    let mut parent = None;
    let mut model = None;
    let mut kind = None;
    let mut target = None;
    let mut details = None;
    let mut depends = Vec::new();
    let mut related = Vec::new();
    let mut order = None;
    let mut archive_hours = None;
    let mut sequence = false;
    let mut command = None;
    let mut script = None;
    let mut cwd = None;
    let mut group = None;
    let mut state = None;
    let mut archived = false;
    let mut answers = Vec::new();
    let mut skip = false;
    let mut card = None;
    let mut args = Vec::new();

    let is_task = raw.iter().any(|arg| arg == "task");

    let mut i = 0;
    while i < raw.len() {
        match raw[i].as_str() {
            "--json" => json = true,
            "--wait" => wait = true,
            "--include-deltas" => include_deltas = true,
            "--no-thinking" => no_thinking = true,
            "--raw" => raw_output = true,
            "--limit" => {
                i += 1;
                if i >= raw.len() {
                    return Err(AppError::usage(
                        "aic read <project> <card> --since N [--limit M]",
                    ));
                }
                limit = Some(raw[i].parse::<u64>().map_err(|_| {
                    AppError::usage("aic read <project> <card> --since N [--limit M]")
                })?);
            }
            "--set" => {
                i += 1;
                if i >= raw.len() {
                    return Err(AppError::usage("aic media <project> [--set DIR]"));
                }
                set_dir = Some(raw[i].clone());
            }
            "--parent" => {
                i += 1;
                if i >= raw.len() {
                    return Err(AppError::usage(
                        "aic card-add <project> <name> [--parent ID] [--model M]",
                    ));
                }
                parent = Some(raw[i].clone());
            }
            "--model" => {
                i += 1;
                if i >= raw.len() {
                    return Err(AppError::usage(
                        "aic card-add <project> <name> [--parent ID] [--model M]",
                    ));
                }
                model = Some(raw[i].clone());
            }
            "--server" => {
                i += 1;
                if i >= raw.len() {
                    return Err(AppError::usage(
                        "aic [--server URL] [--token TOKEN] <command>",
                    ));
                }
                server = Some(raw[i].clone());
            }
            "--token" => {
                i += 1;
                if i >= raw.len() {
                    return Err(AppError::usage(
                        "aic [--server URL] [--token TOKEN] <command>",
                    ));
                }
                token = Some(raw[i].clone());
            }
            "--timeout" => {
                i += 1;
                if i >= raw.len() {
                    return Err(AppError::usage(
                        "aic send <project> <card> <message> --wait [--timeout SECONDS]",
                    ));
                }
                let value = raw[i].parse::<u64>().map_err(|_| {
                    AppError::usage("invalid timeout; expected a positive number of seconds")
                })?;
                if is_task {
                    if value == 0 {
                        return Err(AppError::usage("task timeout must be greater than zero"));
                    }
                    task_timeout = Some(value);
                } else {
                    timeout = value;
                }
            }
            "--since" => {
                i += 1;
                if i >= raw.len() {
                    return Err(AppError::usage("aic read <project> <card> [--since N]"));
                }
                since = Some(
                    raw[i]
                        .parse::<u64>()
                        .map_err(|_| AppError::usage("aic read <project> <card> [--since N]"))?,
                );
            }
            "--kind" => {
                i += 1;
                if i >= raw.len() {
                    return Err(AppError::usage("aic task add ... --kind ai|command"));
                }
                kind = Some(raw[i].clone());
            }
            "--target" => {
                i += 1;
                if i >= raw.len() {
                    return Err(AppError::usage("aic task add ... --target ID|any"));
                }
                target = Some(raw[i].clone());
            }
            "--details" => {
                i += 1;
                if i >= raw.len() {
                    return Err(AppError::usage("aic task add ... --details TEXT"));
                }
                let start = i;
                while i + 1 < raw.len() && !raw[i + 1].starts_with("--") {
                    i += 1;
                }
                details = Some(raw[start..=i].join(" "));
            }
            "--depends" => {
                i += 1;
                if i >= raw.len() {
                    return Err(AppError::usage("aic task add ... --depends ID..."));
                }
                let start = i;
                while i + 1 < raw.len() && !raw[i + 1].starts_with("--") {
                    i += 1;
                }
                for value in &raw[start..=i] {
                    depends.push(value.clone());
                }
            }
            "--related" => {
                i += 1;
                if i >= raw.len() {
                    return Err(AppError::usage("aic task add ... --related ID..."));
                }
                let start = i;
                while i + 1 < raw.len() && !raw[i + 1].starts_with("--") {
                    i += 1;
                }
                for value in &raw[start..=i] {
                    related.push(value.clone());
                }
            }
            "--order" => {
                i += 1;
                if i >= raw.len() {
                    return Err(AppError::usage("aic task add ... --order N"));
                }
                order = Some(
                    raw[i]
                        .parse::<i64>()
                        .map_err(|_| AppError::usage("aic task add ... --order N"))?,
                );
            }
            "--archive-hours" => {
                i += 1;
                if i >= raw.len() {
                    return Err(AppError::usage("aic task group add ... --archive-hours N"));
                }
                archive_hours =
                    Some(raw[i].parse::<u32>().map_err(|_| {
                        AppError::usage("aic task group add ... --archive-hours N")
                    })?);
            }
            "--sequence" => sequence = true,
            "--command" => {
                i += 1;
                if i >= raw.len() {
                    return Err(AppError::usage("aic task add ... --command TEXT"));
                }
                let start = i;
                while i + 1 < raw.len() && !raw[i + 1].starts_with("--") {
                    i += 1;
                }
                command = Some(raw[start..=i].join(" "));
            }
            "--script" => {
                i += 1;
                if i >= raw.len() {
                    return Err(AppError::usage("aic task add ... --script NAME"));
                }
                script = Some(raw[i].clone());
            }
            "--cwd" => {
                i += 1;
                if i >= raw.len() {
                    return Err(AppError::usage("aic task add ... --cwd DIR"));
                }
                cwd = Some(raw[i].clone());
            }
            "--group" => {
                i += 1;
                if i >= raw.len() {
                    return Err(AppError::usage("aic task list <project> --group ID"));
                }
                group = Some(raw[i].clone());
            }
            "--state" => {
                i += 1;
                if i >= raw.len() {
                    return Err(AppError::usage("aic task list <project> --state STATE"));
                }
                state = Some(raw[i].clone());
            }
            "--archived" => archived = true,
            "--answer" => {
                i += 1;
                if i >= raw.len() {
                    return Err(AppError::usage(
                        "aic task question answer <project> <question> --answer N=TEXT",
                    ));
                }
                let start = i;
                while i + 1 < raw.len() && !raw[i + 1].starts_with("--") {
                    i += 1;
                }
                answers.push(raw[start..=i].join(" "));
            }
            "--skip" => skip = true,
            "--card" => {
                i += 1;
                if i >= raw.len() {
                    return Err(AppError::usage(
                        "aic task question list <project> --card ID",
                    ));
                }
                card = Some(raw[i].clone());
            }
            value if value.starts_with("--") => {
                return Err(AppError::usage(
                    "aic <projects|cards|send|status|read|stop>",
                ));
            }
            value => args.push(value.to_string()),
        }
        i += 1;
    }

    if args.is_empty() {
        return Err(AppError::usage(
            "aic <projects|cards|send|status|read|stop>",
        ));
    }

    match args[0].as_str() {
        "projects" => {
            if args.len() != 1 {
                return Err(AppError::usage("aic projects"));
            }
            if wait || since.is_some() || include_deltas || timeout != 600 {
                return Err(AppError::usage("aic projects"));
            }
        }
        "cards" => {
            if args.len() != 2 {
                return Err(AppError::usage("aic cards <project>"));
            }
            if wait || since.is_some() || include_deltas || timeout != 600 {
                return Err(AppError::usage("aic cards <project>"));
            }
        }
        "send" => {
            if args.len() < 4 {
                return Err(AppError::usage(
                    "aic send <project> <card> <message> [--wait] [--timeout SECONDS]",
                ));
            }
            if since.is_some() || include_deltas {
                return Err(AppError::usage(
                    "aic send <project> <card> <message> [--wait] [--timeout SECONDS]",
                ));
            }
        }
        "status" => {
            if args.len() != 3 {
                return Err(AppError::usage("aic status <project> <card>"));
            }
            if wait || since.is_some() || include_deltas || timeout != 600 {
                return Err(AppError::usage("aic status <project> <card>"));
            }
        }
        "read" => {
            if args.len() != 3 {
                return Err(AppError::usage(
                    "aic read <project> <card> [--since N] [--include-deltas]",
                ));
            }
            if wait || timeout != 600 {
                return Err(AppError::usage(
                    "aic read <project> <card> [--since N] [--include-deltas]",
                ));
            }
            if include_deltas && since.is_none() {
                return Err(AppError::usage(
                    "aic read <project> <card> [--since N] [--include-deltas]",
                ));
            }
        }
        "media" => {
            let valid = args.len() == 2
                || (args.len() == 5 && args[2] == "add")
                || (args.len() == 4 && args[2] == "rm");
            if !valid {
                return Err(AppError::usage(
                    "aic media <project> [--set DIR] | add <name> <file> | rm <path>",
                ));
            }
        }
        "wait" => {
            if args.len() != 2 {
                return Err(AppError::usage("aic wait <project> [--timeout SECONDS]"));
            }
        }
        "card-add" => {
            if args.len() != 3 {
                return Err(AppError::usage(
                    "aic card-add <project> <name> [--parent ID] [--model M]",
                ));
            }
        }
        "prompt-set" => {
            if args.len() != 4 {
                return Err(AppError::usage("aic prompt-set <project> <card> <text>"));
            }
        }
        "model-set" => {
            if args.len() != 4 {
                return Err(AppError::usage(
                    "aic model-set <project> <card> <provider/id>",
                ));
            }
        }
        "reset" => {
            if args.len() != 3 {
                return Err(AppError::usage("aic reset <project> <card>"));
            }
        }
        "stop" => {
            if args.len() != 3 {
                return Err(AppError::usage("aic stop <project> <card>"));
            }
            if wait || since.is_some() || include_deltas || timeout != 600 {
                return Err(AppError::usage("aic stop <project> <card>"));
            }
        }
        "project-delete" => {
            if args.len() != 2 {
                return Err(AppError::usage("aic project-delete <project>"));
            }
        }
        "chat" => {
            if args.len() < 3 {
                return Err(AppError::usage(
                    "aic chat <list|new|read|send|rename|model-set|thinking-set|stop|context|delete> <project> ...",
                ));
            }
            match args[1].as_str() {
                "list" => {
                    if args.len() != 3 {
                        return Err(AppError::usage("aic chat list <project>"));
                    }
                }
                "new" => {
                    if args.len() < 3 {
                        return Err(AppError::usage("aic chat new <project> [title]"));
                    }
                }
                "read" | "stop" | "context" | "delete" => {
                    if args.len() != 4 {
                        return Err(AppError::usage(&format!(
                            "aic chat {} <project> <chat>",
                            args[1]
                        )));
                    }
                }
                "send" => {
                    if args.len() < 5 {
                        return Err(AppError::usage("aic chat send <project> <chat> <message>"));
                    }
                }
                "rename" => {
                    if args.len() < 5 {
                        return Err(AppError::usage("aic chat rename <project> <chat> <title>"));
                    }
                }
                "model-set" => {
                    if args.len() != 5 {
                        return Err(AppError::usage(
                            "aic chat model-set <project> <chat> <provider/id|default>",
                        ));
                    }
                }
                "thinking-set" => {
                    if args.len() != 5 {
                        return Err(AppError::usage(
                            "aic chat thinking-set <project> <chat> <level|default>",
                        ));
                    }
                }
                _ => {
                    return Err(AppError::usage(
                        "aic chat <list|new|read|send|rename|model-set|thinking-set|stop|context|delete> <project> ...",
                    ));
                }
            }
        }
        "task" => {
            if args.len() < 2 {
                return Err(AppError::usage(
                    "aic task <group|add|list|show|link|done|retry|skip|archive|question>",
                ));
            }
            match args[1].as_str() {
                "group" => {
                    if args.len() < 3 {
                        return Err(AppError::usage("aic task group <add|list|show|restore>"));
                    }
                    match args[2].as_str() {
                        "add" => {
                            if args.len() < 4 {
                                return Err(AppError::usage(
                                    "aic task group add <project> <name> [--archive-hours N]",
                                ));
                            }
                        }
                        "list" => {
                            if args.len() != 4 {
                                return Err(AppError::usage(
                                    "aic task group list <project> [--archived]",
                                ));
                            }
                        }
                        "show" | "restore" => {
                            if args.len() != 5 {
                                return Err(AppError::usage(&format!(
                                    "aic task group {} <project> <group>",
                                    args[2]
                                )));
                            }
                        }
                        _ => return Err(AppError::usage("aic task group <add|list|show|restore>")),
                    }
                }
                "add" => {
                    if args.len() < 5 {
                        return Err(AppError::usage(
                            "aic task add <project> <group> <title> --kind ai|command",
                        ));
                    }
                    let kind_value = kind
                        .as_deref()
                        .ok_or_else(|| AppError::usage("aic task add ... --kind ai|command"))?;
                    match kind_value {
                        "ai" => {
                            if command.is_some() || script.is_some() {
                                return Err(AppError::usage(
                                    "AI tasks cannot use --command or --script",
                                ));
                            }
                            if cwd.is_some() || task_timeout.is_some() {
                                return Err(AppError::usage(
                                    "AI tasks cannot use --cwd or --timeout",
                                ));
                            }
                        }
                        "command" => {
                            if command.is_some() == script.is_some() {
                                return Err(AppError::usage(
                                    "command tasks require exactly one of --command or --script",
                                ));
                            }
                            if target
                                .as_deref()
                                .is_some_and(|target| target != "any" && target == "")
                            {
                                return Err(AppError::usage("invalid task target"));
                            }
                        }
                        _ => return Err(AppError::usage("aic task add ... --kind ai|command")),
                    }
                }
                "list" => {
                    if args.len() != 3 {
                        return Err(AppError::usage(
                            "aic task list <project> [--group ID] [--state STATE] [--archived]",
                        ));
                    }
                }
                "show" => {
                    if args.len() != 4 {
                        return Err(AppError::usage("aic task show <project> <task>"));
                    }
                }
                "link" => {
                    if args.len() != 5 {
                        return Err(AppError::usage(
                            "aic task link <project> <task> <dependency>",
                        ));
                    }
                }
                "done" | "retry" | "skip" => {
                    if args.len() != 4 {
                        return Err(AppError::usage(&format!(
                            "aic task {} <project> <task>",
                            args[1]
                        )));
                    }
                }
                "archive" => {
                    if args.len() != 4 {
                        return Err(AppError::usage("aic task archive <project> <group>"));
                    }
                }
                "question" => {
                    if args.len() < 3 {
                        return Err(AppError::usage("aic task question <list|show|answer>"));
                    }
                    match args[2].as_str() {
                        "list" => {
                            if args.len() != 4 {
                                return Err(AppError::usage(
                                    "aic task question list <project> [--card ID] [--state open]",
                                ));
                            }
                        }
                        "show" => {
                            if args.len() != 5 {
                                return Err(AppError::usage(
                                    "aic task question show <project> <question>",
                                ));
                            }
                        }
                        "answer" => {
                            if args.len() != 5 {
                                return Err(AppError::usage("aic task question answer <project> <question> --answer N=TEXT | --skip"));
                            }
                            if skip && !answers.is_empty() {
                                return Err(AppError::usage(
                                    "aic task question answer cannot mix --answer and --skip",
                                ));
                            }
                            if !skip && answers.is_empty() {
                                return Err(AppError::usage(
                                    "aic task question answer requires --answer N=TEXT or --skip",
                                ));
                            }
                        }
                        _ => return Err(AppError::usage("aic task question <list|show|answer>")),
                    }
                }
                _ => {
                    return Err(AppError::usage(
                        "aic task <group|add|list|show|link|done|retry|skip|archive|question>",
                    ))
                }
            }
        }
        _ => {
            return Err(AppError::usage(
                "aic <projects|cards|send|status|read|stop>",
            ))
        }
    }

    Ok(Parsed {
        json,
        server,
        token,
        wait,
        timeout,
        task_timeout,
        since,
        limit,
        include_deltas,
        no_thinking,
        raw: raw_output,
        set_dir,
        parent,
        model,
        kind,
        target,
        details,
        depends,
        related,
        order,
        archive_hours,
        sequence,
        command,
        script,
        cwd,
        group,
        state,
        archived,
        answers,
        skip,
        card,
        args,
    })
}

fn read_server_file(path: &PathBuf) -> Option<(String, String)> {
    let text = fs::read_to_string(path).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    let url = value.get("url")?.as_str()?.to_string();
    let token = value.get("token")?.as_str()?.to_string();
    Some((url, token))
}

fn find_server(parsed: &Parsed) -> Result<(String, String), AppError> {
    let mut file = None;

    if let Some(home) = env::var_os("AIC_HOME") {
        let path = PathBuf::from(home).join("server.json");
        file = read_server_file(&path);
    } else if let Some(home) = env::var_os("USERPROFILE").or_else(|| env::var_os("HOME")) {
        let path = PathBuf::from(home).join(".aic").join("server.json");
        file = read_server_file(&path);
    }

    let env_server = env::var("AIC_SERVER").ok();
    let env_token = env::var("AIC_TOKEN").ok();
    let url = parsed
        .server
        .clone()
        .or_else(|| env_server)
        .or_else(|| file.as_ref().map(|(url, _)| url.clone()));
    let token = parsed
        .token
        .clone()
        .or_else(|| env_token)
        .or_else(|| file.as_ref().map(|(_, token)| token.clone()));

    match (url, token) {
        (Some(url), Some(token)) if !url.is_empty() && !token.is_empty() => Ok((url, token)),
        _ => Err(AppError::connection("no server was found")),
    }
}

fn url_path_component(value: &str) -> String {
    let mut output = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                output.push(byte as char);
            }
            _ => output.push_str(&format!("%{:02X}", byte)),
        }
    }
    output
}

fn http_json(
    method: &str,
    url: &str,
    token: &str,
    body: Option<&Value>,
) -> Result<Value, AppError> {
    let authorization = format!("Bearer {}", token);
    let request = match method {
        "GET" => ureq::get(url).set("Authorization", &authorization),
        "POST" => ureq::post(url).set("Authorization", &authorization),
        "PUT" => ureq::put(url).set("Authorization", &authorization),
        "PATCH" => ureq::request("PATCH", url).set("Authorization", &authorization),
        "DELETE" => ureq::delete(url).set("Authorization", &authorization),
        _ => {
            return Err(AppError::connection(format!(
                "unsupported HTTP method: {method}"
            )));
        }
    };

    let result = match body {
        Some(body) => request.send_json(body),
        None => request.call(),
    };

    match result {
        Ok(response) => {
            if response.status() == 204 {
                return Ok(Value::Null);
            }
            let text = response.into_string().map_err(|error| {
                AppError::connection(format!("failed to read server response: {error}"))
            })?;
            if text.trim().is_empty() {
                return Ok(Value::Null);
            }
            match serde_json::from_str::<Value>(&text) {
                Ok(value) => Ok(value),
                Err(error) => Err(AppError::connection(format!(
                    "server returned invalid JSON: {error}"
                ))),
            }
        }
        Err(ureq::Error::Status(status, response)) => {
            let text = response.into_string().unwrap_or_else(|_| String::new());
            let message = serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|value| {
                    value
                        .get("error")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                })
                .unwrap_or_else(|| {
                    if text.trim().is_empty() {
                        format!("HTTP {status}")
                    } else {
                        text.trim().to_string()
                    }
                });
            Err(AppError::server(message))
        }
        Err(error) => Err(AppError::connection(format!(
            "failed to connect to server: {error}"
        ))),
    }
}

fn print_json(value: &Value) {
    print!(
        "{}",
        serde_json::to_string(value).unwrap_or_else(|_| "null".to_string())
    );
}

fn project_group(project: &Value) -> &str {
    project.get("group").and_then(Value::as_str).unwrap_or("-")
}

fn state_string(value: &Value) -> &str {
    value
        .get("state")
        .and_then(Value::as_str)
        .unwrap_or("unknown")
}

fn command_projects(url: &str, token: &str, parsed: &Parsed) -> Result<(), AppError> {
    let endpoint = format!("{}/api/projects", url.trim_end_matches('/'));
    let value = http_json("GET", &endpoint, token, None)?;
    if parsed.json {
        print_json(&value);
        println!();
    } else if let Some(projects) = value.as_array() {
        println!("ID NAME GROUP CARDS RUNNING");
        for project in projects {
            let id = project.get("id").and_then(Value::as_str).unwrap_or("-");
            let name = project.get("name").and_then(Value::as_str).unwrap_or("-");
            let group = project_group(project);
            let count = project
                .get("cards")
                .and_then(Value::as_array)
                .map_or(0, Vec::len);
            let running = if project
                .get("running")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                "running"
            } else {
                "idle"
            };
            println!("{id} {name} {group} {count} {running}");
        }
    }
    Ok(())
}

fn command_cards(
    url: &str,
    token: &str,
    parsed: &Parsed,
    project_id: &str,
) -> Result<(), AppError> {
    let project_id = url_path_component(project_id);
    let endpoint = format!("{}/api/projects/{}", url.trim_end_matches('/'), project_id);
    let value = http_json("GET", &endpoint, token, None)?;
    let mut cards = Vec::new();

    if let Some(project_cards) = value
        .get("project")
        .and_then(|project| project.get("cards"))
        .and_then(Value::as_array)
    {
        let statuses = value.get("status").and_then(Value::as_object);
        for card in project_cards {
            let id = card.get("id").and_then(Value::as_str).unwrap_or("-");
            let name = card.get("name").and_then(Value::as_str).unwrap_or("-");
            let parent = card.get("parent").cloned().unwrap_or(Value::Null);
            let model = card.get("model").cloned().unwrap_or(Value::Null);
            let status = statuses.and_then(|items| items.get(id));
            let state = status
                .and_then(|item| item.get("state"))
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            let action = status
                .and_then(|item| item.get("action"))
                .cloned()
                .unwrap_or(Value::Null);
            cards.push(json!({
                "id": id,
                "name": name,
                "parent": parent,
                "model": model,
                "state": state,
                "action": action
            }));
        }
    }

    if parsed.json {
        print_json(&Value::Array(cards));
        println!();
    } else {
        for card in &cards {
            let id = card.get("id").and_then(Value::as_str).unwrap_or("-");
            let name = card.get("name").and_then(Value::as_str).unwrap_or("-");
            let state = card.get("state").and_then(Value::as_str).unwrap_or("-");
            let action = card.get("action").and_then(Value::as_str).unwrap_or("-");
            println!("{id} {name} {state} {action}");
        }
    }
    Ok(())
}

fn card_status(url: &str, token: &str, project_id: &str, card_id: &str) -> Result<Value, AppError> {
    let project_id = url_path_component(project_id);
    let card_id = url_path_component(card_id);
    let endpoint = format!(
        "{}/api/projects/{}/cards/{}/status",
        url.trim_end_matches('/'),
        project_id,
        card_id
    );
    http_json("GET", &endpoint, token, None)
}

fn card_events(
    url: &str,
    token: &str,
    project_id: &str,
    card_id: &str,
    since: u64,
    include_deltas: bool,
) -> Result<Value, AppError> {
    card_events_limited(url, token, project_id, card_id, since, include_deltas, None)
}

fn card_events_limited(
    url: &str,
    token: &str,
    project_id: &str,
    card_id: &str,
    since: u64,
    include_deltas: bool,
    limit: Option<u64>,
) -> Result<Value, AppError> {
    let project_id = url_path_component(project_id);
    let card_id = url_path_component(card_id);
    let mut endpoint = format!(
        "{}/api/projects/{}/cards/{}/events?since={}&include_deltas={}",
        url.trim_end_matches('/'),
        project_id,
        card_id,
        since,
        include_deltas
    );
    if let Some(limit) = limit {
        endpoint.push_str(&format!("&limit={limit}"));
    }
    http_json("GET", &endpoint, token, None)
}

fn truncate_text(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let kept: String = text.chars().take(max).collect();
        format!("{kept}… [truncated]")
    }
}

fn compact_events(mut events: Value) -> Value {
    if let Some(arr) = events.as_array_mut() {
        for envelope in arr {
            if let Some(event) = envelope.get_mut("event").and_then(Value::as_object_mut) {
                let kind = event.get("type").and_then(Value::as_str).unwrap_or("");
                if matches!(kind, "tool_output" | "tool_finished") {
                    if let Some(text) = event.get("text").and_then(Value::as_str) {
                        let compacted = truncate_text(text, 400);
                        event.insert("text".to_string(), Value::String(compacted));
                    }
                }
            }
        }
    }
    events
}

fn command_send(
    url: &str,
    token: &str,
    parsed: &Parsed,
    project_id: &str,
    card_id: &str,
    message: &str,
) -> Result<(), AppError> {
    let baseline = card_status(url, token, project_id, card_id)?;
    let baseline_seq = baseline
        .get("last_seq")
        .and_then(Value::as_u64)
        .unwrap_or(0);

    let project_id_encoded = url_path_component(project_id);
    let card_id_encoded = url_path_component(card_id);
    let endpoint = format!(
        "{}/api/projects/{}/cards/{}/message",
        url.trim_end_matches('/'),
        project_id_encoded,
        card_id_encoded
    );
    http_json("POST", &endpoint, token, Some(&json!({"text": message})))?;

    if !parsed.wait {
        if parsed.json {
            print_json(&json!({"ok": true}));
            println!();
        } else {
            println!();
        }
        return Ok(());
    }

    let deadline = Instant::now() + Duration::from_secs(parsed.timeout);
    let mut last_reply: Option<String> = None;
    let mut model_error: Option<String> = None;
    loop {
        thread::sleep(Duration::from_millis(200));

        let events = card_events(url, token, project_id, card_id, baseline_seq, true)?;
        let event_array = events.as_array();
        let mut settling_seq = None;
        if let Some(events) = event_array {
            for envelope in events {
                let event = envelope.get("event").unwrap_or(&Value::Null);
                let seq = envelope.get("seq").and_then(Value::as_u64);
                if event.get("type").and_then(Value::as_str) == Some("assistant_message") {
                    if let Some(text) = event.get("text").and_then(Value::as_str) {
                        last_reply = Some(text.to_string());
                    }
                }
                if event.get("type").and_then(Value::as_str) == Some("model_error") {
                    if let Some(text) = event.get("text").and_then(Value::as_str) {
                        model_error = Some(text.to_string());
                    }
                }
                if event.get("type").and_then(Value::as_str) == Some("run_settled") {
                    settling_seq = seq;
                }
            }
        }

        let status = card_status(url, token, project_id, card_id)?;
        let state = state_string(&status).to_string();

        if settling_seq.is_some() || state == "stopped" || state == "failed" {
            let seq = settling_seq
                .or_else(|| status.get("last_seq").and_then(Value::as_u64))
                .unwrap_or(baseline_seq);
            if parsed.json {
                let reply = last_reply.clone().map(Value::String).unwrap_or(Value::Null);
                let error = model_error
                    .clone()
                    .map(Value::String)
                    .unwrap_or(Value::Null);
                print_json(&json!({"reply": reply, "state": state, "seq": seq, "error": error}));
                println!();
            } else {
                if let Some(reply) = &last_reply {
                    println!("{}", reply);
                }
            }
            if let Some(error) = model_error {
                return Err(AppError {
                    code: 5,
                    message: format!("aic: the model call failed: {error}"),
                });
            }
            return Ok(());
        }

        if Instant::now() >= deadline {
            return Err(AppError {
                code: 4,
                message: "wait timed out".to_string(),
            });
        }
    }
}

fn command_status(
    url: &str,
    token: &str,
    parsed: &Parsed,
    project_id: &str,
    card_id: &str,
) -> Result<(), AppError> {
    let mut status = card_status(url, token, project_id, card_id)?;
    let project_id = url_path_component(project_id);
    let card_id = url_path_component(card_id);
    let endpoint = format!(
        "{}/api/projects/{}/cards/{}/plan",
        url.trim_end_matches('/'),
        project_id,
        card_id
    );
    let plan = http_json("GET", &endpoint, token, None)?;
    let plan_items = plan
        .get("items")
        .cloned()
        .unwrap_or_else(|| Value::Array(Vec::new()));

    if let Some(object) = status.as_object_mut() {
        object.insert("plan".to_string(), plan_items.clone());
    }

    if parsed.json {
        print_json(&status);
        println!();
    } else {
        let state = state_string(&status);
        let action = status.get("action").and_then(Value::as_str).unwrap_or("-");
        let cost = status.get("cost").and_then(Value::as_f64).unwrap_or(0.0);
        let input = status
            .get("input_tokens")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let output = status
            .get("output_tokens")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let tools = status
            .get("running_tools")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.get("name").and_then(Value::as_str))
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .unwrap_or_default();
        let tools = if tools.is_empty() {
            "-".to_string()
        } else {
            tools
        };
        print!(
            "{} action={} cost={} input_tokens={} output_tokens={} running_tools={}",
            state, action, cost, input, output, tools
        );
        if let Some(items) = plan_items.as_array() {
            for item in items {
                let text = item.get("text").and_then(Value::as_str).unwrap_or("");
                let item_state = item.get("state").and_then(Value::as_str).unwrap_or("");
                print!(" {} {}", item_state, text);
            }
        }
        println!();
        if let Some(error) = status.get("last_error").and_then(Value::as_str) {
            println!("error: {}", error);
        }
    }
    Ok(())
}

fn command_read(
    url: &str,
    token: &str,
    parsed: &Parsed,
    project_id: &str,
    card_id: &str,
) -> Result<(), AppError> {
    if let Some(since) = parsed.since {
        let effective_limit = parsed.limit.or(Some(50));
        let mut events = card_events_limited(
            url,
            token,
            project_id,
            card_id,
            since,
            parsed.include_deltas,
            effective_limit,
        )?;
        if !parsed.raw {
            events = compact_events(events);
        }
        if parsed.json {
            print_json(&events);
            println!();
        } else if let Some(events) = events.as_array() {
            for envelope in events {
                if let Some(event) = envelope.get("event") {
                    if let Ok(line) = serde_json::to_string(event) {
                        println!("{}", line);
                    }
                }
            }
        }
        return Ok(());
    }

    let status = card_status(url, token, project_id, card_id)?;
    let reply = status.get("last_reply").cloned().unwrap_or(Value::Null);
    if parsed.json {
        print_json(&json!({"reply": reply}));
        println!();
    } else {
        if let Some(reply) = reply.as_str() {
            println!("{}", reply);
        } else {
            println!("(no reply)");
        }
    }
    Ok(())
}

fn command_media(
    url: &str,
    token: &str,
    parsed: &Parsed,
    project_id: &str,
) -> Result<(), AppError> {
    let encoded = url_path_component(project_id);
    if parsed.args.get(2).map(String::as_str) == Some("add") {
        let name = &parsed.args[3];
        let file_path = &parsed.args[4];
        let content = std::fs::read_to_string(file_path)
            .map_err(|err| AppError::connection(format!("could not read '{file_path}': {err}")))?;
        let endpoint = format!(
            "{}/api/projects/{}/media/file",
            url.trim_end_matches('/'),
            encoded
        );
        let body = json!({ "name": name, "content": content });
        let saved = http_json("POST", &endpoint, token, Some(&body))?;
        if parsed.json {
            print_json(&saved);
            println!();
        } else {
            let path = saved.get("path").and_then(Value::as_str).unwrap_or("-");
            println!("added: {path}");
        }
        return Ok(());
    }
    if parsed.args.get(2).map(String::as_str) == Some("rm") {
        let target_path = &parsed.args[3];
        let endpoint = format!(
            "{}/api/projects/{}/media/file?path={}",
            url.trim_end_matches('/'),
            encoded,
            url_path_component(target_path)
        );
        let _ = http_json("DELETE", &endpoint, token, None)?;
        println!("removed: {target_path}");
        return Ok(());
    }
    if let Some(dir) = &parsed.set_dir {
        let endpoint = format!(
            "{}/api/projects/{}/media-dir",
            url.trim_end_matches('/'),
            encoded
        );
        let body = json!({ "dir": dir });
        let _ = http_json("PUT", &endpoint, token, Some(&body))?;
    }
    let endpoint = format!(
        "{}/api/projects/{}/media",
        url.trim_end_matches('/'),
        encoded
    );
    let listing = http_json("GET", &endpoint, token, None)?;
    if parsed.json {
        print_json(&listing);
        println!();
    } else {
        let dir = listing.get("dir").and_then(Value::as_str).unwrap_or("-");
        println!("dir: {dir}");
        if let Some(items) = listing.get("items").and_then(Value::as_array) {
            for item in items {
                let kind = item.get("kind").and_then(Value::as_str).unwrap_or("-");
                let name = item.get("name").and_then(Value::as_str).unwrap_or("-");
                println!("{kind}\t{name}");
            }
        }
    }
    Ok(())
}

fn command_wait(url: &str, token: &str, parsed: &Parsed, project_id: &str) -> Result<(), AppError> {
    let encoded = url_path_component(project_id);
    let endpoint = format!("{}/api/projects/{}", url.trim_end_matches('/'), encoded);
    let deadline = Instant::now() + Duration::from_secs(parsed.timeout);
    loop {
        let detail = http_json("GET", &endpoint, token, None)?;
        let statuses = detail.get("status").and_then(Value::as_object);
        let mut running_cards = Vec::new();
        let mut summary = serde_json::Map::new();
        if let Some(map) = statuses {
            for (card_id, status) in map {
                let state = status
                    .get("state")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown");
                if state == "running" {
                    running_cards.push(card_id.clone());
                }
                summary.insert(card_id.clone(), Value::String(state.to_string()));
            }
        }
        if running_cards.is_empty() {
            let out = json!({
                "project": project_id,
                "settled": true,
                "cards": summary,
            });
            if parsed.json {
                print_json(&out);
                println!();
            } else {
                println!("settled: {project_id}");
                for (id, state) in summary {
                    println!("  {id}: {}", state.as_str().unwrap_or("unknown"));
                }
            }
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(AppError {
                code: 4,
                message: format!(
                    "wait timed out; still running: {}",
                    running_cards.join(", ")
                ),
            });
        }
        thread::sleep(Duration::from_millis(500));
    }
}

fn command_card_add(
    url: &str,
    token: &str,
    parsed: &Parsed,
    project_id: &str,
    name: &str,
) -> Result<(), AppError> {
    let encoded = url_path_component(project_id);
    let endpoint = format!(
        "{}/api/projects/{}/cards",
        url.trim_end_matches('/'),
        encoded
    );
    let mut body = serde_json::Map::new();
    body.insert("name".to_string(), Value::String(name.to_string()));
    if let Some(parent) = &parsed.parent {
        body.insert("parent".to_string(), Value::String(parent.clone()));
    }
    if let Some(model) = &parsed.model {
        body.insert("model".to_string(), Value::String(model.clone()));
    }
    let card = http_json("POST", &endpoint, token, Some(&Value::Object(body)))?;
    if parsed.json {
        print_json(&card);
        println!();
    } else {
        println!(
            "{} {}",
            card.get("id").and_then(Value::as_str).unwrap_or("-"),
            card.get("name").and_then(Value::as_str).unwrap_or("-")
        );
    }
    Ok(())
}

fn command_project_delete(
    url: &str,
    token: &str,
    parsed: &Parsed,
) -> Result<(), AppError> {
    let encoded = url_path_component(&parsed.args[1]);
    let endpoint = format!("{}/api/projects/{}", url.trim_end_matches('/'), encoded);
    let _ = http_json("DELETE", &endpoint, token, None)?;
    if parsed.json {
        print_json(&json!({ "ok": true }));
        println!();
    } else {
        println!("deleted");
    }
    Ok(())
}

fn command_prompt_set(
    url: &str,
    token: &str,
    parsed: &Parsed,
    project_id: &str,
    card_id: &str,
    text: &str,
) -> Result<(), AppError> {
    let endpoint = format!(
        "{}/api/projects/{}/cards/{}/files/prompt",
        url.trim_end_matches('/'),
        url_path_component(project_id),
        url_path_component(card_id)
    );
    let body = json!({ "text": text });
    let _ = http_json("PUT", &endpoint, token, Some(&body))?;
    if parsed.json {
        print_json(&json!({ "ok": true }));
        println!();
    } else {
        println!("ok");
    }
    Ok(())
}

fn command_model_set(
    url: &str,
    token: &str,
    parsed: &Parsed,
    project_id: &str,
    card_id: &str,
    spec: &str,
) -> Result<(), AppError> {
    let (provider, id) = spec
        .split_once('/')
        .ok_or_else(|| AppError::usage("aic model-set <project> <card> <provider/id>"))?;
    let endpoint = format!(
        "{}/api/projects/{}/cards/{}/model",
        url.trim_end_matches('/'),
        url_path_component(project_id),
        url_path_component(card_id)
    );
    let body = json!({ "provider": provider, "id": id });
    let _ = http_json("PUT", &endpoint, token, Some(&body))?;
    if parsed.json {
        print_json(&json!({ "ok": true }));
        println!();
    } else {
        println!("ok");
    }
    Ok(())
}

fn command_reset(
    url: &str,
    token: &str,
    parsed: &Parsed,
    project_id: &str,
    card_id: &str,
) -> Result<(), AppError> {
    let endpoint = format!(
        "{}/api/projects/{}/cards/{}/new-session",
        url.trim_end_matches('/'),
        url_path_component(project_id),
        url_path_component(card_id)
    );
    let status = http_json("POST", &endpoint, token, None)?;
    if parsed.json {
        print_json(&status);
        println!();
    } else {
        println!(
            "{}",
            status
                .get("state")
                .and_then(Value::as_str)
                .unwrap_or("idle")
        );
    }
    Ok(())
}

fn command_stop(
    url: &str,
    token: &str,
    parsed: &Parsed,
    project_id: &str,
    card_id: &str,
) -> Result<(), AppError> {
    let raw_project_id = project_id;
    let raw_card_id = card_id;
    let project_id = url_path_component(project_id);
    let card_id = url_path_component(card_id);
    let endpoint = format!(
        "{}/api/projects/{}/cards/{}/abort",
        url.trim_end_matches('/'),
        project_id,
        card_id
    );
    let mut status = http_json("POST", &endpoint, token, None)?;
    let deadline = Instant::now() + Duration::from_secs(5);
    while state_string(&status) == "running" && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(50));
        status = card_status(url, token, raw_project_id, raw_card_id)?;
    }
    if parsed.json {
        print_json(&status);
        println!();
    } else {
        let state = state_string(&status);
        let action = status.get("action").and_then(Value::as_str).unwrap_or("-");
        println!("{state} {action}");
    }
    Ok(())
}

fn run(parsed: Parsed) -> Result<(), AppError> {
    let (url, token) = find_server(&parsed)?;
    match parsed.args[0].as_str() {
        "projects" => command_projects(&url, &token, &parsed),
        "cards" => command_cards(&url, &token, &parsed, &parsed.args[1]),
        "send" => {
            let message = parsed.args[3..].join(" ");
            command_send(
                &url,
                &token,
                &parsed,
                &parsed.args[1],
                &parsed.args[2],
                &message,
            )
        }
        "status" => command_status(&url, &token, &parsed, &parsed.args[1], &parsed.args[2]),
        "read" => command_read(&url, &token, &parsed, &parsed.args[1], &parsed.args[2]),
        "media" => command_media(&url, &token, &parsed, &parsed.args[1]),
        "card-add" => command_card_add(&url, &token, &parsed, &parsed.args[1], &parsed.args[2]),
        "prompt-set" => command_prompt_set(
            &url,
            &token,
            &parsed,
            &parsed.args[1],
            &parsed.args[2],
            &parsed.args[3],
        ),
        "model-set" => command_model_set(
            &url,
            &token,
            &parsed,
            &parsed.args[1],
            &parsed.args[2],
            &parsed.args[3],
        ),
        "reset" => command_reset(&url, &token, &parsed, &parsed.args[1], &parsed.args[2]),
        "wait" => command_wait(&url, &token, &parsed, &parsed.args[1]),
        "stop" => command_stop(&url, &token, &parsed, &parsed.args[1], &parsed.args[2]),
        "project-delete" => command_project_delete(&url, &token, &parsed),
        "chat" => command_chat(&url, &token, &parsed),
        "task" => command_task(&url, &token, &parsed),
        _ => Err(AppError::usage(
            "aic <projects|cards|send|status|read|stop|chat|task>",
        )),
    }
}

fn print_task_json_or_text(
    parsed: &Parsed,
    value: &Value,
    text_kind: &str,
) -> Result<(), AppError> {
    if parsed.json {
        print_json(value);
        println!();
        return Ok(());
    }
    match text_kind {
        "task" => println!(
            "{} {} {}",
            value.get("id").and_then(Value::as_str).unwrap_or("-"),
            value.get("state").and_then(Value::as_str).unwrap_or("-"),
            value.get("title").and_then(Value::as_str).unwrap_or("-")
        ),
        "group" => println!(
            "{} {}",
            value.get("id").and_then(Value::as_str).unwrap_or("-"),
            value.get("name").and_then(Value::as_str).unwrap_or("-")
        ),
        "question" => println!(
            "{} {}",
            value.get("id").and_then(Value::as_str).unwrap_or("-"),
            value.get("state").and_then(Value::as_str).unwrap_or("-")
        ),
        "questions" => {
            if let Some(items) = value.get("questions").and_then(Value::as_array) {
                for item in items {
                    println!(
                        "{} {}",
                        item.get("id").and_then(Value::as_str).unwrap_or("-"),
                        item.get("state").and_then(Value::as_str).unwrap_or("-")
                    );
                }
            }
        }
        "tasks" => {
            if let Some(items) = value.get("tasks").and_then(Value::as_array) {
                for item in items {
                    println!(
                        "{} {} {}",
                        item.get("id").and_then(Value::as_str).unwrap_or("-"),
                        item.get("state").and_then(Value::as_str).unwrap_or("-"),
                        item.get("title").and_then(Value::as_str).unwrap_or("-")
                    );
                }
            }
        }
        "groups" => {
            if let Some(items) = value.get("groups").and_then(Value::as_array) {
                for item in items {
                    println!(
                        "{} {}",
                        item.get("id").and_then(Value::as_str).unwrap_or("-"),
                        item.get("name").and_then(Value::as_str).unwrap_or("-")
                    );
                }
            }
        }
        "question_result" => {
            if let Some(question) = value.get("question") {
                println!(
                    "{} {}",
                    question.get("id").and_then(Value::as_str).unwrap_or("-"),
                    question.get("state").and_then(Value::as_str).unwrap_or("-")
                );
            }
        }
        _ => {}
    }
    Ok(())
}

fn command_task(url: &str, token: &str, parsed: &Parsed) -> Result<(), AppError> {
    let base = url.trim_end_matches('/');
    match parsed.args[1].as_str() {
        "group" => match parsed.args[2].as_str() {
            "add" => {
                let project = url_path_component(&parsed.args[3]);
                let name = parsed.args[4..].join(" ");
                let mut body = serde_json::Map::new();
                body.insert("name".to_string(), Value::String(name));
                if let Some(hours) = parsed.archive_hours {
                    body.insert(
                        "archive_after_hours".to_string(),
                        Value::Number(hours.into()),
                    );
                }
                let endpoint = format!("{base}/api/projects/{project}/task-groups");
                let value = http_json("POST", &endpoint, token, Some(&json!(body)))?;
                print_task_json_or_text(parsed, &value, "group")
            }
            "list" => {
                let project = url_path_component(&parsed.args[3]);
                let archived = if parsed.archived { "true" } else { "false" };
                let endpoint =
                    format!("{base}/api/projects/{project}/task-groups?archived={archived}");
                let value = http_json("GET", &endpoint, token, None)?;
                print_task_json_or_text(parsed, &value, "groups")
            }
            "show" => {
                let project = url_path_component(&parsed.args[3]);
                let group = url_path_component(&parsed.args[4]);
                let endpoint = format!("{base}/api/projects/{project}/task-groups/{group}");
                let value = http_json("GET", &endpoint, token, None)?;
                print_task_json_or_text(parsed, &value, "group")
            }
            "restore" => {
                let project = url_path_component(&parsed.args[3]);
                let group = url_path_component(&parsed.args[4]);
                let endpoint = format!("{base}/api/projects/{project}/task-groups/{group}/restore");
                let value = http_json("POST", &endpoint, token, None)?;
                print_task_json_or_text(parsed, &value, "group")
            }
            _ => Err(AppError::usage("aic task group <add|list|show|restore>")),
        },
        "add" => {
            let project = url_path_component(&parsed.args[2]);
            let group_id = &parsed.args[3];
            let title = parsed.args[4..].join(" ");
            let kind = parsed.kind.as_deref().unwrap_or("ai");
            let mut body = serde_json::Map::new();
            body.insert("group_id".to_string(), Value::String(group_id.clone()));
            body.insert("title".to_string(), Value::String(title));
            body.insert(
                "details".to_string(),
                Value::String(parsed.details.clone().unwrap_or_default()),
            );
            body.insert("kind".to_string(), Value::String(kind.to_string()));
            body.insert(
                "target".to_string(),
                Value::String(parsed.target.clone().unwrap_or_else(|| "any".to_string())),
            );
            body.insert("depends_on".to_string(), json!(parsed.depends));
            body.insert("related".to_string(), json!(parsed.related));
            if let Some(order) = parsed.order {
                body.insert("order".to_string(), json!(order));
            } else {
                body.insert("order".to_string(), Value::Null);
            }
            body.insert("sequence".to_string(), Value::Bool(parsed.sequence));
            body.insert("source".to_string(), Value::String("cli".to_string()));
            body.insert("source_lead_id".to_string(), Value::Null);
            body.insert("session_id".to_string(), Value::Null);
            if kind == "command" {
                let mut command_value = serde_json::Map::new();
                if let Some(line) = &parsed.command {
                    command_value.insert("line".to_string(), Value::String(line.clone()));
                } else if let Some(script) = &parsed.script {
                    command_value.insert("script".to_string(), Value::String(script.clone()));
                }
                if let Some(cwd) = &parsed.cwd {
                    command_value.insert("working_dir".to_string(), Value::String(cwd.clone()));
                }
                if let Some(timeout) = parsed.task_timeout {
                    command_value.insert("timeout_seconds".to_string(), json!(timeout));
                }
                body.insert("command".to_string(), Value::Object(command_value));
            } else {
                body.insert("command".to_string(), Value::Null);
            }
            let endpoint = format!("{base}/api/projects/{project}/tasks");
            let value = http_json("POST", &endpoint, token, Some(&json!(body)))?;
            print_task_json_or_text(parsed, &value, "task")
        }
        "list" => {
            let project = url_path_component(&parsed.args[2]);
            let mut params = Vec::new();
            if let Some(group) = &parsed.group {
                params.push(format!("group={}", url_path_component(group)));
            }
            if let Some(state) = &parsed.state {
                params.push(format!("state={}", url_path_component(state)));
            }
            params.push(format!("archived={}", parsed.archived));
            let endpoint = format!("{base}/api/projects/{project}/tasks?{}", params.join("&"));
            let value = http_json("GET", &endpoint, token, None)?;
            print_task_json_or_text(parsed, &value, "tasks")
        }
        "show" => {
            let project = url_path_component(&parsed.args[2]);
            let task = url_path_component(&parsed.args[3]);
            let endpoint = format!("{base}/api/projects/{project}/tasks/{task}");
            let value = http_json("GET", &endpoint, token, None)?;
            print_task_json_or_text(parsed, &value, "task")
        }
        "link" => {
            let project = url_path_component(&parsed.args[2]);
            let task = url_path_component(&parsed.args[3]);
            let dependency = url_path_component(&parsed.args[4]);
            let endpoint =
                format!("{base}/api/projects/{project}/tasks/{task}/dependencies/{dependency}");
            let value = http_json("POST", &endpoint, token, None)?;
            print_task_json_or_text(parsed, &value, "task")
        }
        "done" | "retry" | "skip" => {
            let project = url_path_component(&parsed.args[2]);
            let task = url_path_component(&parsed.args[3]);
            let action = parsed.args[1].as_str();
            let endpoint = format!("{base}/api/projects/{project}/tasks/{task}/{action}");
            let body = if action == "done" {
                Some(json!({}))
            } else {
                None
            };
            let value = http_json("POST", &endpoint, token, body.as_ref())?;
            print_task_json_or_text(parsed, &value, "task")
        }
        "archive" => {
            let project = url_path_component(&parsed.args[2]);
            let group = url_path_component(&parsed.args[3]);
            let endpoint = format!("{base}/api/projects/{project}/task-groups/{group}/archive");
            let value = http_json("POST", &endpoint, token, None)?;
            print_task_json_or_text(parsed, &value, "group")
        }
        "question" => command_task_question(base, token, parsed),
        _ => Err(AppError::usage(
            "aic task <group|add|list|show|link|done|retry|skip|archive|question>",
        )),
    }
}

fn command_task_question(base: &str, token: &str, parsed: &Parsed) -> Result<(), AppError> {
    let project = url_path_component(&parsed.args[3]);
    match parsed.args[2].as_str() {
        "list" => {
            let mut params = Vec::new();
            if let Some(card) = &parsed.card {
                params.push(format!("card={}", url_path_component(card)));
            }
            params.push(format!(
                "state={}",
                parsed.state.as_deref().unwrap_or("open")
            ));
            let endpoint = format!(
                "{base}/api/projects/{project}/questions?{}",
                params.join("&")
            );
            let value = http_json("GET", &endpoint, token, None)?;
            print_task_json_or_text(parsed, &value, "questions")
        }
        "show" => {
            let question = url_path_component(&parsed.args[4]);
            let endpoint = format!("{base}/api/projects/{project}/questions/{question}");
            let value = http_json("GET", &endpoint, token, None)?;
            print_task_json_or_text(parsed, &value, "question")
        }
        "answer" => {
            let question = url_path_component(&parsed.args[4]);
            let endpoint = format!("{base}/api/projects/{project}/questions/{question}/answer");
            let body = if parsed.skip {
                json!({"skip": true})
            } else {
                let mut answers = Vec::new();
                for answer in &parsed.answers {
                    let (number, text) = answer
                        .split_once('=')
                        .ok_or_else(|| AppError::usage("question answers require N=TEXT"))?;
                    let number = number.parse::<u32>().map_err(|_| {
                        AppError::usage("question answer number must be a positive integer")
                    })?;
                    if number == 0 {
                        return Err(AppError::usage(
                            "question answer number must be a positive integer",
                        ));
                    }
                    answers.push(json!({"number": number, "text": text}));
                }
                json!({"answers": answers})
            };
            let value = http_json("POST", &endpoint, token, Some(&body))?;
            print_task_json_or_text(parsed, &value, "question_result")
        }
        _ => Err(AppError::usage("aic task question <list|show|answer>")),
    }
}

fn command_chat(url: &str, token: &str, parsed: &Parsed) -> Result<(), AppError> {
    let base = url.trim_end_matches('/');
    let sub = parsed.args[1].as_str();
    let project = url_path_component(&parsed.args[2]);

    match sub {
        "list" => {
            let endpoint = format!("{base}/api/projects/{project}/chats");
            let value = http_json("GET", &endpoint, token, None)?;
            if parsed.json {
                print_json(&value);
                println!();
            } else if let Some(threads) = value.as_array() {
                println!("ID TITLE MESSAGES MODEL THINKING");
                for thread in threads {
                    let id = thread.get("id").and_then(Value::as_str).unwrap_or("-");
                    let title = thread.get("title").and_then(Value::as_str).unwrap_or("-");
                    let count = thread
                        .get("message_count")
                        .and_then(Value::as_u64)
                        .unwrap_or(0);
                    let model = thread
                        .get("model")
                        .and_then(Value::as_str)
                        .unwrap_or("default");
                    let thinking = thread
                        .get("thinking")
                        .and_then(Value::as_str)
                        .unwrap_or("default");
                    println!("{id} {title} {count} {model} {thinking}");
                }
            }
            Ok(())
        }
        "new" => {
            let endpoint = format!("{base}/api/projects/{project}/chats");
            let title = if parsed.args.len() > 3 {
                Some(parsed.args[3..].join(" "))
            } else {
                None
            };
            let body = match title {
                Some(title) => json!({ "title": title }),
                None => json!({}),
            };
            let value = http_json("POST", &endpoint, token, Some(&body))?;
            if parsed.json {
                print_json(&value);
                println!();
            } else {
                let id = value.get("id").and_then(Value::as_str).unwrap_or("-");
                let title = value.get("title").and_then(Value::as_str).unwrap_or("-");
                println!("{id} {title}");
            }
            Ok(())
        }
        "read" => {
            let chat = url_path_component(&parsed.args[3]);
            let mut params: Vec<String> = Vec::new();
            if let Some(limit) = parsed.limit {
                params.push(format!("limit={limit}"));
            }
            if parsed.no_thinking {
                params.push("include_thinking=false".to_string());
            }
            let query = if params.is_empty() {
                String::new()
            } else {
                format!("?{}", params.join("&"))
            };
            let endpoint = format!("{base}/api/projects/{project}/chats/{chat}{query}");
            let value = http_json("GET", &endpoint, token, None)?;
            if parsed.json {
                print_json(&value);
                println!();
            } else if let Some(messages) = value.get("messages").and_then(Value::as_array) {
                if messages.is_empty() {
                    println!("(no messages)");
                }
                for msg in messages {
                    let role = msg.get("role").and_then(Value::as_str).unwrap_or("unknown");
                    let text = msg.get("text").and_then(Value::as_str).unwrap_or("");
                    println!("[{role}]");
                    if let Some(thinking) = msg.get("thinking").and_then(Value::as_str) {
                        if !thinking.trim().is_empty() {
                            println!("  (thinking) {}", thinking.replace('\n', "\n  "));
                        }
                    }
                    println!("{text}");
                    println!();
                }
            }
            Ok(())
        }
        "send" => {
            let chat = url_path_component(&parsed.args[3]);
            let message = parsed.args[4..].join(" ");
            let endpoint = format!("{base}/api/projects/{project}/chats/{chat}/messages");
            let body = json!({ "text": message });
            let sent = http_json("POST", &endpoint, token, Some(&body));
            let (value, send_error) = match sent {
                Ok(value) => (value, None),
                Err(send_error) => {
                    let saved_endpoint = format!("{base}/api/projects/{project}/chats/{chat}");
                    let saved = http_json("GET", &saved_endpoint, token, None)
                        .unwrap_or_else(|_| json!({}));
                    (saved, Some(send_error))
                }
            };
            if parsed.json {
                print_json(&value);
                println!();
            } else {
                let assistant = value
                    .get("messages")
                    .and_then(Value::as_array)
                    .and_then(|messages| {
                        messages.iter().rev().find(|message| {
                            message.get("role").and_then(Value::as_str) == Some("assistant")
                        })
                    });
                let reply = assistant
                    .and_then(|message| message.get("text").and_then(Value::as_str))
                    .unwrap_or("(no reply)");
                if let Some(outcome) =
                    assistant.and_then(|message| message.get("outcome").and_then(Value::as_str))
                {
                    println!("{outcome}: {reply}");
                } else {
                    println!("{reply}");
                }
            }
            if let Some(send_error) = send_error {
                return Err(send_error);
            }
            Ok(())
        }
        "rename" => {
            let chat = url_path_component(&parsed.args[3]);
            let title = parsed.args[4..].join(" ");
            let endpoint = format!("{base}/api/projects/{project}/chats/{chat}");
            let body = json!({ "title": title });
            let value = http_json("PATCH", &endpoint, token, Some(&body))?;
            if parsed.json {
                print_json(&value);
                println!();
            } else {
                let title = value.get("title").and_then(Value::as_str).unwrap_or("-");
                println!("renamed to: {title}");
            }
            Ok(())
        }
        "model-set" => {
            let chat = url_path_component(&parsed.args[3]);
            let raw = parsed.args[4].trim();
            let model: Option<&str> = if raw.eq_ignore_ascii_case("default") || raw.eq_ignore_ascii_case("none") {
                None
            } else {
                Some(raw)
            };
            let endpoint = format!("{base}/api/projects/{project}/chats/{chat}");
            let body = json!({ "model": model });
            let value = http_json("PATCH", &endpoint, token, Some(&body))?;
            if parsed.json {
                print_json(&value);
                println!();
            } else {
                let shown = value
                    .get("model")
                    .and_then(Value::as_str)
                    .unwrap_or("default");
                println!("model: {shown}");
            }
            Ok(())
        }
        "thinking-set" => {
            let chat = url_path_component(&parsed.args[3]);
            let raw = parsed.args[4].trim();
            let thinking: Option<&str> = if raw.eq_ignore_ascii_case("default") || raw.eq_ignore_ascii_case("none") {
                None
            } else {
                Some(raw)
            };
            let endpoint = format!("{base}/api/projects/{project}/chats/{chat}");
            let body = json!({ "thinking": thinking });
            let value = http_json("PATCH", &endpoint, token, Some(&body))?;
            if parsed.json {
                print_json(&value);
                println!();
            } else {
                let shown = value
                    .get("thinking")
                    .and_then(Value::as_str)
                    .unwrap_or("default");
                println!("thinking: {shown}");
            }
            Ok(())
        }
        "stop" => {
            let chat = url_path_component(&parsed.args[3]);
            let endpoint = format!("{base}/api/projects/{project}/chats/{chat}/abort");
            let value = http_json("POST", &endpoint, token, None)?;
            if parsed.json {
                print_json(&value);
                println!();
            } else {
                let aborted = value
                    .get("aborted")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                println!("{}", if aborted { "stopped" } else { "idle" });
            }
            Ok(())
        }
        "context" => {
            let chat = url_path_component(&parsed.args[3]);
            let endpoint = format!("{base}/api/projects/{project}/chats/{chat}/context");
            let value = http_json("GET", &endpoint, token, None)?;
            if parsed.json {
                print_json(&value);
                println!();
            } else {
                let prompt = value
                    .get("system_prompt")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                println!("{prompt}");
                if let Some(snapshot) = value.get("snapshot") {
                    println!(
                        "\n{}",
                        serde_json::to_string_pretty(snapshot).unwrap_or_default()
                    );
                }
            }
            Ok(())
        }
        "delete" => {
            let chat = url_path_component(&parsed.args[3]);
            let endpoint = format!("{base}/api/projects/{project}/chats/{chat}");
            let _ = http_json("DELETE", &endpoint, token, None)?;
            if parsed.json {
                print_json(&json!({ "ok": true }));
                println!();
            } else {
                println!("deleted");
            }
            Ok(())
        }
        _ => Err(AppError::usage(
            "aic chat <list|new|read|send|rename|model-set|thinking-set|stop|context|delete> <project> ...",
        )),
    }
}

fn main() {
    let raw: Vec<String> = env::args().skip(1).collect();
    if raw.iter().any(|arg| arg == "--help" || arg == "-h") {
        print_help();
        std::process::exit(0);
    }
    let json_mode = raw.iter().any(|arg| arg == "--json");
    let parsed = match parse_args(&raw) {
        Ok(parsed) => parsed,
        Err(error) => fail(error, json_mode),
    };
    let json = parsed.json;
    if let Err(error) = run(parsed) {
        fail(error, json);
    }
}
