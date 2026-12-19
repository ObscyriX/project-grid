# aic: agent cards

A local web app where each card is one AI agent session with its own chat, system prompt, model, notes and plan. A lead card can hand tasks to worker cards and gets their reports back. Agents run on [Pi](https://docs.pi.dev/latest/rpc); the tool starts and drives Pi, and does not install or configure it.

For a short explanation in plain words, read [context/how-it-works.md](context/how-it-works.md). What it is and why is in [context/plan.md](context/plan.md). How each part behaves is in [context/flows/](context/flows/). Rules for agents working on this repo are in [AGENTS.md](AGENTS.md).

## What you need

- Rust, to build the core.
- Node.js, to build the UI once. It is not needed to run the tool.
- Pi, installed and already working with your gateway, on every device where agents run. `pi --model <name>` should work in a shell before you start.
- git, only if you want the commit, push and pull buttons.

## On Windows, the short way

```
build.bat          build everything (once, and after the code changes)
run.bat            start it; it finds Pi by itself, also when Pi is a .cmd file
run.bat demo       start it with the stand-in for Pi, to try the tool without Pi
run.bat check --model <a model Pi knows>      the first-run check, see below
run-debug.bat      as run.bat, and writes a searchable log of the run under logs\ (see "Debug mode")
clean.bat          remove everything build.bat can make again, before zipping the folder
```

Options of `aic-server` can follow `run.bat`, for example `run.bat --port 9000 --lan`. The rest of this page says what these scripts do, and is what to follow on Linux.

To build on Windows, Rust needs Microsoft's C++ build tools, and both builds download packages, so the machine needs to reach crates.io and the npm registry.

## Build

```
cargo build --release
cd ui
npm install
npm run build
cd ..
```

## Run

```
target/release/aic-server --ui ui/dist
```

It prints an address such as `http://127.0.0.1:8790/?token=...`. Open it in a browser on the same device. The address carries the access token; anyone who has it can run commands through your agents, so treat it like a password.

Options, also shown by `aic-server --help`:

| Option | Meaning |
|---|---|
| `--port N` | Port to listen on. Default 8790. |
| `--lan` | Also listen on this device's network addresses, so another device on the same network can open the page. Remembered for the next start. |
| `--no-lan` | Listen on `127.0.0.1` only. This is how a new install starts. Remembered for the next start. |
| `--root DIR` | Where projects are kept. Default `.aic` in your home folder, or `AIC_HOME`. |
| `--ui DIR` | The built UI, `ui/dist`. |
| `--engine-command CMD...` | The command that starts Pi. Default `pi`. |

On Windows, when Pi is installed as a `.cmd` file, start it through `cmd`:

```
target\release\aic-server --ui ui\dist --engine-command cmd /c pi
```

## Debug mode

When something misbehaves, start the tool in debug mode. It runs the same, and also keeps a record of what it did.

```
run-debug.bat            on Windows; "run-debug.bat demo" with the stand-in for Pi
aic-server --ui ui/dist --debug-dir logs       anywhere
```

Each start makes a new folder, `logs/run-<date>-<time>/`, and `logs/latest.txt` names the newest. With `run-debug.bat`, `logs` is beside the script. The same entries are printed in the window as they happen.

| File | Holds |
|---|---|
| `errors.jsonl` | Only what went wrong. Start here. |
| `all.jsonl` | Everything, in order: each request, each card starting and stopping, each hand-off. |
| `engine/<project>.<card>.jsonl` | For one card: the exact command that started Pi, every record sent to it and received from it, and how it ended. |
| `README.md` | How to search the files, with the list of event names. |

Every line is one JSON object with the same keys, so it can be searched instead of read: `"card":"main"` finds everything about one card, `"event":"engine.exit"` finds every engine that stopped. To have an AI find a fault, give it the run folder and tell it to read `README.md` in it first.

The access token is never written. Everything else is: the log holds all that your agents read and wrote, so keep it private. Old runs are not deleted; remove the `logs` folder when you are done.

## Where it keeps its data

Everything the tool saves is in one folder, `.aic` in your home folder: `C:\Users\<you>\.aic` on Windows, `/home/<you>/.aic` on Linux. It is created the first time the core starts. Nothing is written into the folder where the tool itself is, or into the folders your agents work in.

```
.aic/
  server.json            the running core's address and access token (how `aic` finds it)
  server-settings.json   whether network access is on
  projects/<project>/
    project.json         the project's cards, devices and limits
    cards/<card>/        the card's instructions, notes and plan
    chats/<card>/        the saved chat (kept out of git)
    scripts/             scripts the agents saved for reuse
```

A card that runs on another machine keeps its instructions, notes and plan in `.aic` in the home folder there. `run.bat demo` uses `%TEMP%\aic-demo` instead, so trying the tool leaves your real folder alone.

No environment variable is needed. These are optional:

| Variable | Meaning |
|---|---|
| `AIC_HOME` | Use this folder instead of `.aic` in your home folder. `--root` does the same for one run. |
| `AIC_SERVER`, `AIC_TOKEN` | For the `aic` command only, to reach a core on another device. |

Pi's own settings (its gateway, its keys, its model list) are Pi's and stay wherever Pi keeps them. The core starts Pi as you would from a shell, so whatever makes `pi` work in a new command prompt makes it work here.

## Using it from another device

**Over SSH (recommended).** Run the core on the other device, forward its port, and open the printed address in a browser here:

```
ssh -L 8790:127.0.0.1:8790 user@that-device
```

SSH does the login and the encryption, and nothing is opened to the network.

**Over the local network.** Start with `--lan`, or press Network at the foot of the sidebar and switch it on. The program and the dialog list the addresses to open, such as `http://192.168.1.20:8790/?token=...`. Your firewall may ask whether to allow it.

This connection is not encrypted. Anyone who can watch that network can read the token and then run commands on the device through your agents. Use it on a network you trust, and use SSH everywhere else.

## Agents on another machine

The core can stay here while a card's agent runs somewhere else.

1. Make sure `ssh <host>` works from this device without asking for a password, and that Pi is installed and working on the other machine.
2. Open a project, press Devices, and add the machine: a name, the SSH host, and whether it is Linux or Windows.
3. Press Test. It runs `pi --version` over there and shows the answer, or the error.
4. Add a card and pick that device, or change an existing card under its Settings.

Nothing is installed on the other machine. The core writes the card's instructions, notes and plan under `~/.aic` there and starts Pi through SSH. This path has been tested only against a stand-in, never over a real SSH connection.

## First run against real Pi

The tool has so far been run only against a stand-in for Pi written from Pi's documentation. Before relying on it, run:

```
target/release/aic-server check --model <a model Pi knows> --out pi-check.jsonl
```

This starts Pi, sends one short prompt and saves every record Pi sends to `pi-check.jsonl`. If it does not end with exit code 0, or the UI then misbehaves, that file shows where real Pi differs from what the tool expects.

## Try it without Pi

The stand-in can be used for a demo:

```
target/release/aic-server --ui ui/dist --engine-command target/release/fake-pi
```

Set a card's model to one of these to see how the page behaves:

| Model | What the stand-in does |
|---|---|
| `scenario:echo` | Repeats what you send |
| `scenario:tool` | Makes a tool call, then replies |
| `scenario:slow` | A long reply you can stop |
| `scenario:error` | The model call fails with a 404, as a gateway does for a model your key cannot use |
| `scenario:retry` | A temporary failure: it waits, retries and then replies |
| `scenario:wait` | Says nothing for eight seconds before replying |

## From a script or another agent

`aic` is a command-line client of the running core. On the same device it finds the core by itself.

```
target/release/aic projects
target/release/aic cards <project>
target/release/aic send <project> <card> "do this" --wait --json
target/release/aic status <project> <card> --json
target/release/aic read <project> <card>
target/release/aic stop <project> <card>
```

`aic --help` lists every command and option.

For another AI agent (Copilot, Claude Code, Codex, or anything else that can run a shell command), [skills/aic/SKILL.md](skills/aic/SKILL.md) explains the commands, the usual sequence, how to wait for a lead and its workers, and the exit codes. It is written in the common skill format (a `SKILL.md` with a name and a description), so you can copy the `skills/aic` folder to wherever your agent keeps its skills, or simply tell the agent to read that file. It also needs `aic` on its PATH, or the full path to it.

The agent can give tasks to cards and read results. It cannot create projects or cards, or start the core; you do that.

## Where things are written down

| File | What it is for |
|---|---|
| [context/plan.md](context/plan.md) | The main record. What the tool is, every decision with its date and reason, what is built, what was planned and dropped, and what has never been verified. Start here to see where the project stands. |
| [context/how-it-works.md](context/how-it-works.md) | The same tool explained in plain words, with no code. |
| [context/flows/](context/flows) | One file per path through the system, saying what each step does and which code does it. This is what to read instead of the code. |
| [context/tasks/](context/tasks) | One brief per piece of work given to a sub-agent, with its plan, its real test output and its handover. This is the history of who built what. |
| [skills/aic/SKILL.md](skills/aic/SKILL.md) | Instructions for another AI agent that uses the tool through `aic`. |
| [AGENTS.md](AGENTS.md) | The rules agents follow when changing this repository. |

## Tests

```
cargo test --workspace
cd ui
npm test
```
