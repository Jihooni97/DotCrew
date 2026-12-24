//! Connects DotCrew to Claude Code's status line, the documented way to get the limits. Only when the
//! person asks for it. A status line that is already there goes on working and comes back unchanged
//! when the connection is removed.

use serde_json::{json, Map, Value};
use std::io::Write;
#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

const START: &str = "i=$(cat); dotcrew=";
/// Both parts get the same input. Without DotCrew the rest still works.
const PASS: &str = "; [ -x \"$dotcrew\" ] && printf %s \"$i\" | \"$dotcrew\" --limits; printf %s \"$i\" | { ";
const END: &str = "\n}";
const ALONE: &str = "; [ -x \"$dotcrew\" ] && printf %s \"$i\" | \"$dotcrew\" --limits --show";

/// Claude Code on Windows takes Git Bash if there is one, and PowerShell if not. So the command there
/// is both: the first line does nothing in Bash and starts a comment in PowerShell, which hides the
/// part for Bash. Bash leaves before the part for PowerShell.
const BASH: &str = "echo `# <#` >/dev/null\n";
const POWERSHELL: &str = "\nexit\n#> > $null\n";

fn settings_file() -> PathBuf {
    let file = dirs::home_dir().unwrap_or_default().join(".claude/settings.json");
    // Some people keep it elsewhere and link to it.
    file.canonicalize().unwrap_or(file)
}

/// The command that passes the limits on to `app` and then does what `old` did.
fn joined(old: Option<&str>, app: &str) -> String {
    if cfg!(windows) {
        let app = app.replace('\\', "/");
        format!("{BASH}{}{POWERSHELL}{}", for_shell(old, &app), for_powershell(old, &app))
    } else {
        for_shell(old, app)
    }
}

fn for_shell(old: Option<&str>, app: &str) -> String {
    let app = format!("'{}'", app.replace('\'', r"'\''"));
    match old {
        Some(old) => format!("{START}{app}{PASS}{old}{END}"),
        None => format!("{START}{app}{ALONE}"),
    }
}

/// The old command is given on in base64. PowerShell takes the input away from every program it starts
/// as soon as it reads `$input` somewhere in a command, and many status lines have that.
fn for_powershell(old: Option<&str>, app: &str) -> String {
    let app = app.replace('\'', "''");
    let utf8 = "try { [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false) } catch {}";
    match old {
        Some(old) => format!(
            "$dotcrew = '{app}'; $old = '{}'; if (Test-Path -LiteralPath $dotcrew) {{ {utf8}; & $dotcrew --limits --then \"$PSHOME\" $old | Out-String -Stream }} else {{ & (Get-Process -Id $PID).Path -NoProfile -NonInteractive -OutputFormat Text -EncodedCommand $old }}",
            encoded(old)
        ),
        None => format!("$dotcrew = '{app}'; if (Test-Path -LiteralPath $dotcrew) {{ {utf8}; & $dotcrew --limits --show | Out-String -Stream }}"),
    }
}

/// Base64 of UTF-16, as PowerShell's `-EncodedCommand` wants it.
fn encoded(command: &str) -> String {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes: Vec<u8> = command.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut out = String::new();
    for part in bytes.chunks(3) {
        let n = part.iter().fold(0u32, |n, b| n << 8 | *b as u32) << (8 * (3 - part.len()));
        for i in 0..4 {
            out.push(if i <= part.len() { SIGNS[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

/// `DotCrew --limits --then <folder of PowerShell> <command>`: goes on with the old status line.
#[cfg(windows)]
pub fn go_on(folder: &str, old: &str, input: &str) -> i32 {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    let folder = Path::new(folder);
    let new = folder.join("pwsh.exe");
    let shell = if new.exists() { new } else { folder.join("powershell.exe") };
    let started = Command::new(shell)
        .args(["-NoProfile", "-NonInteractive", "-OutputFormat", "Text", "-EncodedCommand", old])
        .creation_flags(0x0800_0000) // no window
        .stdin(Stdio::piped())
        .spawn();
    let Ok(mut child) = started else { return 1 };
    if let Some(mut to) = child.stdin.take() {
        let _ = to.write_all(input.as_bytes());
    }
    child.wait().ok().and_then(|s| s.code()).unwrap_or(1)
}

/// The command inside of a joined one: `None` if it is not one of ours, `Some(None)` if there was none.
fn parted(command: &str) -> Option<Option<&str>> {
    let command = match command.strip_prefix(BASH) {
        Some(both) => both.rsplit_once(POWERSHELL)?.0,
        None => command,
    };
    let rest = command.strip_prefix(START)?;
    match rest.split_once(PASS) {
        Some((_, old)) => old.strip_suffix(END).map(Some),
        None => rest.ends_with(ALONE).then_some(None),
    }
}

fn command_of(all: &Map<String, Value>) -> Option<&str> {
    all.get("statusLine")?.get("command")?.as_str()
}

/// The program that a joined command passes the limits on to.
fn receiver(command: &str) -> Option<PathBuf> {
    let quoted = command.strip_prefix(BASH).unwrap_or(command).strip_prefix(START)?.split_once("; [ -x ")?.0;
    Some(quoted.strip_prefix('\'')?.strip_suffix('\'')?.replace(r"'\''", "'").into())
}

fn connected(all: &Map<String, Value>) -> bool {
    command_of(all).is_some_and(|c| parted(c).is_some())
}

fn connect(all: &mut Map<String, Value>, app: &str) {
    if connected(all) {
        disconnect(all);
    }
    let command = joined(command_of(all), app);
    let line = all.entry("statusLine").or_insert_with(|| json!({"type": "command"}));
    if !line.is_object() {
        *line = json!({"type": "command"});
    }
    line["command"] = command.into();
}

fn disconnect(all: &mut Map<String, Value>) {
    match command_of(all).and_then(parted).map(|old| old.map(str::to_string)) {
        Some(Some(old)) => all["statusLine"]["command"] = old.into(),
        Some(None) => drop(all.shift_remove("statusLine")),
        None => {}
    }
}

fn read(file: &Path) -> Result<Map<String, Value>, String> {
    match std::fs::read_to_string(file) {
        Ok(text) if text.trim().is_empty() => Ok(Map::new()),
        // Some editors on Windows put a mark in front.
        Ok(text) => serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Map::new()),
        Err(e) => Err(e.to_string()),
    }
}

/// Never leaves half a file, and nobody else may read more of it than before.
fn write(file: &Path, all: &Map<String, Value>) -> std::io::Result<()> {
    let new = file.with_extension(format!("json.dotcrew-{}", std::process::id()));
    let mut how = std::fs::OpenOptions::new();
    how.write(true).create_new(true);
    #[cfg(unix)]
    how.mode(std::fs::metadata(file).map_or(0o600, |m| m.permissions().mode() & 0o777));
    let mut out = how.open(&new)?;
    let done = writeln!(out, "{}", serde_json::to_string_pretty(all)?).and_then(|_| out.sync_all()).and_then(|_| std::fs::rename(&new, file));
    if done.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    done
}

/// Not if the program was moved: then it has to be connected again.
pub fn is_on() -> bool {
    read(&settings_file()).is_ok_and(|all| connected(&all) && command_of(&all).and_then(receiver).is_some_and(|app| app.exists()))
}

/// Whether the status line passes the limits on to this program, or to a copy of it elsewhere.
#[cfg(windows)]
fn is_ours() -> Option<bool> {
    let all = read(&settings_file()).ok().filter(connected)?;
    let app = command_of(&all).and_then(receiver)?;
    Some(std::env::current_exe().is_ok_and(|own| own == app))
}

/// If a copy of the program was connected, connect this one in its place.
#[cfg(windows)]
pub fn follow() {
    if is_ours() == Some(false) {
        if let Err(e) = set(true) {
            eprintln!("status line: {e}");
        }
    }
}

/// Before the program is removed.
#[cfg(windows)]
pub fn leave() {
    if is_ours() == Some(true) {
        if let Err(e) = set(false) {
            eprintln!("status line: {e}");
        }
    }
}

pub fn set(on: bool) -> Result<(), String> {
    let file = settings_file();
    let mut all = read(&file)?;
    if on {
        if !file.parent().is_some_and(Path::is_dir) {
            return Err("~/.claude".into());
        }
        let app = std::env::current_exe().map_err(|e| e.to_string())?;
        // It would end the comment that hides the part for Bash.
        if cfg!(windows) && !connected(&all) && command_of(&all).is_some_and(|c| c.contains("#>")) {
            return Err("#>".into());
        }
        connect(&mut all, &app.to_string_lossy());
    } else {
        disconnect(&mut all);
    }
    write(&file, &all).map_err(|e| e.to_string())?;
    if !on {
        crate::limits::Limits::forget_claude();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::process::{Command, Stdio};

    fn settings(text: &str) -> Map<String, Value> {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn everything_comes_back_unchanged() {
        for before in [
            r#"{"z":1,"statusLine":{"type":"command","command":"bash \"/a b/line.sh\" # note","padding":2},"a":[2]}"#,
            r#"{"z":1,"a":{"b":null}}"#,
            "{}",
        ] {
            let mut all = settings(before);
            connect(&mut all, "/Apps/It's/DotCrew");
            assert!(connected(&all));
            connect(&mut all, "/moved/It's/DotCrew");
            assert_eq!(serde_json::to_string(&all).unwrap().matches("--limits").count(), if cfg!(windows) { 2 } else { 1 }, "connected once");
            assert_eq!(command_of(&all).and_then(receiver).unwrap(), PathBuf::from("/moved/It's/DotCrew"));
            disconnect(&mut all);
            assert_eq!(serde_json::to_string(&all).unwrap(), before, "the order stays as well");
            disconnect(&mut all);
            assert_eq!(serde_json::to_string(&all).unwrap(), before);
        }
    }

    #[cfg(unix)]
    fn run(command: &str) -> String {
        let mut child = Command::new("/bin/sh").args(["-c", command]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(br#"{"a": "%s \\n $HOME"}"#).unwrap();
        String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn the_old_status_line_still_gets_its_input() {
        let dir = std::env::temp_dir().join(format!("dotcrew-it's-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (app, seen) = (dir.join("app"), dir.join("seen"));
        std::fs::write(&app, "#!/bin/sh\ncat > \"$(dirname \"$0\")/seen\"\n").unwrap();
        std::fs::set_permissions(&app, std::fs::Permissions::from_mode(0o755)).unwrap();
        let app = app.to_string_lossy().to_string();
        assert_eq!(run(&joined(Some("cat; echo ' ok' # note"), &app)), "{\"a\": \"%s \\\\n $HOME\"} ok\n");
        assert_eq!(std::fs::read_to_string(&seen).unwrap(), "{\"a\": \"%s \\\\n $HOME\"}");
        assert_eq!(run(&joined(Some("echo plain"), "/gone/DotCrew")), "plain\n", "DotCrew was deleted");
        assert_eq!(run(&joined(None, "/gone/DotCrew")), "");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn the_file_keeps_its_permissions() {
        let file = std::env::temp_dir().join(format!("dotcrew-claude-{}.json", std::process::id()));
        std::fs::write(&file, "{\n  \"b\": \"한글\",\n  \"a\": 1\n}\n").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        let before = std::fs::read_to_string(&file).unwrap();
        write(&file, &read(&file).unwrap()).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        std::fs::write(&file, "{ // a comment\n}").unwrap();
        assert!(read(&file).is_err(), "a file that is not understood is left alone");
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn powershell_can_read_the_old_command() {
        assert_eq!(encoded("dir"), "ZABpAHIA");
        assert_eq!(encoded("a"), "YQA=");
        assert_eq!(encoded("ab"), "YQBiAA==");
        assert_eq!(encoded("한"), "XNU=");
    }

    /// The whole way is tried with the finished program in scripts/windows/statusline.js.
    #[test]
    fn both_shells_of_windows_are_served() {
        let both = format!("{BASH}{}{POWERSHELL}{}", for_shell(Some("a \"b\""), "C:/It's/D.exe"), for_powershell(Some("a \"b\""), "C:/It's/D.exe"));
        assert_eq!(parted(&both), Some(Some("a \"b\"")));
        assert_eq!(receiver(&both).unwrap(), PathBuf::from("C:/It's/D.exe"));
        assert!(both.contains("$dotcrew = 'C:/It''s/D.exe'"));
        assert_eq!(parted(&format!("{BASH}{}{POWERSHELL}{}", for_shell(None, "D"), for_powershell(None, "D"))), Some(None));
    }
}
