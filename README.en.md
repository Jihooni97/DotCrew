<p align="center">
  <a href="https://jihooni97.github.io/DotCrew/"><img src="docs/images/banner.png" alt="DotCrew" width="100%"></a>
</p>
<p align="center">
  <strong>A small app that tells you when your AI coding agents wait for you.</strong><br>
  It shows in the menu bar what Claude Code and Codex are doing, in terminals, desktop apps and editors.
</p>
<p align="center">
  <a href="https://jihooni97.github.io/DotCrew/"><b>Open the web page ↗</b></a> &nbsp;·&nbsp; <a href="README.md">한국어</a> · <b>English</b> &nbsp;·&nbsp; <a href="#install">Install</a> &nbsp;·&nbsp; <a href="https://jihooni97.github.io/DotCrew/#windows">Windows trial</a> &nbsp;·&nbsp; <a href="https://github.com/Jihooni97/DotCrew/releases">All downloads</a>
</p>

![An agent works on a task in a terminal, and a notification says that it asks whether it may run a command. Somebody opens the card from the menu bar, reads the command and clicks Allow, and the agent goes on](docs/images/demo-en.webp)

<sub><a href="docs/images/demo-win-en.webp">See it on Windows</a>. A scene made with example sessions. Answering on the card is off at first, and Codex has a switch of its own.</sub>

![The DotCrew window: pixel figures in a room with a fire, and the list of sessions below](docs/images/window-en.png)

- **Your turn first.** Sessions that wait for a permission or an answer stand on top of the list, and wave at
  the fire in the room above it.
- **A pixel character in the menu bar.** It lights up or glitters while agents work. Twelve to choose from.
  A click opens a card with all sessions and your limits.
- **Notifications** for questions, errors and finished work, each told once. A click opens the chat with that
  session, or brings the waiting terminal or app to the front if the question can only be answered there. You also hear about it when a working agent has been silent for 10 minutes.
  Each project can have sound, no sound, or no notifications at all. For a meeting, one click on the card
  keeps it quiet for an hour; then one notification says what waits for you.
- **How full a conversation is**: when it is full, the agent sums up what was said before. A notice comes at 85%,
  so you can have it write down what must not get lost.
- **Titles** tell the sessions of one project apart.
- **What came of it**: when Claude Code is done, how many files and lines changed, and how the answer starts.
  A star stays on finished work until you have looked at it.
- **Past sessions**: find one by its title, its project or anything that was said. A click opens the chat at that
  place, and a button goes on with it.
- **A shortcut** for the card, if you choose one: it opens from anywhere, and goes to the session that waits.
- **Limits** of your subscription, in percent, for Codex and Claude Code, and around when they run out at this
  pace. A notice comes at 80% and 95% and when they are free again.
- **Usage** for today and the last seven days, with what it would cost at the official API prices.
- **Allow or deny from the card**, if you turn it on: you see Claude Code's command word for word and click.
  What you use often can be allowed for good in that project.
  When Claude has questions, you pick the answers there too, or write your own. You read its plans in the window
  and go ahead or write what should be different.
- **Every session as a chat**: click one to read what was said, what the agent did and which lines it changed.
  One more click shows every file that the session has changed. Links open with a click, and a button copies an
  answer or a piece of code. If you turn it on, you also write to Claude Code from there and start new chats, which
  run in a terminal inside DotCrew. Answers appear as they are written. Stop the agent, tell it something at once,
  choose from its `/` commands, and add files and pictures. A message begins at once. While the session works, your messages line up, and the next one goes out each time a
  task has ended well. Words you send often can be kept, and go out with one click. A chat that is open in
  Codex takes your words too.
- **Speak instead of typing**: click the microphone next to the field of a chat, and what you say is written down.
  Nothing is sent until you send it.
- **The steps of the agent**: when it writes down what it will do, the chat shows what is done, what it is at and
  what is left.
- **A terminal and a browser beside the chat**: your own shell in the folder of the project, and the page you are
  making. A link in the chat or a `localhost` address in the terminal opens there with a click. Pull the tabs to divide
  the space as you like.
- **What goes on behind a chat**: the info tab shows the work of Claude Code in the background, with its time and whether
  it failed, the files that the chat has made, the rules that the agent always reads, and the notes that Claude keeps about
  the project. Read all of it right there. The i above the chat shows and folds the tab.
- **Claude uses that page**: it reads, clicks and types there on the sites that you allow, for that chat and until
  DotCrew quits. It also sees what a page shows because you have logged in. It does not fill in passwords, card numbers
  or codes.
- **What to say next**: once Claude is done, the empty field suggests it, and Tab takes it. Each uses a few tokens, and
  a switch in the settings turns it off.
- **Four sets of colors**: Fireside, Ink, Night sky, and Paper, which is light. "Look" in the settings changes the window and the
  card at once.
- **A room with seasons**: snow, petals, fireflies and leaves outside the window, and a tree around Christmas.
  Finished work brings things into it: a plant, a shelf with books, a cat.
- **Your day and your week by the fire**: what got done, the busiest project and how long the agents waited for
  you, as one picture. One notice in the evening tells about the day, on Sunday about the week, and you can save
  the picture without the project names.

![A chat on the left, with the step that the agent is at above the field, and a terminal with a development server on the right](docs/images/side-en.png)

![The week as a picture: the figures that worked by the fire, the numbers of the week, and what got done on each day](docs/images/week-en.png)

DotCrew reads the transcripts that the agents write on your computer. It sends nothing about you or
your work anywhere, and never touches your login data. To see whether you are logged in, it asks the
agents' own commands (`claude auth status`, `codex login status`). It answers an agent or gives it
a task only if you turned that on in the settings, and only what you have clicked or put into the queue yourself.

The microphone is on only after you have clicked it in a chat. If your Mac knows the language, the sound becomes
text on the Mac itself, otherwise on Apple's servers. On Windows the button opens the voice typing of Windows, and
Microsoft turns the sound into text. DotCrew does not keep the sound.

Once a day, and when you click "Check for updates" in the settings, it asks GitHub which versions of DotCrew
there are, and tells you about a new one. If you click "Update now", it gets that version from there, checks
its signature, and starts again as the new one. That is all it does over the network itself, and a switch in
the settings turns the daily question off. The browser beside a chat loads only what you open in it, or allow
Claude to show you there.

## Install

For Macs with an Apple chip (M1 or later) and macOS 11 or later. This is an early version: it was tried on
macOS 27. If something is wrong on an older one, please [tell us](https://github.com/Jihooni97/DotCrew/issues).

1. Download the `.dmg` file from the [newest release](https://github.com/Jihooni97/DotCrew/releases/latest).
2. Open it and drag DotCrew onto the Applications folder. Do not start it from inside the DMG window.
3. Open DotCrew in the Applications folder. When macOS says **"DotCrew" Not Opened**, click **Done**, not
   Move to Trash.
4. Go to **System Settings > Privacy & Security**, scroll to the bottom, and click **Open Anyway** next to
   the line about DotCrew.
5. If macOS asks once more, click **Open Anyway** and confirm with your password or Touch ID. You only do
   this once for each version that you download yourself.

When you open it for the first time, a figure by the fire shows you around: your sessions, notifications and
answers. You can see that again from the settings.

The warning appears because DotCrew is not notarized by Apple yet: Apple has not checked it. It does not mean
that something bad was found. Only do this with a file from this repository or its web page. On macOS 14 and
older, right-click DotCrew and choose **Open** instead of steps 3 to 5.

From version 0.1.3 on, DotCrew installs new versions itself when you click "Update now". To update an older
one, quit DotCrew and do the same with the new file. To check a download, compare
`shasum -a 256 <file>` with the `.sha256` file next to it.

### Windows trial

Download the setup program from the [web page](https://jihooni97.github.io/DotCrew/#windows) and open it. It
needs no administrator. The trial is not signed, so Windows may say that it protected your PC: click **More
info**, then **Run anyway**. To remove DotCrew, use the list of installed apps in the Windows settings. There
is also a zip for those who do not want to install anything. Sessions inside of WSL show up too; the limits,
answers from the card, writing in a chat, going to the terminal and past sessions only work for sessions on Windows itself.

### Claude limits

DotCrew asks Claude Code with its own command `/usage`, every 5 minutes while Claude works and every 30
minutes otherwise. Claude Code then gets the numbers from Anthropic with your login. No model works for
this, so it uses no tokens. You need a subscription such as Pro or Max. "Show Claude's limits" in the
settings turns it off.

Up to version 0.1.1 the numbers came through the `statusLine` command in `~/.claude/settings.json`. If you
connected DotCrew there, it goes on working. To put your settings back as they were, turn "Show Claude's
limits" off and on again, or run:

```bash
/Applications/DotCrew.app/Contents/MacOS/DotCrew --disconnect-claude
```

### Answering permission questions

"Allow and answer here" in the settings is off at first. Turning it on puts one `PermissionRequest` hook into
`~/.claude/settings.json`. When Claude Code then asks for a permission or has a question, DotCrew gets the same question.

- The terminal goes on asking. The first answer counts, and the other question goes away.
- The card shows short commands in full. Longer ones, and those that may be hard to undo, open in the window.
- Plans are read in the window. **Go ahead** is the same as "manually approve edits" in the terminal, so Claude
  still asks for each permission that it needs. If you write what should be different, Claude changes the plan.
- Several questions come one after the other. You see all your answers before you send them. Your own words go
  into a field in the window.
- "Allow" is for one command. "Always allow" writes the rule that Claude Code suggests, such as `npm run *`, into
  `.claude/settings.local.json` of the project, like "don't ask again" in the terminal. The button shows exactly
  what will be allowed, and is not there for commands that may be hard to undo.
- Nothing changes while DotCrew is not running, or for scripts (`claude -p`).
- Turning it off takes the hook out again. Sessions inside of WSL are not supported yet.

**Codex** has a switch of its own, "Allow for Codex here as well", which puts one hook into `~/.codex/hooks.json`.

- Codex runs a new hook only after you trust it. Start Codex again and choose "Review hooks" once. In the ChatGPT app
  the hooks are in the settings. Until then Codex asks as before.
- While the question waits in DotCrew, the terminal of Codex shows no question, only a line that says so. As soon as
  the program that Codex runs in comes to the front, Codex asks there as before. If DotCrew cannot find that program,
  as with tmux, Codex asks after 30 seconds.
- There is "Allow" and "Deny", but no "Always allow". Changes of files open in the window.
- Nothing changes while DotCrew is not running, for scripts (`codex exec`), or if Codex reviews the requests by itself.

### Writing in a chat

The chat shows the session that is open in your terminal, read from its transcript. Writing to it is off at first.
"Send the next task from here" in the first steps or in the settings, or "Switch on" below a chat, puts a small mod, a short script that
runs inside of Claude Code, into `~/.claude/skills/dotcrew`. A session with this mod looks once a second whether
there are words for it in DotCrew's folder, and takes them.

- Claude takes your words as if you had typed them in the terminal. It still asks for each permission that it needs.
- If the session is at work or has a question open, your words join the queue of next tasks. Each time one has ended
  well, the next goes out. The window can be closed, but DotCrew has to run. What you have typed in the terminal stays.
- The queue halts after an error, when you stop the agent, when more than 90% of a limit is used, and when DotCrew was
  closed. "Go on" starts it again. The limit is only known if Claude's limits are turned on in the settings.
- With "Go on by itself once a limit is free" in the unfolded tasks, a queue that a limit has halted goes on when that limit
  starts anew. DotCrew and the session have to stay open, and a computer that sleeps goes on after it wakes up. After an
  error, or if you have stopped it, the queue still waits for you.
- If the session cannot take your words, they come back to the window. A session that you stopped with Esc takes
  them once you have said something where it is open.
- `/` lists the commands that work from here. Those that open a window in the terminal or change the session, such as
  `/model` and `/clear`, only work where the session is open.
- **Stop** ends the turn that runs. Command+Enter (Ctrl+Enter on Windows) tells your words to the running turn at once.
- A pasted text of more than 10 lines or 800 characters stands in the field as `[Pasted text #1 · 320 lines]` and goes out
  whole. Up to 100,000 characters fit into one message, and what is longer goes along as a file.
- Files go along as paths, and a pasted picture or text file stays in DotCrew's folder for 14 days. Claude Code may ask before it reads
  a file outside of the project.
- A new chat runs in a terminal inside DotCrew and ends with it. After the next start the chat and the panes you had are there
  again, and "Go on with all" starts the chats that have stopped. A switch in the settings brings back a terminal window of its own.
- In sessions that were open already, in a terminal or in the Claude app, enter `/reload-plugins` once, or open them
  again. It needs Claude Code 2.1.287 or newer, and does not work if all hooks are off (`disableAllHooks`) or your company does not allow them.
- Turning it off takes the mod out again. Do that before you delete DotCrew. Sessions inside of WSL are not
  supported.
- Nothing is added to Codex. Your words go into its own queue, and the Codex that has the chat open takes them within a few
  seconds. It needs Codex 0.180 or newer. Stopping it, and telling the running turn something at once, do not work there.

### Going to the terminal

In Terminal and iTerm the very tab that waits comes to the front. DotCrew has to ask these apps for it, so macOS
wants your permission once. Without it, the project opens instead. Of other terminals and editors only the app
comes to the front. A switch in the settings turns this off.

## Build it yourself

Needs macOS 11 or later and [Rust](https://rustup.rs).

```bash
scripts/install.sh
```

This builds `DotCrew.app` and puts it into `/Applications`. `scripts/make-dmg.sh` makes the DMG for a
release, in `target/dmg`.

The web page is in `docs`. `scripts/make-page-art.py` copies the pixel art of the app into it.

## How it works

[RULES.md](RULES.md) explains how DotCrew decides whose turn it is, how it counts tokens, and how
well the numbers behind it were checked.

## License

The code is under the [MIT License](LICENSE). The name DotCrew, the icon and the figures are not part of it:
[what you may do with them](BRAND.md).
