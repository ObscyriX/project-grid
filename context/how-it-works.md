# How it works, in plain words

A short tour of what this tool is and what happens inside it. For the details, each part has its own file in [flows/](./flows/), and the reasons behind the choices are in [plan.md](./plan.md).

## The idea

You work with AI agents through **cards**. A card is one agent with its own chat. You can use a single card like an ordinary chat assistant, or add more cards and let one of them, the **lead**, hand out work to the others, the **workers**.

You watch all the cards on one page. Each shows what it is doing right now, and you can open any of them to read its chat or talk to it.

## The pieces

```
   you, in a browser
          |
       the page            draws the cards and chats
          |
       the core            starts the agents, keeps the records
          |
   Pi, once per card       the agent itself: talks to the model, runs commands
          |
     your gateway          the AI models
```

- **Pi** is an existing agent program. It does the real agent work: it sends your message to a model, and reads files, edits them and runs commands when the model asks. This tool does not replace Pi. It starts one Pi for each card and listens to it.
- **The core** is a program that runs on the machine where the work happens. It starts and stops the Pi programs, writes down everything they report, and passes messages between cards.
- **The page** only shows what the core knows and sends your clicks and messages to it. It keeps no project data of its own, so you can close it and open it again without losing anything.

You install Pi and connect it to your gateway yourself. The tool assumes that is done.

## What happens when you send a message

1. You type in a card and press Enter. The page sends the text to the core.
2. If that card's Pi is not running yet, the core starts it, giving it the card's model, its instructions and the folder to work in.
3. The core passes your message to Pi.
4. Pi reports back piece by piece: the words of the reply as they are written, each command it runs and what came out, and how many tokens it used.
5. The core gives every piece a number, saves it to the card's log, and sends it to the page straight away. That is why you see the reply appear as it is written.
6. When Pi says it has nothing more to do, the card goes back to idle.

Because every piece is numbered and saved, a page that lost its connection asks for "everything after number 214" and catches up exactly, with nothing missing and nothing shown twice.

## How a lead hands out work

A lead is simply a card that has other cards under it. The tool adds a few lines to the lead's instructions explaining how to hand out a task: write a small marked block in its reply, naming a worker and saying what to do.

1. The lead writes a reply containing one or more of these blocks.
2. The core spots them and sends each task to the worker named. Several tasks in one reply start their workers at the same time.
3. Each worker does its task in its own chat.
4. When a worker finishes, the core sends its answer back to the lead as a new message, saying how many workers are still busy.
5. The lead reads the reports and carries on.

Workers cannot hand work onward, and a report can never be mistaken for a task. Those two rules are what stop cards from triggering each other in a circle.

## What each card keeps

Every card has a folder with a few plain text files:

- **Its instructions**, which you can read and change from the card.
- **Short notes**: what the card is for, where things stand and what comes next. The agent reads these before each task, so a fresh session, or a different model, can pick up where the last one stopped.
- **Detailed notes**: a longer running record, read only when the short notes are not enough.
- **A plan**: a checklist the agent keeps as it works. The page shows it beside the card so you can follow progress.
- **Scripts**: commands the agent saved because it expects to need them again.

The agent keeps the notes, the plan and the scripts because its instructions tell it to. Nothing forces it, so it can forget. The plan shows when it was last changed, which makes a stale one easy to spot.

## Where things are saved

Everything for a project lives in one folder: the list of cards, each card's files, and the saved chats. Nothing is written into the folder your agents work in, such as a code repository.

The cards, instructions, notes and plans can be saved with git from buttons on the page and pushed somewhere, so a project can be moved to another machine or shared. Chats stay out of git.

## Working on another machine

There are two ways, and both use SSH, which you set up yourself.

- **Run everything over there.** The core and Pi both run on the other machine, and your browser reaches the page through an SSH port forward. If the connection drops, the agents keep working and the page catches up when it is back.
- **Run the core here and only Pi over there.** The core starts each Pi through SSH. If the connection drops, that agent stops; the core starts it again, up to three times, and the chat continues, though a reply that was being written is lost.

For the second way, you add the other machine once in the project's Devices list, press Test to see that Pi answers there, and then pick that machine on any card. Each card has its own choice, so a lead can sit here while its workers run on a server. Nothing gets installed over there: the core only writes the card's few text files and starts the Pi you already have.

There is also a switch, off unless you turn it on, that lets other devices on the same network open the page without SSH. It is convenient at home. It is not encrypted, so on a network you do not fully trust, use SSH.

## When the model does not answer

Sometimes the trouble is not the tool or the agent but the model: the name is wrong, your key has no access to it, or it is slow. The chat then shows the provider's own message in red, with a button to pick another model and a button to try again. While a model is thinking, the chat shows how long you have been waiting, with a Stop button, so you can tell slow from stuck. The model list marks the models that failed last time you tried them.

## When something goes wrong

Start the tool in debug mode and it writes down what it does: each request from the page, each agent starting and stopping, each task handed over, and every message that passes between a card and Pi. Problems are also collected in one short file, so you, or an AI you ask, can look there first and then search the rest by card or by kind of event instead of reading it all.

## Other programs can use it too

A small command, `aic`, lets a script or another AI agent do what you do on the page: list cards, give one a task, wait for the answer and read it.

## What has and has not been proven

Everything was built and tested against a stand-in for Pi that plays back fixed replies. That checks the tool's own logic thoroughly. It does not check three things, which only real use can:

- that real Pi behaves the way its documentation says;
- that a real model follows the instructions for notes, plans and handing out work;
- that the remote paths work over a real SSH connection, and that anything works on Linux.

The first thing to do on a machine that has Pi is run the built-in check, described in the [README](../README.md).
