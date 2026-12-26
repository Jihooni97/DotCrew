//! Collects everything that a session has changed, file by file, from what the agents have written down.
//!
//! Claude Code writes the lines that really changed next to the result of a tool, for most commands as well. Codex
//! only has the patches that it was about to apply. Nothing is read from the project itself.

use crate::ask::visible;
use crate::changes::{is_below, is_work, patch};
use crate::talk::{self, Story};
use chrono::{DateTime, Local};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::Duration;

/// So many lines of one change are kept, and so many letters of a line. Some files have only one, and a very long one.
const MOST: usize = 400;
const WIDEST: usize = 600;
const PAUSE: Duration = Duration::from_secs(1);

/// Lines that stand together, and the number of the first one if that is known.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub line: Option<u64>,
    /// `+` is new, `-` goes away, and a space stays.
    pub lines: Vec<(char, String)>,
}

/// One change of one file.
#[derive(Clone, Debug, PartialEq)]
pub struct Edit {
    pub path: String,
    /// Where the call is in the transcript of the session. A helper has one of its own.
    pub call: Option<u64>,
    pub when: Option<DateTime<Local>>,
    pub parts: Vec<Part>,
    /// Lines that came and went, if they were counted.
    pub count: Option<(u32, u32)>,
    pub is_new: bool,
    pub is_gone: bool,
    pub by_command: bool,
}

/// What the person has asked for.
#[derive(Debug, PartialEq)]
pub struct Asked {
    pub id: u64,
    pub when: Option<DateTime<Local>>,
    pub text: String,
}

/// A file with all of its changes, the first one first, each with what was asked for before it.
#[derive(Clone, Debug)]
pub struct File {
    /// From the folder of the project on.
    pub name: String,
    pub path: PathBuf,
    pub count: (u32, u32),
    pub edits: Vec<(Arc<Edit>, Option<Arc<Asked>>)>,
}

impl File {
    pub fn is_new(&self) -> bool {
        self.edits.first().is_some_and(|e| e.0.is_new) && !self.is_gone()
    }

    pub fn is_gone(&self) -> bool {
        self.edits.last().is_some_and(|e| e.0.is_gone)
    }

    /// The folder and the name.
    pub fn split(&self) -> (&str, &str) {
        self.name.rsplit_once(['/', '\\']).unwrap_or(("", &self.name))
    }
}

/// The file that was changed last comes first.
#[derive(Default)]
pub struct Found {
    pub files: Vec<File>,
    /// False until everything was read for the first time.
    pub ready: bool,
}

impl Found {
    pub fn count(&self) -> (u32, u32) {
        self.files.iter().fold((0, 0), |(a, r), f| (a + f.count.0, r + f.count.1))
    }
}

/// The changes of a session that is on the screen. When it is dropped, the thread ends.
pub struct Edits(Arc<Mutex<Found>>);

impl Edits {
    pub fn new(key: &str, codex: bool, project: &str, ctx: egui::Context) -> Edits {
        let found = Arc::new(Mutex::new(Found::default()));
        let (to, key, project) = (Arc::downgrade(&found), PathBuf::from(key), project.to_string());
        std::thread::spawn(move || follow(&key, codex, &project, &to, &ctx));
        Edits(found)
    }

    pub fn found(&self) -> MutexGuard<'_, Found> {
        self.0.lock().unwrap()
    }
}

fn follow(key: &Path, codex: bool, project: &str, to: &Weak<Mutex<Found>>, ctx: &egui::Context) {
    // Looking at the files of a Linux again and again would keep it awake.
    let once = crate::wsl::is_inside(&key.to_string_lossy());
    let mut all = Collector::new(key, codex, project);
    let mut first = true;
    loop {
        let new = all.read();
        let Some(to) = to.upgrade() else { return };
        if new || first {
            *to.lock().unwrap() = Found { files: all.files(), ready: true };
            ctx.request_repaint();
        }
        drop(to);
        if once {
            return;
        }
        first = false;
        std::thread::sleep(PAUSE);
    }
}

/// Reads one transcript.
struct Source {
    story: Story,
    /// Where the calls are that have no result yet.
    calls: HashMap<String, u64>,
    /// Patches of Codex that wait for their result.
    waiting: Vec<(String, Vec<Edit>)>,
}

struct Collector {
    key: PathBuf,
    codex: bool,
    project: String,
    sources: HashMap<PathBuf, Source>,
    edits: Vec<Arc<Edit>>,
    asked: Vec<Arc<Asked>>,
}

fn text<'a>(v: &'a Value, at: &str) -> &'a str {
    v.pointer(at).and_then(Value::as_str).unwrap_or_default()
}

/// The transcripts of helpers are in a folder with the name of the session, some of them in folders below that.
fn helpers(folder: &Path, to: &mut Vec<PathBuf>, deep: u32) {
    for e in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = e.path();
        if path.is_dir() && deep > 0 {
            helpers(&path, to, deep - 1);
        } else if path.extension().is_some_and(|x| x == "jsonl") {
            to.push(path);
        }
    }
}

impl Collector {
    fn new(key: &Path, codex: bool, project: &str) -> Collector {
        Collector { key: key.into(), codex, project: project.into(), sources: HashMap::new(), edits: vec![], asked: vec![] }
    }

    /// Reads what was added. Says whether something was found.
    fn read(&mut self) -> bool {
        let mut paths = vec![self.key.clone()];
        if !self.codex {
            helpers(&self.key.with_extension("").join("subagents"), &mut paths, 3);
        }
        // Written anew: what was found before may not be there any more.
        let again = self.sources.iter().any(|(p, s)| std::fs::metadata(p).is_ok_and(|m| m.len() < s.story.read_until()));
        if again {
            (self.sources, self.edits, self.asked) = Default::default();
        }
        let (edits, asked) = (self.edits.len(), self.asked.len());
        for path in paths {
            let is_helper = path != self.key;
            let source = self.sources.entry(path.clone()).or_insert_with(|| Source { story: Story::new(self.codex), calls: HashMap::new(), waiting: vec![] });
            let Source { story, calls, waiting, .. } = source;
            let (codex, new) = (self.codex, &mut self.edits);
            let said = story.read(&path, &mut |at, line| {
                if codex { codex_line(at, line, waiting, new) } else { claude_line(at, line, is_helper, calls, new) }
            });
            if !is_helper {
                self.asked.extend(said.into_iter().filter(|s| s.mine).map(|s| Arc::new(Asked { id: s.id, when: s.when, text: s.text })));
            }
        }
        let project = &self.project;
        // Everything before `edits` was looked at already.
        let mut i = 0;
        self.edits.retain(|e| {
            i += 1;
            i <= edits || is_work(project, &e.path)
        });
        // Those of several helpers come one file after the other.
        self.edits.sort_by_key(|e| e.when);
        again || self.edits.len() != edits || self.asked.len() != asked
    }

    fn files(&self) -> Vec<File> {
        let mut places: HashMap<&str, usize> = HashMap::new();
        let mut files: Vec<File> = Vec::new();
        for e in &self.edits {
            // A helper works on what was asked for last at that time.
            let before = self.asked.partition_point(|a| e.call.map_or(a.when <= e.when, |c| a.id <= c));
            let asked = before.checked_sub(1).map(|i| self.asked[i].clone());
            let at = *places.entry(&e.path).or_insert_with(|| {
                let name = if is_below(&e.path, &self.project) { e.path[self.project.len() + 1..].to_string() } else { e.path.clone() };
                let path = if Path::new(&e.path).is_absolute() { PathBuf::from(&e.path) } else { Path::new(&self.project).join(&e.path) };
                files.push(File { name, path, count: (0, 0), edits: vec![] });
                files.len() - 1
            });
            let f = &mut files[at];
            let (a, r) = e.count.unwrap_or_default();
            f.count = (f.count.0 + a, f.count.1 + r);
            f.edits.push((e.clone(), asked));
        }
        files.sort_by_key(|f| std::cmp::Reverse(f.edits.last().and_then(|e| e.0.when)));
        files
    }
}

/// Keeps so many lines, whatever part they are in.
fn cut(mut parts: Vec<Part>) -> Vec<Part> {
    let mut room = MOST;
    for p in &mut parts {
        p.lines.truncate(room);
        room -= p.lines.len();
    }
    parts.retain(|p| !p.lines.is_empty());
    parts
}

fn plain(line: &str) -> String {
    match line.char_indices().nth(WIDEST) {
        Some((end, _)) => format!("{}…", visible(&line[..end])),
        None => visible(line),
    }
}

fn sign(line: &str) -> (char, String) {
    match line.chars().next() {
        Some(c @ ('+' | '-' | ' ')) => (c, plain(&line[1..])),
        _ => (' ', plain(line)),
    }
}

fn hunks(list: &Value) -> Vec<Part> {
    let part = |h: &Value| Part {
        line: h.get("newStart").and_then(Value::as_u64),
        // "\ No newline at end of file" is no line.
        lines: h["lines"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|l| !l.starts_with('\\')).map(sign).collect(),
    };
    cut(list.as_array().into_iter().flatten().map(part).collect())
}

fn claude_line(at: u64, line: &[u8], is_helper: bool, calls: &mut HashMap<String, u64>, to: &mut Vec<Arc<Edit>>) {
    let has = |what: &str| talk::holds(line, what.as_bytes());
    let is_call = !is_helper && has("\"type\":\"tool_use\"");
    if !is_call && !has("\"structuredPatch\"") && !has("\"bashEditDiff\"") {
        return;
    }
    let Ok(v) = serde_json::from_slice::<Value>(line) else { return };
    let parts = v.pointer("/message/content").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    if text(&v, "/type") == "assistant" {
        calls.extend(parts.iter().filter(|p| text(p, "/type") == "tool_use").map(|p| (text(p, "/id").to_string(), at)));
        return;
    }
    let call = parts.iter().find(|p| text(p, "/type") == "tool_result").and_then(|p| calls.remove(text(p, "/tool_use_id")));
    let when = crate::transcript::time(&v).map(|t| t.with_timezone(&Local));
    let result = &v["toolUseResult"];
    let edit = |path: &str| Edit { path: path.into(), call, when, parts: vec![], count: None, is_new: false, is_gone: false, by_command: false };
    if let Some(patches) = result.get("structuredPatch") {
        let path = text(result, "/filePath");
        let is_new = text(result, "/type") == "create";
        let mut e = Edit { is_new, ..edit(path) };
        if is_new {
            // There is no patch, only the content.
            let lines = text(result, "/content").lines();
            e.count = Some((lines.clone().count() as u32, 0));
            e.parts = cut(vec![Part { line: Some(1), lines: lines.take(MOST).map(|l| ('+', plain(l))).collect() }]);
        } else {
            (e.count, e.parts) = (Some(patch(patches)), hunks(patches));
        }
        // An agent can write the same once more.
        if !path.is_empty() && (is_new || e.count != Some((0, 0))) {
            to.push(Arc::new(e));
        }
    }
    let Some(by_command) = result.get("bashEditDiff") else { return };
    let list = |key: &str| by_command.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    let names = |key: &str| list(key).iter().filter_map(Value::as_str).collect::<Vec<_>>();
    let (new, gone, counts) = (names("createdFiles"), names("deletedFiles"), list("changedLines"));
    let mut seen = HashSet::new();
    for (i, path) in names("changedFiles").into_iter().chain(gone.iter().copied()).enumerate() {
        if path.is_empty() || !seen.insert(path) {
            continue;
        }
        let shown = list("files").iter().find(|f| text(f, "/filePath") == path);
        let number = |c: &Value, key: &str| c.get(key).and_then(Value::as_u64).map(|n| n as u32);
        let counted = counts.get(i).and_then(|c| Some((number(c, "added")?, number(c, "removed")?)));
        to.push(Arc::new(Edit {
            count: counted.or_else(|| shown.map(|f| patch(&f["hunks"]))),
            parts: shown.map(|f| hunks(&f["hunks"])).unwrap_or_default(),
            is_new: new.contains(&path) || shown.is_some_and(|f| f["created"] == true),
            is_gone: gone.contains(&path) || shown.is_some_and(|f| f["deleted"] == true),
            by_command: true,
            ..edit(path)
        }));
    }
}

const BEGIN: &str = "*** Begin Patch";
const END: &str = "*** End Patch";

fn codex_line(at: u64, line: &[u8], waiting: &mut Vec<(String, Vec<Edit>)>, to: &mut Vec<Arc<Edit>>) {
    let is_result = !waiting.is_empty() && talk::holds(line, b"_output\"");
    if !is_result && !talk::holds(line, BEGIN.as_bytes()) {
        return;
    }
    let Ok(v) = serde_json::from_slice::<Value>(line) else { return };
    let p = &v["payload"];
    let (kind, id) = (text(p, "/type"), text(p, "/call_id"));
    if matches!(kind, "custom_tool_call" | "function_call") {
        let input = crate::transcript::Transcript::codex_input(p);
        let command = if kind == "function_call" { text(&input, "/command") } else { text(p, "/input") };
        let when = crate::transcript::time(&v).map(|t| t.with_timezone(&Local));
        let all: Vec<Edit> = patches(command).iter().flat_map(|p| read_patch(p)).map(|e| Edit { call: Some(at), when, ..e }).collect();
        if !all.is_empty() {
            waiting.push((id.into(), all));
        }
    } else if let Some(i) = waiting.iter().position(|w| w.0 == id && kind.ends_with("_output")) {
        let (_, all) = waiting.remove(i);
        let output = p["output"].to_string();
        if !["Script failed", "verification failed", "Failed to apply"].iter().any(|bad| output.contains(bad)) {
            to.extend(all.into_iter().map(Arc::new));
        }
    }
}

/// The patches in a call. They stand there as they are, or as a text in a small program.
fn patches(call: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = call;
    while let Some(at) = rest.find(BEGIN) {
        let quote = rest[..at].chars().next_back().filter(|c| matches!(c, '"' | '\'' | '`'));
        let (mut patch, mut end) = (String::new(), rest.len());
        let mut signs = rest[at..].char_indices();
        while let Some((i, c)) = signs.next() {
            match c {
                '\\' if quote.is_some() => match signs.next().map(|(_, c)| c) {
                    Some('n') => patch.push('\n'),
                    Some('t') => patch.push('\t'),
                    Some('r') => {}
                    Some('u') => {
                        let code: String = signs.by_ref().take(4).map(|(_, c)| c).collect();
                        patch.extend(u32::from_str_radix(&code, 16).ok().and_then(char::from_u32));
                    }
                    // A line that goes on in the program.
                    Some('\n') | None => {}
                    Some(c) => patch.push(c),
                },
                c if Some(c) == quote => {
                    end = at + i;
                    break;
                }
                c => patch.push(c),
            }
            if patch.ends_with(END) {
                end = at + i + c.len_utf8();
                break;
            }
        }
        out.push(patch);
        rest = &rest[end..];
    }
    out
}

fn read_patch(patch: &str) -> Vec<Edit> {
    let mut out: Vec<Edit> = Vec::new();
    for line in patch.lines() {
        let named = |what: &str| line.strip_prefix("*** ").and_then(|l| l.strip_prefix(what)).map(str::trim);
        let edit = |path: &str| Edit { path: path.into(), call: None, when: None, parts: vec![], count: Some((0, 0)), is_new: false, is_gone: false, by_command: false };
        if let Some(path) = named("Update File:") {
            out.push(edit(path));
        } else if let Some(path) = named("Add File:") {
            out.push(Edit { is_new: true, ..edit(path) });
        } else if let Some(path) = named("Delete File:") {
            out.push(Edit { is_gone: true, count: None, ..edit(path) });
        } else if let (Some(to), Some(e)) = (named("Move to:"), out.last_mut()) {
            e.path = to.into();
        } else if let (false, Some(e)) = (line.starts_with("*** "), out.last_mut()) {
            if line.starts_with("@@") || e.parts.is_empty() {
                e.parts.push(Part { line: None, lines: vec![] });
            }
            if !line.starts_with("@@") {
                let (sign, words) = sign(line);
                let n = e.count.get_or_insert((0, 0));
                *n = (n.0 + u32::from(sign == '+'), n.1 + u32::from(sign == '-'));
                e.parts.last_mut().unwrap().lines.push((sign, words));
            }
        }
    }
    out.into_iter().map(|e| Edit { parts: cut(e.parts), ..e }).collect()
}

/// Samples for pictures.
#[cfg(debug_assertions)]
pub fn demo(lang: crate::settings::Lang) -> Edits {
    let t = |ko: &'static str, en: &'static str| crate::settings::tr(lang, ko, en).to_string();
    let today = |h, m| Local::now().date_naive().and_hms_opt(h, m, 0).and_then(|t| t.and_local_timezone(Local).earliest());
    let asked = |id, h, m, text| Some(Arc::new(Asked { id, when: today(h, m), text }));
    let first = asked(0, 14, 2, t("환불 API에 테스트를 추가해줘. 금액이 0원일 때도 확인하고.", "Add tests for the refund API. Also check what happens when the amount is 0."));
    let second = asked(4, 14, 28, t("부분 환불도 되게 해줘.", "Let customers get a part of it back as well."));
    let edit = |h, m, line: Option<u64>, body: &str| {
        let lines: Vec<_> = body.lines().map(sign).collect();
        let of = |c| lines.iter().filter(|l| l.0 == c).count() as u32;
        Edit { path: String::new(), call: Some(2), when: today(h, m), count: Some((of('+'), of('-'))), parts: vec![Part { line, lines }], is_new: false, is_gone: false, by_command: false }
    };
    let file = |name: &str, edits: Vec<(Edit, &Option<Arc<Asked>>)>| {
        let count = edits.iter().filter_map(|e| e.0.count).fold((0, 0), |(a, r), c| (a + c.0, r + c.1));
        File { name: name.into(), path: PathBuf::from(name), count, edits: edits.into_iter().map(|(e, a)| (Arc::new(e), a.clone())).collect() }
    };
    let tests = "+import { refund } from \"../src/refund\";\n+\n+test(\"a refund of 0 is refused\", () => {\n+  expect(() => refund({ paid: 0 }, 0)).toThrow(RefundError);\n+});";
    let files = vec![
        file("src/refund.ts", vec![
            (edit(14, 6, Some(18), "   const amount = order.paid - fee;\n-  if (amount < 0) throw new RefundError();\n+  if (amount <= 0) throw new RefundError();\n   return amount;"), &first),
            (edit(14, 7, Some(4), " import { Order } from \"./orders\";\n+import { RefundError } from \"./errors\";"), &first),
            (edit(14, 31, Some(24), "+export function partial(order: Order, amount: number) {\n+  return refund({ ...order, paid: amount }, 0);\n+}"), &second),
        ]),
        file("src/orders.ts", vec![(edit(14, 30, Some(41), " export function total(order: Order) {\n-  return order.items.reduce((sum, i) => sum + i.price, 0);\n+  return order.items.reduce((sum, i) => sum + i.price * i.count, 0);\n }"), &second)]),
        file("tests/refund.test.ts", vec![(Edit { is_new: true, ..edit(14, 7, Some(1), tests) }, &first)]),
        file("package-lock.json", vec![(Edit { parts: vec![], count: Some((38, 12)), by_command: true, ..edit(14, 4, None, "") }, &first)]),
        file("README.md", vec![(edit(14, 3, Some(12), "+## Refunds\n+\n+`POST /refunds` pays an order back."), &first)]),
    ];
    Edits(Arc::new(Mutex::new(Found { files, ready: true })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn lines(all: &[Value]) -> String {
        all.iter().map(|l| format!("{l}\n")).collect()
    }

    fn call(id: &str) -> Value {
        json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": id, "name": "Edit", "input": {}}]}})
    }

    fn result(id: &str, at: &str, result: Value) -> Value {
        json!({"type": "user", "timestamp": format!("2026-12-26T{at}:00Z"), "message": {"content": [{"type": "tool_result", "tool_use_id": id, "content": "ok"}]}, "toolUseResult": result})
    }

    fn ask(at: &str, words: &str) -> Value {
        json!({"type": "user", "timestamp": format!("2026-12-26T{at}:00Z"), "message": {"content": words}})
    }

    #[test]
    fn changes_of_a_session_and_its_helpers_are_put_together() {
        let dir = std::env::temp_dir().join(format!("dotcrew-edits-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("one/subagents/workflows/w1")).unwrap();
        let key = dir.join("one.jsonl");
        let patch = json!([{"oldStart": 3, "newStart": 3, "lines": [" a", "-b", "+c\u{202E}", "\\ No newline at end of file"]}]);
        let start = lines(&[
            ask("10:00", "fix a"),
            call("t1"),
            result("t1", "10:01", json!({"filePath": "/u/App/src/a.rs", "structuredPatch": patch})),
            result("t2", "10:02", json!({"filePath": "/private/tmp/x.txt", "structuredPatch": patch})),
            ask("11:00", "now b"),
            call("t3"),
            result("t3", "11:01", json!({"stdout": "", "bashEditDiff": {"changedFiles": ["/u/App/b.md", "/u/App/big.json"], "createdFiles": ["/u/App/b.md"], "deletedFiles": ["/u/App/old"],
                "changedLines": [{"added": 1, "removed": 0}, null], "files": [{"filePath": "/u/App/b.md", "created": true, "hunks": [{"newStart": 1, "lines": ["+hello"]}]}]}})),
        ]);
        std::fs::write(&key, &start).unwrap();
        std::fs::write(dir.join("one/subagents/workflows/w1/agent-1.jsonl"), lines(&[result("h1", "10:30", json!({"type": "create", "filePath": "/u/App/src/a.rs", "content": "x\ny\n", "structuredPatch": []}))])).unwrap();
        let mut all = Collector::new(&key, false, "/u/App");
        assert!(all.read());
        let files = all.files();
        assert_eq!(files.iter().map(|f| f.name.as_str()).collect::<HashSet<_>>(), HashSet::from(["src/a.rs", "b.md", "big.json", "old"]));
        assert_eq!(files.last().unwrap().name, "src/a.rs", "what was changed last comes first");
        let of = |name: &str| files.iter().find(|f| f.name == name).unwrap();
        let a = of("src/a.rs");
        assert_eq!((a.count, a.edits.len(), a.path.as_path()), ((3, 1), 2, Path::new("/u/App/src/a.rs")));
        assert_eq!(a.edits[0].0.parts, [Part { line: Some(3), lines: vec![(' ', "a".into()), ('-', "b".into()), ('+', "c<U+202E>".into())] }]);
        // The call is on the second line, and the helper has worked on the same request.
        assert_eq!(a.edits.iter().map(|(e, w)| (e.call, w.as_ref().unwrap().text.as_str())).collect::<Vec<_>>(), [(Some(start.find('\n').unwrap() as u64 * 64 + 64), "fix a"), (None, "fix a")]);
        assert_eq!((of("b.md").is_new(), of("b.md").count, of("b.md").edits[0].1.as_ref().unwrap().text.as_str()), (true, (1, 0), "now b"));
        assert_eq!((of("big.json").edits[0].0.count, of("old").is_gone()), (None, true));

        assert!(!all.read(), "nothing is new");
        std::fs::write(&key, start + &lines(&[result("t9", "12:00", json!({"filePath": "/u/App/src/a.rs", "structuredPatch": patch}))])).unwrap();
        assert!(all.read());
        assert_eq!((all.files()[0].name.as_str(), all.files()[0].edits.len()), ("src/a.rs", 3));
        std::fs::write(&key, lines(&[ask("13:00", "anew")])).unwrap();
        assert!(all.read() && all.files().len() == 1, "only the helper is left");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn patches_of_codex_are_read_in_every_form() {
        let patch = "*** Begin Patch\n*** Update File: src/a.js\n@@ x\n-old `${b}`\n+new\n@@\n+more\n*** Add File: b.md\n+hi\n*** Delete File: c\n*** End Patch";
        let program = format!("text(await tools.apply_patch(`{}`));\nawait x('*** nothing')", patch.replace('`', "\\`").replace("${", "\\${"));
        let quoted = format!("apply_patch({})", json!(patch));
        let shell = format!("apply_patch <<'EOF'\n{patch}\nEOF");
        for call in [patch, &program, &quoted, &shell] {
            assert_eq!(patches(call), [patch], "{call}");
        }
        assert_eq!(patches(&format!("{program}\n{program}")).len(), 2);
        let all = read_patch(patch);
        assert_eq!(all.iter().map(|e| (e.path.as_str(), e.count, e.is_new, e.is_gone, e.parts.len())).collect::<Vec<_>>(), [
            ("src/a.js", Some((2, 1)), false, false, 2), ("b.md", Some((1, 0)), true, false, 1), ("c", None, false, true, 0),
        ]);
        let line = |v: Value| format!("{v}\n").into_bytes();
        let call = |id: &str| line(json!({"type": "response_item", "payload": {"type": "custom_tool_call", "name": "exec", "call_id": id, "input": program}}));
        let output = |id: &str, words: &str| line(json!({"type": "response_item", "payload": {"type": "custom_tool_call_output", "call_id": id, "output": [{"type": "input_text", "text": words}]}}));
        let (mut waiting, mut found) = (vec![], vec![]);
        for l in [call("1"), call("2"), output("1", "Script failed"), output("2", "Script completed")] {
            codex_line(7, &l, &mut waiting, &mut found);
        }
        assert_eq!((found.len(), waiting.len(), found[0].call), (3, 0, Some(7)));
    }

    #[test]
    fn long_changes_are_cut() {
        let part = |n| Part { line: None, lines: vec![('+', "x".into()); n] };
        assert_eq!(cut(vec![part(300), part(300), part(5)]).iter().map(|p| p.lines.len()).collect::<Vec<_>>(), [300, 100]);
    }

    /// How long the real files take. `cargo test --release -- --ignored how_long`
    #[test]
    #[ignore]
    fn how_long_the_real_files_take_for_changes() {
        for p in crate::past::list(&dirs::home_dir().unwrap(), true) {
            let t = std::time::Instant::now();
            let mut all = Collector::new(Path::new(&p.key), p.agent == crate::monitor::Agent::Codex, &p.folder);
            all.read();
            let files = all.files();
            let shown = files.iter().flat_map(|f| &f.edits).filter(|e| !e.0.parts.is_empty()).count();
            let placed = files.iter().flat_map(|f| &f.edits).filter(|e| e.0.call.is_some()).count();
            println!("{:?} {} MB {:?}: {} files, {} changes, {shown} with lines, {placed} with a place", p.agent, std::fs::metadata(&p.key).unwrap().len() >> 20, t.elapsed(), files.len(), all.edits.len());
        }
    }
}
