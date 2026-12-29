//! Saves a whole chat as a text file (Markdown), where the person wants it. Everything is read from the transcript on
//! this computer, and nothing is written anywhere else.

use crate::monitor::{Agent, Session};
use crate::settings::{tr, Lang};
use crate::talk::{self, Note, Piece, What};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// The system asks where to.
    Asking,
    Writing,
    Done(PathBuf),
    Failed(String),
}

/// One chat that is being saved, or was. `None` after the person has changed their mind.
pub struct Keeping(Arc<Mutex<Option<Step>>>);

impl Keeping {
    pub fn step(&self) -> Option<Step> {
        self.0.lock().unwrap().clone()
    }

    #[cfg(debug_assertions)]
    pub fn demo() -> Keeping {
        Keeping(Arc::new(Mutex::new(Some(Step::Done("shop.md".into())))))
    }

    /// Has to be called on the main thread, where a Mac makes its dialogs.
    pub fn start(s: &Session, lang: Lang, ctx: &egui::Context) -> Keeping {
        let step = Arc::new(Mutex::new(Some(Step::Asking)));
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let name = file_name(&s.project_name, &s.title, &today);
        let asked = rfd::AsyncFileDialog::new().set_title(tr(lang, "대화 저장", "Save chat")).set_file_name(name).add_filter("Markdown", &["md"]).save_file();
        let (to, ctx, key, codex) = (step.clone(), ctx.clone(), PathBuf::from(&s.key), s.agent == Agent::Codex);
        let head = Head { project: s.project_name.clone(), title: s.title.clone(), agent: if codex { "Codex" } else { "Claude" } };
        std::thread::spawn(move || {
            let say = |step| {
                *to.lock().unwrap() = step;
                ctx.request_repaint();
            };
            let Some(file) = wait_for(asked) else { return say(None) };
            say(Some(Step::Writing));
            let path = file.path().to_path_buf();
            let pieces = talk::whole(&key, codex);
            if pieces.is_empty() {
                return say(Some(Step::Failed(tr(lang, "아직 나눈 말이 없어요", "Nothing was said yet").into())));
            }
            say(Some(match std::fs::write(&path, text(&head, &pieces, lang)) {
                Ok(()) => Step::Done(path),
                Err(e) => Step::Failed(e.to_string()),
            }));
        });
        Keeping(step)
    }
}

/// Waits on this thread until the person has answered the dialog.
pub fn wait_for<T>(answer: impl std::future::Future<Output = T>) -> T {
    struct Wake(std::thread::Thread);
    impl std::task::Wake for Wake {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Arc::new(Wake(std::thread::current())).into();
    let mut answer = std::pin::pin!(answer);
    loop {
        if let std::task::Poll::Ready(t) = answer.as_mut().poll(&mut std::task::Context::from_waker(&waker)) {
            return t;
        }
        std::thread::park();
    }
}

struct Head {
    project: String,
    title: String,
    agent: &'static str,
}

/// A name that every system takes.
fn file_name(project: &str, title: &str, day: &str) -> String {
    let clean = |s: &str| {
        let s: String = s.chars().map(|c| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { ' ' } else { c }).collect();
        s.split_whitespace().collect::<Vec<_>>().join(" ").trim_matches('.').chars().take(50).collect::<String>().trim().to_string()
    };
    let parts = [clean(project), clean(title), day.to_string()];
    format!("{}.md", parts.iter().filter(|p| !p.is_empty()).cloned().collect::<Vec<_>>().join(" - "))
}

fn text(head: &Head, pieces: &[Piece], lang: Lang) -> String {
    let ko = lang == Lang::Ko;
    let mut out = format!("# {}\n", if head.title.is_empty() { &head.project } else { &head.title });
    if !head.title.is_empty() {
        out += &format!("\n{}\n", head.project);
    }
    let (mut day, mut speaker) = (None, None);
    for p in pieces {
        let new_day = p.when.map(|w| w.date_naive()).filter(|d| day != Some(*d));
        if let Some(d) = new_day {
            (day, speaker) = (Some(d), None);
            out += &format!("\n## {}\n", d.format("%Y-%m-%d"));
        }
        let who = match p.what {
            What::Mine(..) => tr(lang, "나", "Me"),
            _ => head.agent,
        };
        // What belongs together stands under one name.
        if speaker != Some(who) || matches!(p.what, What::Mine(..)) {
            speaker = Some(who);
            out += &format!("\n### {who}");
            if let Some(when) = p.when {
                out += &format!(" · {}", when.format("%H:%M"));
            }
            out.push('\n');
        }
        let words = match &p.what {
            What::Mine(words, pictures) => {
                let pictures = match pictures {
                    0 => String::new(),
                    n if ko => format!("_(그림 {n}장)_"),
                    1 => "_(1 picture)_".into(),
                    n => format!("_({n} pictures)_"),
                };
                [words.trim(), &pictures].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join("\n\n")
            }
            What::Agents(words) => words.trim().into(),
            What::Did(deeds) => format!("> {}", talk::sum_up(deeds, ko)),
            What::Note(Note::Stopped) => format!("_{}_", tr(lang, "여기서 멈췄어요", "Stopped here")),
            What::Note(Note::SummedUp) => format!("_{}_", tr(lang, "여기까지의 대화를 에이전트가 요약했어요", "The agent summed up what was before")),
            What::Note(Note::Denied) => format!("_{}_", tr(lang, "허락하지 않았어요", "Not allowed")),
            What::Error(words) => format!("> **{}** {}", tr(lang, "오류", "Error"), words.trim().replace('\n', "\n> ")),
        };
        out += &format!("\n{words}\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Local, TimeZone};

    #[test]
    fn a_name_that_every_system_takes() {
        assert_eq!(file_name("shop", "Fix: a/b \"c\"?\n", "2026-12-28"), "shop - Fix a b c - 2026-12-28.md");
        assert_eq!(file_name("..", "", "2026-12-28"), "2026-12-28.md");
        assert_eq!(file_name("쇼핑몰", &"가".repeat(200), "d").chars().count(), "쇼핑몰 - ".chars().count() + 50 + " - d.md".chars().count());
    }

    #[test]
    fn a_chat_becomes_a_text() {
        let at = |d, h| Local.with_ymd_and_hms(2026, 12, d, h, 5, 0).single();
        let piece = |id, when, what| Piece { id, when, what };
        let deed = |kind| talk::Deed { kind, about: String::new(), change: None, at: 0 };
        let all = [
            piece(1, at(27, 9), What::Mine("고쳐줘".into(), 1)),
            piece(2, at(27, 9), What::Did(vec![deed(crate::turn::Kind::Command), deed(crate::turn::Kind::Command)])),
            piece(3, at(27, 10), What::Agents("**다 됐어요.**\n\n```\na\n```".into())),
            piece(4, at(28, 8), What::Mine("고마워".into(), 0)),
            piece(5, at(28, 8), What::Note(Note::Stopped)),
        ];
        let head = Head { project: "shop".into(), title: "환불".into(), agent: "Claude" };
        assert_eq!(
            text(&head, &all, Lang::Ko),
            "# 환불\n\nshop\n\n## 2026-12-27\n\n### 나 · 09:05\n\n고쳐줘\n\n_(그림 1장)_\n\n### Claude · 09:05\n\n> 명령 2번\n\n**다 됐어요.**\n\n```\na\n```\n\n## 2026-12-28\n\n### 나 · 08:05\n\n고마워\n\n### Claude · 08:05\n\n_여기서 멈췄어요_\n"
        );
    }

    #[test]
    fn an_answer_from_another_thread_arrives() {
        let (say, hear) = std::sync::mpsc::channel::<std::task::Waker>();
        let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let there = done.clone();
        std::thread::spawn(move || {
            let waker = hear.recv().unwrap();
            there.store(true, std::sync::atomic::Ordering::SeqCst);
            waker.wake();
        });
        let mut say = Some(say);
        let answer = std::future::poll_fn(move |cx| {
            if done.load(std::sync::atomic::Ordering::SeqCst) {
                return std::task::Poll::Ready(7);
            }
            if let Some(say) = say.take() {
                say.send(cx.waker().clone()).unwrap();
            }
            std::task::Poll::Pending
        });
        assert_eq!(wait_for(answer), 7);
    }
}
