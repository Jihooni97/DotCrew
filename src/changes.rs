//! Which files a turn has changed, and how many lines. Claude Code writes this next to the result of a tool,
//! also for files that a command has changed. Codex does not, so its sessions show nothing here.

use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Changes {
    /// Lines that came and went, by file.
    files: BTreeMap<String, (u32, u32)>,
}

/// Counts "+" and "-" in the parts of a patch.
pub fn patch(parts: &Value) -> (u32, u32) {
    let lines = parts.as_array().into_iter().flatten().filter_map(|h| h.get("lines")?.as_array()).flatten().filter_map(Value::as_str);
    lines.fold((0, 0), |(a, r), l| match l.as_bytes().first() {
        Some(b'+') => (a + 1, r),
        Some(b'-') => (a, r + 1),
        _ => (a, r),
    })
}

/// Notes and tries of the agent, which are no part of the work.
fn is_scratch(path: &str) -> bool {
    let p = path.replace('\\', "/");
    ["/tmp/", "/private/tmp/", "/var/folders/", "/private/var/folders/"].iter().any(|d| p.starts_with(d))
        || ["/AppData/Local/Temp/", "/.claude/"].iter().any(|d| p.contains(d))
}

pub fn is_below(path: &str, folder: &str) -> bool {
    !folder.is_empty() && path.strip_prefix(folder).is_some_and(|rest| rest.starts_with(['/', '\\']))
}

/// Whether a change belongs to the work on this project.
pub fn is_work(project: &str, path: &str) -> bool {
    !path.is_empty() && (!is_scratch(path) || is_below(path, project))
}

impl Changes {
    fn add(&mut self, project: &str, path: &str, (added, removed): (u32, u32)) {
        if !is_work(project, path) {
            return;
        }
        let f = self.files.entry(path.into()).or_default();
        *f = (f.0 + added, f.1 + removed);
    }

    /// From the "toolUseResult" of an entry.
    pub fn read(&mut self, project: &str, result: &Value) {
        let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
        if let Some(parts) = result.get("structuredPatch") {
            // A new file has no patch, only its content.
            let is_new = text(result, "type") == "create";
            let lines = if is_new { (text(result, "content").lines().count() as u32, 0) } else { patch(parts) };
            self.add(project, &text(result, "filePath"), lines);
        }
        let Some(by_command) = result.get("bashEditDiff") else { return };
        let list = |key: &str| by_command.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        let (names, counts) = (list("changedFiles"), list("changedLines"));
        for (i, path) in names.iter().enumerate().filter_map(|(i, n)| Some((i, n.as_str()?))) {
            let number = |c: &Value, key: &str| c.get(key).and_then(Value::as_u64).unwrap_or(0) as u32;
            let shown = || list("files").iter().find(|f| text(f, "filePath") == path).map_or((0, 0), |f| patch(&f["hunks"]));
            let lines = counts.get(i).map_or_else(shown, |c| (number(c, "added"), number(c, "removed")));
            self.add(project, path, lines);
        }
        for path in list("deletedFiles").iter().filter_map(Value::as_str).filter(|p| !names.iter().any(|n| n == p)) {
            self.add(project, path, (0, 0));
        }
    }

    pub fn join(&mut self, other: &Changes) {
        for (path, (a, r)) in &other.files {
            let f = self.files.entry(path.clone()).or_default();
            *f = (f.0 + a, f.1 + r);
        }
    }

    /// "파일 3개 +120 −30". Empty if nothing is known: a session may have changed something all the same.
    pub fn text(&self, ko: bool) -> String {
        let (a, r) = self.files.values().fold((0, 0), |(a, r), f| (a + f.0, r + f.1));
        let files = match (self.files.len(), ko) {
            (0, _) => return String::new(),
            (n, true) => format!("파일 {n}개"),
            (1, false) => "1 file".into(),
            (n, false) => format!("{n} files"),
        };
        format!("{files}{}", lines((a, r)))
    }

    /// The files with the most lines first, named from the project's folder on.
    pub fn list(&self, project: &str) -> Vec<(String, String)> {
        let mut all: Vec<_> = self.files.iter().collect();
        all.sort_by_key(|(_, (a, r))| std::cmp::Reverse(a + r));
        let short = |p: &str| if is_below(p, project) { p[project.len() + 1..].to_string() } else { p.to_string() };
        all.into_iter().map(|(p, n)| (short(p), lines(*n).trim_start().to_string())).collect()
    }

    #[cfg(any(test, debug_assertions))]
    pub fn demo(files: &[(&str, u32, u32)]) -> Changes {
        Changes { files: files.iter().map(|(p, a, r)| (p.to_string(), (*a, *r))).collect() }
    }
}

/// " +120 −30", without a side that is zero.
fn lines((a, r): (u32, u32)) -> String {
    let part = |sign: &str, n: u32| if n == 0 { String::new() } else { format!(" {sign}{n}") };
    part("+", a) + &part("−", r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn of(results: &[Value]) -> Changes {
        let mut c = Changes::default();
        results.iter().for_each(|r| c.read("/u/App", r));
        c
    }

    #[test]
    fn edits_add_up() {
        let edit = json!({"filePath": "/u/App/src/a.rs", "structuredPatch": [{"lines": [" x", "-old", "+new", "+more"]}, {"lines": ["-gone"]}]});
        let new = json!({"type": "create", "filePath": "/u/App/b.md", "content": "one\ntwo\n", "structuredPatch": []});
        let c = of(&[edit.clone(), new, edit]);
        assert_eq!(c.text(true), "파일 2개 +6 −4");
        assert_eq!(c.list("/u/App"), [("src/a.rs".into(), "+4 −4".into()), ("b.md".to_string(), "+2".to_string())]);
        assert_eq!((of(&[]).text(true), Changes::demo(&[("a", 1, 0)]).text(false)), (String::new(), "1 file +1".into()));
    }

    #[test]
    fn commands_change_files_too() {
        let c = of(&[
            json!({"stdout": "", "bashEditDiff": {"changedFiles": ["/u/App/a", "/u/App/b"], "changedLines": [{"added": 6, "removed": 0}, {"added": 1, "removed": 2}], "deletedFiles": ["/u/App/c"], "files": []}}),
            // Some have no counts, only the patch.
            json!({"bashEditDiff": {"changedFiles": ["/u/App/a"], "files": [{"filePath": "/u/App/a", "hunks": [{"lines": ["+x", " y"]}]}]}}),
        ]);
        assert_eq!(c.text(false), "3 files +8 −2");
        assert_eq!(c.list("/u/App")[0], ("a".into(), "+7".into()));
        assert_eq!(of(&[json!({"stdout": "hi"}), json!("Error: no such file")]), Changes::default());
    }

    #[test]
    fn notes_and_tries_do_not_count() {
        let at = |p: &str| json!({"type": "create", "filePath": p, "content": "x", "structuredPatch": []});
        let c = of(&[at("/private/tmp/x.py"), at("/u/.claude/projects/App/memory/a.md"), at("C:\\Users\\u\\AppData\\Local\\Temp\\t.ps1"), at("/u/Other/a.rs")]);
        assert_eq!(c.list("/u/App"), [("/u/Other/a.rs".to_string(), "+1".to_string())]);
        // A project can be in such a place itself.
        let mut c = Changes::default();
        c.read("/tmp/App", &at("/tmp/App/a"));
        assert_eq!(c.text(false), "1 file +1");
    }
}
