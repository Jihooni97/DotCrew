# DotCrew

**[See it and download it](https://jihooni97.github.io/DotCrew/)**

A small macOS app that shows what your AI coding agents are doing and when it is your turn.
It watches Claude Code and Codex, in terminals, desktop apps and editors.

- **Your turn first.** Sessions that wait for a permission or an answer stand on top, large and in color.
- **A pixel character in the menu bar.** It lights up or glitters while agents work. Twelve to choose from.
  A click opens a card with all sessions and your limits.
- **Notifications** for questions, errors and finished work, each told once.
- **Titles** tell the sessions of one project apart.
- **Limits** of your subscription, in percent, for Codex and, if you connect it, Claude Code.
- **Usage** for today and the last seven days, with what it would cost at the official API prices.

DotCrew reads only the transcripts that the agents write on your Mac. It sends nothing about you or
your work anywhere, and never touches your login data. To see whether you are logged in, it asks the
agents' own commands (`claude auth status`, `codex login status`).

Once a day it asks GitHub which versions of DotCrew there are, and tells you about a new one. That is
the only thing it does over the network, and a switch in the settings turns it off.

## Install

For Macs with an Apple chip (M1 or later) and macOS 11 or later.

1. Download the `.dmg` file from the [newest release](https://github.com/Jihooni97/DotCrew/releases/latest).
2. Open it and drag DotCrew onto the Applications folder.
3. Open DotCrew. The first time, macOS says that it cannot check the app, because DotCrew is not
   notarized by Apple. Close that message, go to **System Settings > Privacy & Security**, scroll down,
   and click **Open Anyway** next to DotCrew. On macOS 14 and older you can also right-click the app and
   choose **Open**.

To update, quit DotCrew and do the same with the new file. To check a download, compare
`shasum -a 256 <file>` with the `.sha256` file next to it.

### Claude limits

Turn on "Show Claude's limits" in the settings. DotCrew then adds a small part to the `statusLine`
command in `~/.claude/settings.json`, the documented place where Claude Code tells its limits. A status
line that you already have goes on working, and switching it off puts everything back as it was.

New numbers only come from Claude Code in a terminal. In our test, sessions of the Claude desktop app did
not run the status line.

Before you delete DotCrew, switch it off, or run:

```bash
/Applications/DotCrew.app/Contents/MacOS/DotCrew --disconnect-claude
```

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

[MIT](LICENSE).

## Credits

Inspired by [so-agentbar](https://github.com/sotthang/so-agentbar) (MIT, © 2026 sotthang).
See [THIRD_PARTY.md](THIRD_PARTY.md).
