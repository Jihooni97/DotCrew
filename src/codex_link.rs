//! Lets the person answer Codex's permission questions in DotCrew. Only when they ask for it.
//!
//! Codex runs a documented "PermissionRequest" hook before it asks. Unlike Claude Code it shows no question of its
//! own while the hook waits. So DotCrew lets go as soon as the person is at the program that Codex runs in, and
//! Codex then asks there. Codex runs a new hook only after the person has said in Codex that they trust it, and
//! DotCrew leaves that step to them.

use crate::ask::Ask;
use crate::claude_link::{hooks_of, read, write, EVENT};
use serde_json::{json, Map, Value};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

const FLAG: &str = " --ask-codex";

fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_default().join(".codex")
}

/// Whether there is a Codex to connect to.
pub fn is_there() -> bool {
    home().is_dir()
}

fn hooks_file() -> PathBuf {
    let file = home().join("hooks.json");
    file.canonicalize().unwrap_or(file)
}

/// Codex hands this to the shell of the person, whichever that is. On Windows that is PowerShell or `cmd`, so the line
/// means the same in both; and `cmd` waits for a program with windows, which PowerShell does not. Without DotCrew it
/// does nothing, and Codex asks as always.
fn command(app: &str, windows: bool) -> String {
    if windows {
        return format!("cmd /d /c if exist \"{app}\" \"{app}\"{FLAG}");
    }
    let app = format!("'{}'", app.replace('\'', r"'\''"));
    format!("[ ! -x {app} ] || {app}{FLAG}")
}

/// Whether this path means itself in PowerShell and in `cmd`, which read these signs in ways of their own.
fn is_plain(app: &str) -> bool {
    !app.contains(['$', '`', '%', '^', '&', '!', ';', ',', '=', '\'', '"', '\u{201c}', '\u{201d}', '\u{201e}'])
}

/// The program that one of our hooks starts.
fn asked(hook: &Value) -> Option<PathBuf> {
    let line = hook.get("command")?.as_str()?;
    let whole = line.strip_suffix(FLAG)?;
    let mac = || Some(whole.strip_prefix("[ ! -x ")?.split_once(" ] || ")?.0.strip_prefix('\'')?.strip_suffix('\'')?.replace(r"'\''", "'"));
    let windows = || Some(whole.strip_prefix("cmd /d /c if exist \"")?.split_once("\" \"")?.0.to_string());
    let app = mac().or_else(windows)?;
    [false, true].iter().any(|w| command(&app, *w) == line).then(|| app.into())
}

fn groups(all: &Map<String, Value>) -> &[Value] {
    all.get("hooks").and_then(|h| h.get(EVENT)).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// The place of our hook, by which Codex remembers it, and the program that it starts.
fn ours(all: &Map<String, Value>) -> Option<(usize, usize, PathBuf)> {
    groups(all).iter().enumerate().find_map(|(g, group)| hooks_of(group).enumerate().find_map(|(h, hook)| Some((g, h, asked(hook)?))))
}

fn disconnect(all: &mut Map<String, Value>) {
    while let Some((g, h, _)) = ours(all) {
        let Some(Value::Object(hooks)) = all.get_mut("hooks") else { return };
        let Some(Value::Array(groups)) = hooks.get_mut(EVENT) else { return };
        if let Some(Value::Array(list)) = groups[g].get_mut("hooks") {
            list.remove(h);
        }
        // Codex remembers trust by the place in this list. An empty group keeps those after it where they are.
        while groups.last().is_some_and(|l| l.as_object().is_some_and(|o| o.len() == 1) && l.get("hooks") == Some(&json!([]))) {
            groups.pop();
        }
        if groups.is_empty() {
            hooks.shift_remove(EVENT);
        }
        if hooks.is_empty() {
            all.shift_remove("hooks");
        }
    }
}

/// At the end, so that the places of all others stay.
fn connect(all: &mut Map<String, Value>, app: &str, windows: bool, says: &str) -> Result<(), String> {
    disconnect(all);
    let hook = json!({"type": "command", "command": command(app, windows), "timeout": crate::ask::TIME_LIMIT, "statusMessage": says});
    let hooks = all.entry("hooks").or_insert_with(|| json!({}));
    let groups = hooks.as_object_mut().ok_or("hooks")?.entry(EVENT).or_insert_with(|| json!([]));
    groups.as_array_mut().ok_or(EVENT)?.push(json!({"hooks": [hook]}));
    Ok(())
}

/// Whether Codex has a hook for a DotCrew that is there.
pub fn is_on() -> bool {
    read(&hooks_file()).is_ok_and(|all| ours(&all).is_some_and(|(.., app)| app.exists()))
}

pub fn set(on: bool, ko: bool) -> Result<(), String> {
    let file = hooks_file();
    let mut all = read(&file)?;
    if on {
        if !is_there() {
            return Err("~/.codex".into());
        }
        let app = std::env::current_exe().map_err(|e| e.to_string())?;
        if cfg!(windows) && !is_plain(&app.to_string_lossy()) {
            return Err(app.to_string_lossy().into());
        }
        // Stands in the terminal while the question waits. A change of it would need the trust of the person again.
        let says = if ko { "DotCrew에서 답하거나, 이 창을 누르면 여기서 물어요" } else { "Answer in DotCrew, or click this window to be asked here" };
        connect(&mut all, &app.to_string_lossy(), cfg!(windows), says)?;
    } else if ours(&all).is_none() {
        return Ok(());
    } else {
        disconnect(&mut all);
    }
    write(&file, &all).map_err(|e| e.to_string())
}

/// The program was moved: the questions go to this one. Codex then wants to be told again that it is trusted.
pub fn keep(ko: bool) {
    let Ok(all) = read(&hooks_file()) else { return };
    if ours(&all).is_some_and(|(.., app)| !app.exists()) {
        if let Err(e) = set(true, ko) {
            eprintln!("questions of Codex: {e}");
        }
    }
}

/// If a copy of the program was connected, connect this one in its place.
#[cfg(windows)]
pub fn follow() {
    let own = std::env::current_exe().ok();
    if read(&hooks_file()).ok().and_then(|all| ours(&all)).is_some_and(|(.., app)| Some(app) != own) {
        if let Err(e) = set(true, crate::settings::Settings::load().language == crate::settings::Lang::Ko) {
            eprintln!("questions of Codex: {e}");
        }
    }
}

/// Before the program is removed.
#[cfg(windows)]
pub fn leave() {
    let own = std::env::current_exe().ok();
    if read(&hooks_file()).ok().and_then(|all| ours(&all)).is_some_and(|(.., app)| Some(app) == own) {
        if let Err(e) = set(false, false) {
            eprintln!("questions of Codex: {e}");
        }
    }
}

/// Whether the person has told Codex to trust what stands at the place of our hook. Only to say what is left to do.
pub fn is_trusted() -> bool {
    let file = home().join("hooks.json");
    let place = read(&hooks_file()).ok().and_then(|all| ours(&all));
    let config = std::fs::read_to_string(home().join("config.toml")).unwrap_or_default();
    place.is_some_and(|(g, h, _)| trusts(&config, &file.to_string_lossy(), g, h))
}

fn trusts(config: &str, file: &str, group: usize, hook: usize) -> bool {
    let place = format!("{file}:permission_request:{group}:{hook}");
    let mut lines = config.lines().map(str::trim);
    let is_ours = |l: &str| {
        let name = l.strip_prefix("[hooks.state.").and_then(|l| l.strip_suffix(']')).unwrap_or_default();
        name.strip_prefix('"').and_then(|n| n.strip_suffix('"')).is_some_and(|n| n.replace("\\\\", "\\") == place)
            || name.strip_prefix('\'').and_then(|n| n.strip_suffix('\'')) == Some(&place)
    };
    lines.any(is_ours) && {
        let own: Vec<&str> = lines.take_while(|l| !l.starts_with('[')).collect();
        own.iter().any(|l| l.starts_with("trusted_hash")) && !own.iter().any(|l| l.replace(' ', "") == "enabled=false")
    }
}

/// The start of a transcript, which says where the session comes from.
fn beginning(transcript: &Path) -> Option<Value> {
    let mut line = String::new();
    BufReader::new(std::fs::File::open(transcript).ok()?).read_line(&mut line).ok()?;
    let first: Value = serde_json::from_str(&line).ok()?;
    (first.get("type")? == "session_meta").then(|| first.get("payload").cloned()).flatten()
}

/// Whether somebody sits in front of this session. A script (`codex exec`) must not wait for a click.
fn is_attended(meta: &Value) -> bool {
    let from = meta.get("originator").and_then(Value::as_str).unwrap_or_default();
    let by_hand = matches!(meta.get("source").and_then(Value::as_str), Some("cli" | "vscode"));
    by_hand && !from.contains("exec") && !from.contains("sdk")
}

/// Who decides in the turn that asks: the person, or a second model that Codex has look at it. The hook is asked in
/// both cases, but what needs nobody must not wait for a click.
fn person_decides(transcript: &Path) -> bool {
    let Ok(file) = std::fs::File::open(transcript) else { return false };
    let mut now = None;
    for line in BufReader::new(file).lines().map_while(Result::ok).filter(|l| l.contains("\"turn_context\"")) {
        let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
        if v.get("type").is_some_and(|t| t == "turn_context") {
            now = v.get("payload").cloned();
        }
    }
    // Older versions do not name anybody: there it is always the person.
    now.is_some_and(|c| c.get("approvals_reviewer").and_then(Value::as_str).is_none_or(|r| r == "user"))
}

/// The transcript of the session that a helper works for. It has the number of that session in its name.
fn main_transcript(own: &Path, session: &str) -> Option<PathBuf> {
    let ends = format!("-{session}.jsonl");
    let is_it = |p: &Path| p.file_name().is_some_and(|n| n.to_string_lossy().ends_with(&ends));
    if session.is_empty() || is_it(own) {
        return Some(own.into());
    }
    let all = own.ancestors().find(|d| d.ends_with("sessions"))?;
    let mut found = Vec::new();
    crate::monitor::transcripts(all, std::time::SystemTime::UNIX_EPOCH, &mut found);
    found.into_iter().map(|f| f.0).find(|p| is_it(p))
}

/// The request that Codex hands over, if a person has to answer it and a click can.
pub fn request(input: &str, id: String) -> Option<Ask> {
    let v: Value = serde_json::from_str(input).ok()?;
    let text = |key: &str| v.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    let (tool, own) = (text("tool_name"), PathBuf::from(text("transcript_path")));
    if text("hook_event_name") != EVENT || tool.is_empty() || matches!(tool.as_str(), "AskUserQuestion" | "ExitPlanMode") {
        return None;
    }
    let session = main_transcript(&own, &text("session_id"))?;
    if !is_attended(&beginning(&session)?) || !person_decides(&own) {
        return None;
    }
    let mut ask = Ask::new(id, own.to_string_lossy().into(), session.to_string_lossy().into(), tool, v.get("tool_input")?.clone());
    ask.codex = Some(text("cwd"));
    Some(ask)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn the_hook_comes_last_and_goes_without_moving_others() {
        let other = json!({"hooks": [{"type": "command", "command": "x"}]});
        let late = json!({"matcher": "Bash", "hooks": [{"type": "command", "command": "y"}]});
        for windows in [false, true] {
            let before = map(json!({"hooks": {"Stop": [other], EVENT: [other]}}));
            let mut all = before.clone();
            connect(&mut all, "/A b/it's/DotCrew", windows, "hi").unwrap();
            connect(&mut all, "/A b/it's/DotCrew", windows, "hi").unwrap();
            assert_eq!(ours(&all), Some((1, 0, "/A b/it's/DotCrew".into())), "once, after the other one");
            let mut left = all.clone();
            disconnect(&mut left);
            assert_eq!(left, before);
            // Somebody has added another one after it.
            all["hooks"][EVENT].as_array_mut().unwrap().push(late.clone());
            disconnect(&mut all);
            assert_eq!(all["hooks"][EVENT], json!([other, {"hooks": []}, late]));
        }
        let mut new = Map::new();
        connect(&mut new, "/D", false, "hi").unwrap();
        disconnect(&mut new);
        assert!(new.is_empty());
        assert!(is_plain(r"C:\Program Files (x86)\서 지훈\DotCrew.exe") && !is_plain(r"C:\R&D\DotCrew.exe") && !is_plain(r"C:\$x\DotCrew.exe"));
        assert_eq!(asked(&json!({"command": "[ ! -x '/D' ] || '/E' --ask-codex"})), None, "not what we wrote");
    }

    #[test]
    fn trust_belongs_to_a_place() {
        let config = "[hooks.state]\n\n[hooks.state.\"/u/.codex/hooks.json:permission_request:0:0\"]\ntrusted_hash = \"sha256:1\"\n\n[hooks.state.\"/u/.codex/hooks.json:permission_request:2:0\"]\nenabled = false\ntrusted_hash = \"sha256:1\"\n[tui]\n";
        assert!(trusts(config, "/u/.codex/hooks.json", 0, 0));
        assert!(!trusts(config, "/u/.codex/hooks.json", 1, 0), "not seen by the person yet");
        assert!(!trusts(config, "/u/.codex/hooks.json", 2, 0), "turned off in Codex");
        let windows = "[hooks.state.'C:\\u\\hooks.json:permission_request:0:0']\ntrusted_hash = \"a\"\n[hooks.state.\"C:\\\\u\\\\hooks.json:permission_request:1:0\"]\ntrusted_hash = \"a\"";
        assert!(trusts(windows, "C:\\u\\hooks.json", 0, 0) && trusts(windows, "C:\\u\\hooks.json", 1, 0));
    }

    #[test]
    fn only_what_a_person_would_be_asked_is_taken() {
        let dir = std::env::temp_dir().join(format!("dotcrew-codex-{}", std::process::id()));
        let day = dir.join("sessions/2026/12/26");
        std::fs::create_dir_all(&day).unwrap();
        let write = |id: &str, source: Value, from: &str, reviewer: Value| {
            let file = day.join(format!("rollout-2026-12-26T10-00-00-{id}.jsonl"));
            let turn = |r: &Value| json!({"type": "turn_context", "payload": {"approvals_reviewer": r}}).to_string();
            let lines = [json!({"type": "session_meta", "payload": {"id": id, "source": source, "originator": from}}).to_string(), turn(&json!("auto_review")), turn(&reviewer)];
            std::fs::write(&file, lines.join("\n") + "\n").unwrap();
            file
        };
        let ask = |file: &Path, session: &str| {
            let event = json!({"hook_event_name": EVENT, "session_id": session, "transcript_path": file, "cwd": "/u/App", "tool_name": "Bash", "tool_input": {"command": "ls"}});
            request(&event.to_string(), "1".into())
        };
        let own = write("a", json!("cli"), "codex-tui", json!("user"));
        let taken = ask(&own, "a").unwrap();
        assert_eq!((taken.full().as_str(), taken.codex.as_deref(), Path::new(&taken.session)), ("ls", Some("/u/App"), own.as_path()));
        assert!(ask(&write("b", json!("vscode"), "Codex Desktop", Value::Null), "b").is_some(), "older versions name nobody");
        assert_eq!(ask(&write("c", json!("vscode"), "Codex Desktop", json!("auto_review")), "c"), None, "Codex decides by itself");
        let script = write("d", json!("exec"), "codex_exec", json!("user"));
        assert_eq!(ask(&script, "d"), None, "a script");
        // A helper asks for the session that it works for.
        let helper = write("e", json!({"subagent": {}}), "codex-tui", json!("user"));
        assert_eq!(ask(&helper, "a").map(|a| (PathBuf::from(a.session), PathBuf::from(a.transcript))), Some((own, helper.clone())));
        assert_eq!((ask(&helper, "d"), ask(&helper, "gone")), (None, None));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
