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

Newer versions of Claude Code note down in `~/.claude/sessions` that they show a question
(`"status": "waiting"`), and since when. This is certain: it counts at once and for as long as it is there.
The question is about the open call right before it, in the session or in one of its helpers. Tried with
version 2.1.358 in a terminal (2026-12-25).

Transcripts do not say it. So for older versions and for Codex, an open call is judged by its kind.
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

When the terminal of a session is closed, it stops working and asking at once. Claude Code notes down which
process works on which session (`~/.claude/sessions`), so that is certain. Notes from another system, such as a
container, are left alone.

- A shell can turn into Claude Code (`exec claude`) and keeps its process number. On a Mac its name changes then, so
  each scan reads the names of all processes, and the command and folder of those that are new, less than 10 s old,
  agents, or different from the last time. About once a minute it reads all of them. Reading every command every two
  seconds took most of the work of the whole app.
- In a terminal of an administrator, Windows hides the folder and the command of a process from DotCrew. There the
  note of Claude Code names the folder. Codex writes no such note, so nobody knows whether its session is still open.
  `scripts/windows/admin.ps1` tries this on GitHub's computer.
- A session whose terminal was closed before DotCrew started has no note any more. It counts as ended if every
  agent process in its folder has a note and none of them names it.

Known limits:

- A tool that is slower than its limit looks like a question until its result arrives.
- Two sessions in the same folder share their processes, so a command of one can hide the question of the other,
  unless Claude Code notes down that it asks.
- As many sessions of a folder are "open" as agents run there, the newest ones first.

## What a turn has changed (`src/changes.rs`)

- Claude Code writes the patch next to the result of a tool that changes a file (`toolUseResult`), and the
  changes that a command made (`bashEditDiff`). DotCrew counts the files and the lines that came and went.
- Every request of the person starts the count anew. What helpers changed since then counts as well.
- The lines of all changes are added up: a line that is changed twice counts twice, unlike in `git diff`.
- Files in folders for temporary files and in `.claude` do not count, unless the project is there.
- If nothing is known, nothing is shown, never "no changes". Codex writes its patches in the middle of
  scripts, so its sessions show none.

## All changes of a session (`src/edits.rs`, `src/review.rs`)

- The page behind "changed files" reads the whole transcript in a thread, and those of the helpers, as soon as the chat is
  open. The largest real one, 344 MB, took 1.3 seconds. For a session inside of a Linux it waits for the click.
- The lines come from the same places as above. Codex has none after the fact, so the patches that it was about to
  apply are shown, unless the result says that this has failed.
- A command can change more files than Claude Code writes down: it keeps the lines of at most five of them. For the
  others the page shows the number of lines, or says that nothing is known.
- One change keeps 400 lines of 600 letters each, and shows 60 of them at first.
- What the person had asked for is the last thing they have said before the call. "See it in the chat" goes to the call;
  for a change of a helper it goes to that request.
- "Open file" is there if projects open in an editor. Else the button shows the file in its folder: opening it with
  the program that the system has chosen could start it.
- `DOTCREW_EDITS=1` shows the page in the pictures of a debug build, and the name of a file chooses that one.

## Finished work that nobody has looked at (`src/seen.rs`)

- A finished turn gets a star until the person opens its session or its project, clicks its notification, or
  writes the next request. Such a session stays in the list as long as its process runs, for seven days at most.
- Only turns that took longer than the chosen time for notifications count, not those that the person stopped,
  and nothing from before the version that has brought this.
- "Mark finished work until I have looked" in the settings turns it off.

## Past sessions (`src/past.rs`, `src/search.rs`)

- The newest 600 transcripts are read when the search opens, of each only the start and the end. Sessions of
  helpers and of programs (`claude -p`, `codex exec`) are left out.
- The search looks at the title, the project and the first request, and needs every word.
- Then a thread reads everything that was said in these sessions, the newest first, and stops when the search is
  closed. Nothing of it is written to a file: it stays in memory until then. Results of tools longer than 16 KB are
  skipped before they are parsed, which is why hundreds of megabytes take about a second.
- A place fits if every word is in that text or in what the session is about, and at least one of two letters or more is
  in the text. Two places are shown for each session, and all of them after a click.
- A click opens the chat at that place: it is read from 2 MB before it, without the limit of 600 pieces, and the
  words are marked there. The place has the same number in both, the position of its line in the file.
- `DOTCREW_FIND=<words>` shows the search in the pictures of a debug build, and `DOTCREW_GOAL="<piece> <words>"` a place in a
  sample chat.
- "Go on" opens a terminal in the folder of the session and runs `claude --resume <id>` or `codex resume <id>`.
  On a Mac this goes through a small script in DotCrew's own folder, which deletes itself. For a session that is
  still open there is no such button. If the folder is gone, only the command can be copied.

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

## Full conversations (`src/full.rs`)

100 % is the point at which the agent sums up what was said before, not the end of the model's window.

- Claude Code: the size is what the last answer was given for (input and both kinds of cache). By default it sums up
  33k before the end of a window of 400k, or of 200k for older models. `~/.claude/settings.json` can change
  that (`autoCompactWindow`, also for each model, `autoCompactEnabled`, and two variables in `env`). If a session
  was summed up before, that point counts instead. If it goes on beyond the point, it has the window of 1M.
- Codex writes down its size and window. It was seen to sum up at 94 % of the window.
- Told once for each session, at 85 %, and never if it was that full when the app started.
- Not known: a window that was chosen only for one start, in the shell or in the settings of one project.

## Silent agents (`src/still.rs`)

A session of Claude Code counts as silent if all of this is true. It stays "working"; DotCrew says that it is
quiet, not that it hangs, because nobody can know that from outside.

- Claude Code itself says that it is busy (`~/.claude/sessions`), and nothing new has come from it or its helpers
  for 10 minutes. Time during which the computer slept or the app did not run does not count.
- The command may not take longer than that: a limit that the agent gave it is waited for, and tools that wait on
  purpose never count.
- All programs that it has started together used less than about 2 % of one processor for 5 minutes. So a long
  test is no silence, but one that only waits for the network may look like it. A build can be many short programs,
  of which a look every 2 s sees only a part, so each new one counts for at least 0.1 s.
- Such a session that thinks without a command is shown as working for up to an hour, then as resting.
- Not for Codex and WSL: they do not say whether they are busy.
- `cargo test a_real_silence -- --ignored` tries it with real programs and takes six minutes.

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

## The day (`src/day.rs`)

- A piece of work is a turn that ended by itself today: not one that the person stopped or that failed.
- The agents' time is the time between the entries of a turn. A gap of more than ten minutes does not count: it
  was a question, or the computer slept. The project with the most time is the busiest one.
- How long the agents waited is what the app itself has seen while it ran. Two that wait at the same time count
  once. It is kept over a restart, and for seven days.
- The notice comes once a day, at the chosen hour or later, unless nothing got done or it is quiet time.
- The week is the last seven days, today included. On Sunday, which makes that Monday to Sunday, the notice tells
  about the week in place of the day; a switch turns that off. Versions up to 0.1.13 forgot at midnight how long
  the agents had waited, so the first week says from which day on it is known, and its notice leaves it out.

## Permission questions (`src/ask.rs`)

- Tried with Claude Code 2.1.357 on 2026-12-24: the hook `PermissionRequest` runs while the terminal asks as
  well. Its answer counts like a key there. If the person answers in the terminal first, the hook goes on
  running, so DotCrew looks into the transcript for the result and takes its question back.
- Claude's own questions (`AskUserQuestion`) can be answered as well: the hook sends the questions back with the
  answers, as Claude Code's documentation describes. Several picked answers are joined with ", ", and own words
  stand there as they were written. One to four questions with two to six answers each, and only if there is
  nothing in them that DotCrew cannot show, such as a preview. Those stay in Claude Code.
  DotCrew never picks an answer itself.
- Several questions come one after the other, and nothing goes out before the person has seen all answers
  together and clicked "Send". The answer to a single question goes out at once, unless more than one can be
  picked or it is in own words. The card and the window are always at the same question.
- Plans to review (`ExitPlanMode`), tried with Claude Code 2.1.358 on 2026-12-26: a plain "allow" is ignored and the
  terminal goes on asking. With the same input given back, the plan is approved. DotCrew also sets the mode
  `default`, which is "manually approve edits" in the terminal, so that a plan never leads to steps without a
  question. The words of the person go back as the reason of a "deny", and Claude reads them. If the plan file has
  changed since the request, as with ctrl+g in the terminal, the click is not passed on. A request with more in it
  than a plan stays in Claude Code.
- On Windows, Claude Code asks only in the terminal about a path with a colon in the middle, such as `a at C:\x.md`: it
  calls no hook at all, so DotCrew cannot know of it (seen on 2026-12-26).
- A change of a file is shown line by line (`Ask::change`), with nothing left out. Lines in both texts stand there once.
- "Always allow" gives back the `permission_suggestions` of Claude Code unchanged, and Claude Code stores them itself,
  as with "don't ask again" in the terminal. DotCrew only offers it for plain rules that allow something in this
  project or session, and only if every rule can be read in full. It never offers it for whole folders, for a
  change of the mode, for a whole tool other than the one that asks, or for commands that may be hard to undo.
  An answer for good needs a request that contains the same rules.
- The answer file can still be read by the versions before, because one of them may be waiting during an update.
- The hook says nothing, and Claude Code asks as always, if the app does not run, if nobody sits in front of the
  terminal (`claude -p`), or after 55 minutes.
- An answer belongs to one request with its whole content. If that has changed or gone, the click does nothing.
- The app and a waiting question each touch a file to show that they are there. While the computer sleeps,
  neither can. After a gap of 5 s or more, each gives the other time again, so the question stays. Claude Code
  itself ends the wait after an hour; whether sleep counts for that is not known. Then the session still
  shows as waiting, and only the buttons are gone.
- "Allow" and the answers to a question do nothing in the first 0.8 s after a question appears or moves, so a
  click meant for something else cannot hit it. After a click that leaves the card open, nothing on it does in
  that time: the card gets smaller, and a double click on "Next" would otherwise end on "Quit".

### Codex (`src/codex_link.rs`)

- Tried with Codex 0.180.0 on 2026-12-26: the hook `PermissionRequest` runs before Codex asks, and the terminal shows
  only the `statusMessage` until it ends. An answer counts, and no answer lets Codex ask by itself.
- So the question goes back to Codex as soon as the program around it is in front, or at once if it already is. It
  also goes back after 30 s if that program is not known, and after 6 s if the session is not in the list.
- Codex can serve several terminals from one process in the background. The programs around every Codex in the same
  folder count, not only those around the process that asks.
- Codex runs the hook also for requests that a second model reviews (`approvals_reviewer` in the last `turn_context`).
  Those, scripts, and helpers of scripts are left alone.
- Trust belongs to the place of a hook in the list and to its whole text. So ours goes to the end, an empty group stays
  in its place if others follow, and command, time and message must not change without need. DotCrew never writes
  the trust itself: that decision belongs to the person.
- On Windows, Codex gives the hook to PowerShell or `cmd`. The line has to work in both. DotCrew says so and changes
  nothing if its own path has signs that one of them reads in its own way.
- Codex refuses an answer with rules for later, so there is no "Always allow".

## The chat (`src/talk.rs`, `src/chat.rs`)

- A click on a session opens it. The transcript is the only source: nothing is started or kept for the chat, and the
  session goes on where it was opened.
- The transcript gets a paragraph when it is complete. While a chat is open, `Live` says so in `<session>.watch` every 4 s,
  and the mod writes the words that are being written into `<session>.live`, four times a second at most. Nobody looks:
  nothing is written. Once the transcript has them, they are shown from there.
- Transcripts can have hundreds of megabytes, mostly results of tools. The last 2 MB are read, and up to 32 MB until
  there are 12 texts. "Show what was before" goes on until there are 24 more, however far back they are. At most 600
  pieces stay in memory until then. What was open stays open, also when a stretch of work now begins further back.
- A thread looks at the size of the file every 0.4 s while the chat is open and the window is there. Files inside of
  WSL are read only when the list says that they have changed, because looking would keep the Linux awake.
- The person's words: `user` entries and `queued_command` attachments whose `origin` is `human`, missing, or ours
  (`asUser`). Helpers, summaries, reminders and output of commands are left out.
- What lies between two texts becomes one line, such as "3 looks, 1 file changed". It opens to every call, and to the lines of
  a change (60 at most).
- Questions and plans become part of the chat once they are answered. Until then the box with the answers has them.
- The head has only the changed files, the i and the side. Everything else about the session is in the info tab.
- The list of the chats has the same groups as the list of the sessions. A row has the time at its right, and says "Error"
  where that is the reason for "Your turn".
- The steps of the agent and the queue stand in one box with the field, and do not scroll away. Folded, each is one line: the
  step at work with its number, and the next task. What the person unfolds stays so for all chats (`dock_open`). A queue that
  has halted because of a problem says why even when folded, and its box has the colour of the fire.
- The hint below the field shows once something is written there, and at once if it is about a problem.
- Words that were sent stand below the chat until the transcript has them.
- Up to 12 texts of 300 letters can be kept for later. They are in `store.json`. A click sends one the same way as the
  field does, and only when a text could be sent; if something is in the field, it is added there instead. There are none
  at first. `DOTCREW_SAYINGS=a|b` has samples for pictures.
- "New chat" starts `claude` in a terminal beside the chat, in a folder that had a session before or in any other. The first session
  that then says in `<session>.here` that it is in this folder is taken for the new one. Without the mod it is the first new one in
  the list. As soon as it takes words, its terminal folds away, unless the person had something open there. Until then it is in
  sight, because Claude Code can ask whether it may trust the folder.
- "Go on" does the same with `claude --resume`, and with `codex resume` in the list of past sessions.
- A new chat that was left before its first words keeps a row at the top of the list, or nobody could reach its terminal.
- These sessions end with DotCrew. The question before quitting and updating says so, and that the next start offers all of them. With
  "Run new chats inside DotCrew" off, a terminal window of its own opens, and the session outlives DotCrew.
- Cowork and sessions inside of WSL can only be read. Codex takes words while it has the session open, see below.
- Since 0.180 Codex notes the words of both sides as items (`item_completed` with `UserMessage` and `AgentMessage`).
- Only addresses that begin with `http://` or `https://` open with a click, because an agent can write anything. The
  pointer shows the address first. That of a file is shown in the same way, but opens nothing.
- A table (`src/table.rs`) has thin lines between its rows and takes the whole width. Where a column would get narrower
  than 120 points although it has more to say, each row becomes a group: its first cell in bold, the others below it,
  each with the name of its column. Nothing is cut off and nothing has to be scrolled sideways. Cells beyond the last
  column are added to the last one. Lines with `|` that are no table stay as they are written.
- The time and the button for copying stand under the last words of a turn. It copies them as the agent wrote them, with
  their marks. Each box of program text copies itself.
- `DOTCREW_CHAT=<session>` shows a chat in the pictures of a debug build, with `+` everything is open, and `new` is the
  choice of a folder, `started` a chat before its first words. `DOTCREW_NO_TERMINAL=1` keeps a debug build on the Mac from opening one.

- The steps of the agent (`src/todo.rs`) come from its own calls: `TodoWrite`, `TaskCreate` and `TaskUpdate` of Claude Code,
  `update_plan` of the Claude app and of Codex. They stand below "Thinking it over" while it works, and only if they belong
  to what the person has asked for last. In the list, the step it is at takes the place of "Thinking it over".

## Beside the chat (`src/side.rs`, `src/term.rs`, `src/screen.rs`, `src/web.rs`)

- Each project folder has one place for its terminals and its browser, whichever of its sessions is open. The chat keeps at
  least 360 points; without room for three columns the list goes away, and "Back to the list" takes its place.
- The terminal runs the person's own shell: `$SHELL -l` on a Mac, PowerShell on Windows, the shell of the Linux for a folder
  inside of WSL. `alacritty_terminal` does the emulation. Nothing is typed there that the person has not typed.
  The agent of a new chat is part of the command that starts the shell (`-c`, `-Command`), and the shell stays when it ends. On
  Windows it goes through `cmd /c`, because PowerShell would take `claude.ps1`, which it may not run.
- The button above the chat opens a menu as long as nothing stands here: a terminal, the browser, or both above each other.
  Later it folds all of it away and back, and the plus after the tabs has the menu.
- A tab can be pulled (`src/panes.rs`): into the middle of a pane or among its tabs it joins them, at an edge it divides the pane.
  What the mark shows is exactly what comes of it. Each pane keeps 200 by 150 points. If the window gets too small for all of
  them, there is one pane with all tabs until there is room again. Escape lets go of a tab. The arrangement ends with the app.
- The page goes away while a menu is open or a tab is pulled, because it would cover both.
- Folding it away or closing the window ends nothing. The cross of a tab asks once more if something runs, and so do quitting and
  updating, because all of it ends with the app. On a Mac a job in the background of a shell does not count.
- What a program prints cannot reach the clipboard or read it. A paste loses its control characters, so that it can neither
  end itself nor press keys.
- Letters of a program that could not be read on our ground get lighter or darker, up to a contrast of 4.5.
- Shift+Enter sends Escape and Enter, which begins a new line in Claude Code and Codex.
- The browser is the one of the system: WebKit on a Mac, WebView2 on Windows. It opens `http` and `https` only, and downloads
  nothing. What wants a window of its own opens in the person's browser. A Mac shows pages without encryption only from
  this computer and its own network.
- An address on this computer is first asked whether anybody answers, and again every 2 s until somebody does.
- A click on a link of the chat opens here, unless the person has turned that off in the settings; with Cmd or Ctrl held it opens in
  their own browser. A link of the terminal, or any link with the setting off, opens here only if it leads to this computer.
- An agent shows a page here with the tool `open_page` of the mod, after Claude Code's own question for permission. The mod
  writes `<session>.page` into `words`, and `<session>.opened` answers with the title.
- An agent reads and uses the page (`src/hand.rs`, `src/web/hand.js`) with `read_page`, `use_page` and `see_page`, by the same two files.
  These wait behind Claude Code's search for tools, so that they cost no tokens in a session without a browser.
- The person allows it above the page, for each session and each site (scheme, name and port), and can take it back there. A no
  stays a no until the person changes it above the page, however often the agent tries. Nothing of
  that is kept after DotCrew ends. The script checks the site again before each step, because a page can go somewhere else in
  between. Of a site that is not allowed the agent hears neither the address nor the text.
- It works only while the chat with the page is open, so that the person can see it. A pixel pointer shows where it clicks.
- It never fills in passwords, card numbers or codes, and does not say what stands there. Text that nobody can see is left out,
  and what comes from a page says that it is from the site and not from the person.
- A link that wants a new tab opens in the same page when the agent clicks it.
- `DOTCREW_ASKS=1` with `DOTCREW_SIDE` shows the question in the pictures of a debug build.
- The phone in the row of the browser makes the page 390 points wide.
- At most three pages stay loaded. The page lies above everything that DotCrew draws, so it goes away under a question.
- `DOTCREW_SIDE=shell`, `web` or an address shows it in the pictures of a debug build, `DOTCREW_LEAVE=1` the question.

## The info tab (`src/facts.rs`)

- Its first part is the session itself: task, model, tokens and activity, the button that leads to the project or the terminal, and
  "Save chat". Below that it shows three things about the chat on the screen: what runs in the background, the files it has made, and the files with rules
  and notes that its agent reads. It only shows. A task belongs to the agent, so there is no button to stop one.
- Claude Code notes in the transcript when something begins in the background (`backgroundTaskId`, `async_launched`, a monitor) and
  when it ends (`<task-notification>`, `TaskStop`). The same end is noted up to three times; the first one counts. Such a note only
  counts where Claude Code writes it, not in the text of somebody who talks about it.
- What another process of the agent has begun before ended with it, although nothing notes that. It shows as stopped.
- What failed stands above for half an hour. After that it goes to the others that have ended.
- Files are those that the agent has sent (`SendUserFile`), and the new ones among the changes of the project. A click shows words, program
  text, PNG and JPEG inside of the tab (`src/peek.rs`). Other documents, sound and video open in the program of the person.
  Everything else could be a program itself, so it only shows in its folder.
- Reading a file changes and starts nothing. Of long ones only the beginning shows: 100,000 bytes of words, 2 MB of program text.
  It is read again after a change.
- The notes of Claude Code lie next to the transcripts, in `memory`. `MEMORY.md` gives their order, titles and a line about each;
  only files of that folder count, whatever the list says. Notes that it does not list come after them.
- The i above a chat opens the tab, and a second click leaves everything as it was before: the tab in front, and whether the side
  was folded. The parts of the tab fold as well, and that is kept in the settings (`info_folded`).
- Codex notes nothing about the background, so that part is missing there. Its files with rules are `AGENTS.md`.
- The transcript is read while the tab is on the screen, and forgotten ten seconds after that. 430 MB took 2.6 seconds.
- `DOTCREW_SIDE=info`, `notes` or `note` shows it in the pictures of a debug build. `DOTCREW_TRY=<transcript> cargo test -- --ignored --nocapture
  a_real_transcript` counts what is found in a real one.

## After a new start (`src/left.rs`)

- `left.json` keeps which chat was open, what stood beside the chats of each project, and which chats ran in terminals of
  DotCrew. It is written when something has changed and stayed so for four seconds, and once more when DotCrew quits. When a computer
  shuts down, the agents end a little before DotCrew does, and that must not count.
- The next start puts everything in its place. A terminal starts anew and a page loads only once somebody sees them. What stood
  in a terminal is gone.
- Agents are never started without the person, because they can use tokens. One line names the chats that have stopped, and
  one click goes on with all of them, each in a terminal of its own out of sight. "Close" forgets them. One that the person has
  gone on with somewhere else is left out.
- Which chat runs in which terminal is known by its process, and by the name in the command while it rests. A chat without a
  first word has nothing to go on with.
- Folders inside of WSL do not come back, because looking for them would wake the Linux.

## Saving a chat (`src/keep.rs`)

- "Save chat" under "Details" writes the whole transcript as Markdown to the place that the person picks in the system's dialog.
  Of commands and changed files it holds only the one line that the chat shows too, not their contents.

## The next task (`src/send.rs`)

- Off at first. Turning it on puts a mod of three files into `~/.claude/skills/dotcrew`. A folder of that name
  that is not ours, or a link, is left alone, and turning it off removes only our files.
- Each session with the mod writes `<session>.here`, with its folder in it, into DotCrew's folder `words` every 30 s. After 80 s without it, or
  when Claude Code says goodbye, the session takes no words. `/clear` gives it a new name, so the file moves as well.
- Words go into `<session>.json`, which only the person may read. The mod looks once a second, moves the file away
  and submits the text as the person's own. Whoever moves the file first has it: that is how "Take it back" works.
- A text from the clipboard with more than 10 lines or 800 characters becomes a sign (`src/paste.rs`). Drafts, lines and
  `Message::text` hold the sign, and only `Message::whole` and what is saved for the next run hold the text. The cursor takes a
  sign as one character, because half a sign would lose the text. More than 100,000 characters in one message become a file in
  `pasted`. The field itself has no limit: egui cuts without a word.
- `<session>.state` says what became of it: `taken` (it may still wait for the end of a turn), `begun` or `refused`.
  Words that were refused, or that nobody took for 15 s, go back into the field. The mod takes none older than a minute,
  and DotCrew throws away what is left from an earlier run.
- Nothing is sent that the person has not sent or queued with a click, Enter in the chat, or Command (Ctrl) and Enter in the list,
  and only one text at a time for a session.
- After Esc in the terminal it takes nothing until the person has said something there. A turn that was ended from DotCrew
  has no such effect.
- `<session>.here` has a second line with what the mod can do (`stop now live commands next`). A session that still has an older
  one gets no buttons for that, and a hint to run `/reload-plugins`.
- **Stop**: `<session>.stop` ends the turn that runs (`$.turn.abort`). The transcript says nothing about that, so the mod
  writes the time into `<session>.stopped`, and `Transcript::stopped_at` ends the turn in the list. Esc has to be pressed
  twice, because before it only led back to the list.
- **Tell it now**: `"now": true` goes into the turn that runs, after the tools that are at work (`wait: false`). Enter still
  queues, and Command (Ctrl) and Enter tells it now. The queue does not wait for a turn after such words.
- **Commands**: only those that the mod has listed in `<session>.commands`. Of the ones of Claude Code itself these are the
  few that only start work. `/usage`, `/model` and others open a window in the terminal, and the session then takes nothing
  until somebody closes it there. `/clear` would give the session another name.
- **Where words come from**: Claude cannot see which app the person writes in, so a note goes beside words from DotCrew, which only
  Claude reads (`$.session.append`). A hook on `prompt.submit` would not do, because a mod does not hear its own prompts. If a turn
  runs, the note waits until that is over, else it would join one of its requests.
- **What to say next**: after a turn, and only while somebody looks at the chat, the mod asks Claude for one line
  (`$.model.fork`, which finds the conversation in the cache) and writes it into `<session>.next`. It stands dimly in the empty field,
  and Tab takes it. Nothing is asked for later than 4 minutes after a turn, because the whole conversation would then have to be read
  anew. Claude Code's own guess for the terminal is left out meanwhile. It is never sent by itself and never begins with `/`.
  `DOTCREW_GUESS=1` with `DOTCREW_SEND=1` shows it in the pictures.
- **Files** go along as paths in the text, because a session takes nothing but text. A pasted picture is kept in the folder
  `pasted` for 14 days. Claude Code may ask before it reads a file outside of the project.
- Scripts (`claude -p`, the Agent SDK) take no words. In the Claude app and VS Code there is no terminal either, but
  `CLAUDE_CODE_ENTRYPOINT` names them. `CLAUDE_CODE_SESSION_ATTENDED` is only there for hooks, not for a mod.
- Tried with Claude Code 2.1.358 in a terminal, and started as the Claude app does it, with a stand-in for the model. `scripts/windows/send.js` tries it on
  GitHub's Windows computer.
- A session that was open before the switch was turned on gets the mod with `/reload-plugins`. This was tried in a terminal
  and with the Claude Code of the Claude app, started as the app does it. The hint names the place by the `entrypoint` of
  the transcript.
- `DOTCREW_SEND=1` to `5` shows the states of the field in the pictures of a debug build, and
  `DOTCREW_FROM=claude-desktop` makes the samples come from the Claude app.

### Words for Codex (`src/codex_say.rs`)

- Codex 0.180 keeps a queue for each session, and the Codex that has the session open takes the next words from there when it is
  free: at once after a turn, and within about seven seconds while it rests. DotCrew starts `codex app-server` for a moment, asks for
  `thread/queue/add`, and ends it. Nothing is installed, so there is no switch. `CODEX_HOME` is the folder above `sessions`.
- The words go through the input of that program, because a command line can be read by every other program.
- Only while a Codex has the session open: it holds a lock on `thread-writer-locks/<id>.lock` for that long. The file alone
  says nothing. Words that wait when the session closes are taken out of the queue after 15 seconds and go back to the person,
  or they would begin some day, when somebody opens the session again.
- They have begun when the transcript names our `clientUserMessageId`. Until then `thread/queue/delete` brings them back.
- A Codex that does not know the question is too old, and the next one that is found is asked: first those that run, then the
  person's own, then the one inside of the app of OpenAI. One that gives no answer is the last, or the words could go twice. A session
  that is free for a minute and leaves its words in the queue is open in an older Codex, and they go back as well.
- A Codex in a terminal leaves its sessions with a process in the background, which holds the lock and takes words after the terminal
  was closed as well.
- No stop, no words for the running turn, no suggestions and no `/` commands: this way in has none of them.
- Tried with Codex 0.180.0-alpha.5.1 and a stand-in for the model on a Mac: in a terminal, and as the desktop app runs it.
  Not tried: the desktop app itself, and Windows.

### The queue (`src/line.rs`)

- What the person writes while the session works, has a question open or has something in the queue goes to its end. While the queue is
  halted and the session is free, "Send" sends at once.
- The next one goes out when the last turn has ended well and began after the last text was sent. Transcripts are read every two seconds,
  so the turn that is over in the window can still be the one before.
- It halts after an error, a stop by the person, 90% of a limit (only known if Claude's limits are on), a closed session, or when
  the session does not take the words, which then are the first again. Only "Go on" starts it, for one turn that has ended badly and
  for the one limit that has halted it. Questions of an agent are never answered: the queue waits.
- A halt at a limit is the only one that can end without a click, and only if the person has ticked that for this session. It ends a minute
  after the time that Claude has named, or when a report shows much less than before. All other checks then come anew, so a full week halts
  it again. Of several full limits the one that takes longest is named. A turn that a limit has cut off counts as failed: its work is not done.
- While it waits, the card does not have the colour of the fire, its notification has no sound, and new words join the queue.
- After a sleep of the computer the notes of all sessions look old. `Outbox::is_waking` keeps the queues still until they had time for new ones.
- `store.json` keeps it, and with it a text that is on its way until the session has it. After a new start of DotCrew everything is halted, so
  that no tokens are used without the person.
- It moves in `background_tick`, so also with the window closed or covered. Both were tried with the real Claude Code.
- `DOTCREW_LINE=runs`, `paused`, `failed`, `limit` or `waits` fills it in the pictures of a debug build, together with `DOTCREW_SEND=1`.

## Keys

- Command (Ctrl on Windows) and N begins a new chat, K searches, 1 to 9 open the chats in the order of their list. On
  Windows they are left to a terminal that has the keys.

- `DOTCREW_KEYS="4 say hello|5 Enter|9 Escape"` types in a debug build, so that the program can be tried together with the
  real Claude Code. The window has to be in sight, because a covered one draws nothing.

## Quick hands on a slow computer (`src/order.rs`, `src/screen.rs`)

- Where a picture takes a quarter of a second, a press and the moves after it reach egui together. egui looks for what was pressed at
  the last place of the mouse, so a tab that was pulled quickly stayed where it was. What comes after a press or its end, once the
  mouse has moved on, now waits for the next picture.
- A terminal counts the presses one by one. Two of them without a picture between them belong together, whatever the clock says.

## First steps (`src/guide.rs`)

- Only for somebody new: at the start none of `settings.json`, `store.json` and `app.ron` was there. The mark for
  it stays in `store.json` until the person has gone through or skipped, so nobody who updates gets it.
- It stands above the list, so a question of an agent can be answered while it is open.
- macOS is asked for notifications only at the second scene or at the end, not at the start of the app. macOS asks
  a person only once.
- On Windows a scene of its own shows how to take the icon out from behind the "^", until Windows 11 has written
  down that the person did (`Control Panel\NotifyIconSettings`). DotCrew only reads this: the choice is theirs.
  The "^" in its picture is a button of Windows, the only such sign in the app. The names in the Windows settings differ between versions, so the text describes the list.
- Each scene has a moving picture (`src/lesson.rs`) with the chosen pixel and without words. It is drawn ten times
  a second, only while the scene is open, and stands still for people who do not want motion. When the card, the
  notification or the icon changes its place, the picture has to follow.
- The last scene lets the person switch on sending. It is off until they do. Whoever does it here never has to connect
  a session, except those that are open at that moment, and the scene says so only if there are any.
- `DOTCREW_GUIDE=1`, `2` or `3` shows a scene in the pictures of a debug build, `4` the one about the icon, `5` the chat.
  `--screenshot-lessons <file> <mac|win>` draws all pictures at some moments, also those of the other system.
- Signs that cannot be seen or that change the direction of the text are written out, like `<U+202E>`.

## WSL (`src/wsl.rs`)

- One script in each running Linux tells about processes and transcripts: every 4 s while an agent runs there,
  otherwise every 40 s, so that a Linux without work can end after its 15 s.
- Files in it are only opened right after it has told of a change. A sleeping Linux is never started, and what
  it had used still counts.
- Only the usual user of each Linux is looked at.

## New versions (`src/updates.rs`)

- Once a day DotCrew asks GitHub for the list of its releases, through the system's `curl`. This is the
  only thing it does over the network itself, apart from the pages that the person opens beside a chat. The request holds nothing about the person or their work, but
  GitHub sees the address of the computer, as with any web page. The settings can turn it off.
- "Check for updates" in the settings, under App, asks at once, also while the daily question is off. What it finds is
  shown there and not announced by a notification as well.
- A Mac gets the newest release with a DMG that is not a trial, Windows the newest one with a zip.
- Each new version is announced once, not in the quiet hours. The line in the window can be closed; the
  one in the menu stays.
- A release can hold a signed note, `DotCrew-<version>-<mac|windows>.update` (`src/signed.rs`): what is new,
  and a signature of the file. DotCrew then shows what is new and "Update now". Without the note, or if its
  signature does not fit, a click opens the page of the release.
- Nothing is installed without that click. The new program is tried first, then takes the place of the old one
  (`src/install.rs`). The old one ends only when the new one says that it runs; otherwise it gets its place back.
- `scripts/try-update.sh` tries this on a Mac, `scripts/windows/update.ps1` on GitHub's Windows computer.
- On Windows there is also a setup program (`scripts/windows/setup.iss`). It puts DotCrew into the person's own
  folder, `%LOCALAPPDATA%\Programs\DotCrew`, so that "Update now" can change it without an administrator. The zip
  and its note still have to be in every release: the app updates itself from them, not from the setup program.
- A program that was installed this way keeps its version in the Windows list of apps up to date, and takes over
  "Start at login" and Claude's status line from a copy of the zip (`settle` in `src/win/install.rs`). `--leave`
  undoes this before the app is removed. `scripts/windows/setup.ps1` tries all of it on GitHub's computer.
- For a release: write what is new into `scripts/notes.json`, then run `scripts/sign-update.sh` for the DMG
  or the zip, and publish the note with it. The key for it is not in this repository. If it is lost, people
  have to get the next version from the page by hand.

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
- When a limit runs out is a guess (`src/budget.rs`), shown from 20% on and only if it comes before the
  window ends. For windows of up to a day it goes by the reports of the last hour, if they span 15 minutes
  or more; otherwise, and for the week, by the average since the window began. The card shows the first one.

## Notifications (`src/news.rs`)

Every question, error and finished turn is told once. Finished turns only if they took longer than the
chosen time and the person did not stop them. Nothing is told that was there when the app started, and
no result older than a minute.

A project can have its notifications with sound, without sound, or not at all; one setting is for all the projects
without a choice of their own. What was held back counts as told. The list, the menu bar and the card show
every project either way, and notices about limits, the day and new versions do not belong to a project.

"Quiet for 1 hour" (`src/hush.rs`) holds back every notification, also those about limits, the day and new
versions. It outlives a new start of the app and ends early if the clock is set back. At its end one
notification counts the questions and errors that began since and still wait, and the results that nobody has
looked at. There is none if nothing is left, if the person ended it by hand, or if the night's quiet hours
have begun. Projects that are silent or off stay so in it.

- A click opens the chat with the session (`src/chat.rs`). Whether it does shows at the click, not when the
  notification is sent: by then the question can be answered, or the setting changed.
- A question that cannot be answered in DotCrew leads to where it was asked, because the chat would be a dead end.
  So does everything if "Open the chat from notifications and the card" is off, or if the session has gone:
  a question to its terminal, all else to the project with the chosen program, or to the Claude app for Cowork.
  If the folder has gone, DotCrew itself comes to the front.

## Login

DotCrew runs `claude auth status` and `codex login status` every 30 minutes, or every minute while a
login is missing. It uses only whether the answer is yes or no.

## Colours (`src/theme.rs`)

- Four themes: Fireside (what a new person gets), Ink, Night and Paper, the only light one. All code asks `hues()` for a colour by its
  task, never for a fixed one.
- In each of them the fire is only for "your turn", and gold for what comes next. A test holds every pair of text and ground to a
  contrast of at least 4.5, body text to 7. Nothing quiet is written on what is selected. "Your turn" as words has a brighter
  colour of its own, `fire_text`.
- No words in the window are smaller than 13 points. The card of the menu bar and the picture of the day have sizes of their own.
- A box that is ticked is filled with gold (`ui::check`).
- The figures get darker on Paper, and the samples of the menu bar in the settings are those for a light one.
- The room, the pictures of the first steps and the picture of the day always look the same.
- Words in a chat are 15 points with lines of 24, as in Claude's own app for Korean; program text is 13 with lines of 20.
- `DOTCREW_THEME=Ink`, `Night` or `Paper` takes a picture in that theme.

## Menu bar lights (`src/pixels.rs`)

One light per agent, at most six, in this order: fire red waits for the person, gold works, blue
sleeps, which means open but with nothing to do. The third style has no lights: the character keeps its
own colors, faint while nothing goes on, and some of its pixels flash while agents work, faster with
more agents. It stands still when macOS is set to reduce motion.

## The card in the menu bar (`src/menubar.rs`, `src/mac/panel.rs`)

- Waiting sessions come first, then working and sleeping ones, eight in all. The window shows the rest.
- Large: the title, or the project if there is none. For a waiting session it is the question, or that it
  stopped by an error, with the project and title below.
- Only the time that an agent has been waiting stands on fire red. Everything else shows in the figure's
  pose and in words.
- A click on a session leads to the same place as one on its notification, on the limits to the usage page. A click elsewhere or Esc closes the
  card; the arrow keys and Return work as in a menu.
- It opens without bringing the window to the front, also while the window is hidden.
- While the item is in the menu bar, closing the window and Command-Q only hide the app. "Quit" on the card,
  in the app's menu or in the Dock ends it. Without the item, Command-Q quits.
- A shortcut for the whole computer can open it (`src/hotkey.rs`), off at first. Pressed again, it goes to the
  first session that waits, or closes the card if none does. If another program has the shortcut, the settings
  say so.
- `DotCrew --screenshot-card card.png` draws it into a file.
- On Windows a right click on the icon opens the same card, and a left click the window (`src/board.rs`,
  `src/win/panel.rs`). It stands next to the icon, inside of the screen, and gets smaller if many sessions
  would not fit.

## Figures (`src/crew.rs`)

Each project gets a small mirrored figure, put together from seven heads, six faces, seven pairs of
feet and eight colors. The project's name picks them.

What a session does shows in the pose: an arm up asks something, tipped over stopped by an error, sitting
works or is done, closed eyes rest.

## Windows of any size (`src/ui.rs`)

- A page gets at most 1000 points wide (`PAGE`) and then stands in the middle, its title as well. A talk and the field
  below it get at most 740 (`TALK`). Only the room and the line below the head of a chat go from one side to the other.
- Two columns have 24 points between them, 40 in a wide window (`beside`).
- The settings have five kinds in a list at the left (`Kind` in `src/pages.rs`), and one of them is on the page. The list
  stays while the page scrolls. A mark in the list says that something there does not work, waits for the person, or
  that a new version is out.
- A setting has a line below its name only if the name does not say enough. More stands under the pointer. What the
  person has to know before switching it on, or while it is on, is always on the page.
- A setting that depends on another is below it, moved in, and only there while the other one is on.
- In the settings a click anywhere in a row switches it, and the row lights up under the pointer. The control stands at
  the height of the middle of the words.
- The pixels of the room get larger with the window: 4 points in a low one, up to 7 in a very large one.
- The numbers of the week stand next to the picture of the day where they fit, or else below it.
- In a list of chats that is narrow, the name has a line of its own, and the state begins the next one.

## The usage page (`src/pages.rs`)

- The limits of all agents stand in one list, the fullest first, because the page is mostly opened to see whether there is
  enough left. One that has started anew stands last: nobody knows how full it is until the next answer.
- A report that is older than 40 minutes says so in its row, a younger one under the pointer.
- Below 800 points a limit has its bar in a line of its own.
- What was used has one row for each agent. Kinds of tokens and models unfold below it, and that is kept (`usage_open`).
- Without a login or the command, what to do stands at the top. The title of this page has no small limits next to it.

## The room and the list (`src/room.rs`, `src/ui.rs`)

- Everyone in the room is one session. Who asks something or stopped by an error is at the fire, the first
  in the list closest to it. Who works sits at a desk, and who is done or rests is on a rug by the window.
- If not everyone fits, those who need the person come first, then those who work. The list has them all.
- The list has a title for each group: who waits for the person, who works, what is finished, who rests. In a row the task
  stands below the name of the project. Its buttons show while the pointer or the keyboard is there, or it is open.
- Of several requests one is unfolded, at first the first of them. It stays so until it is answered, also when a new one
  comes in above it. A request that is folded has no button to allow it: the person has to see all of it before.
  Whenever another one unfolds, its buttons wait for a moment, as after any change of the list (`CALM`).
- Where the limits have no room next to the title, their bars go.
- The fire burns high while somebody waits for the person, and low otherwise.
- The room is drawn cell by cell, 39 cells high. A cell is 5 points, or 4 in a window less than 620 high.
- Four pictures a second while the window has the focus, else one. It stands still when the system is set to
  reduce motion. "Show it above the list" in the settings turns it off.
- Outside the window it is spring from March, summer from June, autumn from September and winter from
  December, as in the north. From 15 to 26 December there is a tree. "Seasons" in the settings turns this off.
- Finished work brings things into the room (`src/grown.rs`): a plant at 10 pieces of work, a shelf at 40, a rug
  at 120, a cat at 300, a big plant at 700 and a clock at 1500. A piece of work is the same as for the day. The
  count goes back seven days at first and never goes down. "The room grows" in the settings turns this off.
- A click on a figure in the room opens its project; a click on one in the list changes how it looks.
- The state never shows as a filled background. Fire red is for "your turn" only: the button, the question
  mark, the number on the left and the time on the card.
- A click on a row opens the chat. "Details" in it shows the model, tokens, activity, changed files and helpers.
- Next to the title, each agent shows the one limit that is used the most. All of them show under the pointer.

## Clipboard history (`src/services.rs`)

Off at first. The last 50 copied texts are saved without encryption, so what a program marks as secret or as only
there for a moment is left out: on a Mac with the types of [nspasteboard.org](https://nspasteboard.org), on Windows
with the formats that Microsoft describes for its own clipboard history. The mark is looked at before and after
reading. A password that is copied without a mark, for example out of a text, cannot be told from any other text.

## Sounds

`scripts/make-sounds.py` makes the four sounds from plain waves.
