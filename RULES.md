# How DotCrew decides

The rules come from two sources: the public documentation of Claude Code, Claude and the OpenAI API,
and a look at real transcripts on one Mac in December 2026 (47 of Claude Code, 8 of Codex, about
2,500 tool calls). Numbers from a single Mac are a good start, not a law.

## Whose turn is it? (`src/turn.rs`)

A transcript says who has to act next.

| Last thing in the transcript | Next to act |
| :- | :- |
| A request by the person, or a tool result | the agent |
| An answer whose `stop_reason` is not a tool call; in Codex `task_complete` or `turn_aborted` | the person |
| A tool call without a result | the tool, or the person if the tool needs a permission |

Claude Code does not write down that it asks for a permission, so an open call is judged by its kind.
Only the first open call counts, since calls are answered in order.

| Kind of tool | Becomes a question to the person after |
| :- | :- |
| Question, plan to review | at once, in every permission mode |
| Reading, to-do list, helpers, waiting | never: these need no permission |
| Command, agent process known | 8 s without a new child process (30 s in `auto` mode); never once it has started one |
| Command, agent process not known | its own time limit, or the usual two minutes, plus 30 s |
| Change to a file | 10 s (real ones took 6 s at most); never in `acceptEdits` |
| Anything else, such as the web and MCP tools | 40 s (real web searches took 30 s at most) |

In `bypassPermissions` and `dontAsk`, and with Codex's policy `never`, only questions count. In `auto`
only questions and commands that never start count.

An agent that thinks writes nothing. It counts as working for 3 minutes, or for 10 while its process
runs (99 of 100 answers began within 46 s). A finished answer stays "done" for 15 minutes, an error
for an hour, a question for 3 hours. After that the session rests, and it leaves the list when its
process ends.

Known limits:

- A tool that is slower than its limit looks like a question until its result arrives.
- Two sessions in the same folder share their processes, so a command of one can hide the question of the other.
- As many sessions of a folder are "open" as agents run there, the newest ones first.

## Cowork (`src/cowork.rs`)

- Tasks of Cowork are looked for in `~/Library/Application Support/Claude/local-agent-mode-sessions`, in
  each task's own `.claude/projects`. The task's folder is named `local_<uuid>` or, in newer versions,
  with the first eight characters of the uuid.
- They all go by the project name "Cowork"; the title comes from the `local_<uuid>.json` next to the
  folder. "Open" opens the Claude app.
- Made from Anthropic's page on data storage and other public descriptions, and tested with made-up
  tasks only (2026-12-23): there was no real one at hand.

## Titles

- Claude Code writes titles into the transcript. One that the person or the desktop app has set
  (`custom-title`) goes before one that Claude Code made up (`ai-title`); of each kind the newest counts.
- Codex lists its titles in `~/.codex/session_index.jsonl`; there, too, the last entry counts.
- Without a title only the project name is shown.

## Helpers

A session with working helpers is working. When a helper asks something, its session asks.

- The amount of a session includes all its helpers, those that are done as well. Helpers whose transcript
  has not changed for seven days are not read any more and no longer count there.

## Tokens and money (`src/transcript.rs`, `src/prices.rs`)

- An answer is written in several entries that repeat its usage. It counts once, by its message id.
- Resumed and forked sessions begin with a copy of the old one. The copy does not count again.
- Tokens belong to the local day and the model they were used with.
- Prices are the official API prices on the day in `CHECKED_ON`, with separate prices for the two
  kinds of cache writing, for reading from the cache, for fast mode and for long prompts.
- Codex writes down no price tier, so its requests count at the standard price, and the higher price
  for prompts above 272,000 tokens applies to what was added between two entries.
- Models that are not in the list have no price. The amount then says "over", or "price unknown".
- Subscriptions are not billed this way. The amount is only a comparison.

## New versions (`src/updates.rs`)

- Once a day DotCrew asks GitHub for the list of its releases, through the system's `curl`. This is the
  only thing it does over the network itself. The request holds nothing about the person or their work, but
  GitHub sees the address of the computer, as with any web page. The settings can turn it off.
- A Mac gets the newest release with a DMG that is not a trial, Windows the newest one with a zip.
- Each new version is announced once, not in the quiet hours. The line in the window can be closed; the
  one in the menu stays.
- Nothing is downloaded or installed. A click opens the page of the release.

## Limits (`src/limits.rs`, `src/claude_link.rs`)

DotCrew reads no login data.

- Codex writes its limits into its transcripts. The newest entry counts.
- Claude Code is asked with `claude -p /usage --output-format stream-json`, and its `usage_report` is read,
  which the documentation of the Agent SDK describes and calls experimental. Claude Code gets the numbers
  from Anthropic with the person's login. On a real Mac (2026-12-23, Claude Code 2.1.337) this took 1 to 4 s,
  cost nothing, and left no session behind.
- It is asked every 5 minutes if a session of Claude has written something since, or if it gave no limits,
  and every 30 minutes otherwise.
- Without a `claude` command, the Claude Code that the Claude app has brought along is asked.
- Only the limits for five hours and for the week are shown, not those for a single model.
- If the person connected DotCrew to the status line (versions up to 0.1.1, or `--connect-claude`), the
  numbers that come in there count as well. A session that rests repeats old numbers; the time of its
  transcript tells how old they are, and newer ones win.
- The age of the numbers is shown.
- When a window has started anew, its old number is not shown any more.

## Notifications (`src/news.rs`)

Every question, error and finished turn is told once. Finished turns only if they took longer than the
chosen time and the person did not stop them. Nothing is told that was there when the app started, and
no result older than a minute.

- A click opens the project with the chosen program, or the Claude app for Cowork. If the folder has gone,
  DotCrew itself comes to the front.

## Login

DotCrew runs `claude auth status` and `codex login status` every 30 minutes, or every minute while a
login is missing. It uses only whether the answer is yes or no.

## Menu bar lights (`src/pixels.rs`)

One light per agent, at most six, in this order: fire red waits for the person, gold works, blue
sleeps, which means open but with nothing to do. The third style has no lights: the character keeps its
own colors, faint while nothing goes on, and some of its pixels flash while agents work, faster with
more agents. It stands still when macOS is set to reduce motion.

## The card in the menu bar (`src/menubar.rs`, `src/panel.rs`)

- Waiting sessions come first, then working and sleeping ones, eight in all. The window shows the rest.
- Large: the title, or the project if there is none. A waiting session also shows its question.
- A click on a session opens its project, on the limits the usage page. A click elsewhere or Esc closes the
  card; the arrow keys and Return work as in a menu.
- It opens without bringing the window to the front, also while the window is hidden.
- While the item is in the menu bar, closing the window and Command-Q only hide the app. "Quit" on the card,
  in the app's menu or in the Dock ends it. Without the item, Command-Q quits.
- `DotCrew --screenshot-card card.png` draws it into a file.

## Figures (`src/crew.rs`)

Each project gets a small mirrored figure, put together from seven heads, six faces, seven pairs of
feet and eight colors. The project's name picks them.

## Sounds

`scripts/make-sounds.py` makes the four sounds from plain waves.
