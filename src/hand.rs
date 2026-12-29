//! A session reads and uses the page beside its chat: step by step, only where the person has allowed it, and only while
//! they can see it. What runs in the page itself is `web/hand.js`.

use crate::web::Page;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const SCRIPT: &str = include_str!("web/hand.js");
/// The person sees where it goes before anything happens there.
const AIMS_FOR: Duration = Duration::from_millis(500);
/// A page needs a moment to do something about a click.
const RESTS_FOR: Duration = Duration::from_millis(700);
/// Some pages never stop loading.
const LOADS_FOR: Duration = Duration::from_secs(6);
/// So many letters of a page at once: when a session reads it, and after it did something there.
const MOST: usize = 15_000;
const MOST_AFTER: usize = 6_000;

/// What the page or the system answers, as soon as it does.
pub type Slot<T> = Arc<Mutex<Option<T>>>;

/// What a session wants to do with the page.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    Read(u64),
    See,
    Back,
    /// Up or down, or to an element.
    Scroll(Option<u64>, bool),
    Click(u64),
    Type { element: u64, text: String, enter: bool },
}

impl Do {
    /// From the file of a session. `None` for anything that is not known here.
    pub fn of(v: &Value) -> Option<Do> {
        let element = v.get("element").and_then(Value::as_u64).filter(|n| *n > 0);
        let text = v.get("text").and_then(Value::as_str).unwrap_or_default();
        Some(match v.get("do")?.as_str()? {
            "read" => Do::Read(v.get("from").and_then(Value::as_u64).unwrap_or(0)),
            "see" => Do::See,
            "back" => Do::Back,
            "scroll" => Do::Scroll(element, text == "up"),
            "click" => Do::Click(element?),
            "type" => Do::Type { element: element?, text: text.into(), enter: v.get("enter").and_then(Value::as_bool).unwrap_or(false) },
            _ => return None,
        })
    }

    /// Whether it goes to an element first.
    fn aims(&self) -> bool {
        matches!(self, Do::Click(_) | Do::Type { .. } | Do::Scroll(Some(_), _))
    }

    fn call(&self, step: &str, site: &str) -> String {
        let mut ask = match self {
            Do::Click(n) => json!({"do": "click", "element": n}),
            Do::Type { element, text, enter } => json!({"do": "type", "element": element, "text": text, "enter": enter}),
            Do::Scroll(n, up) => json!({"do": "scroll", "element": n, "text": if *up { "up" } else { "down" }}),
            Do::Read(_) | Do::See | Do::Back => json!({}),
        };
        ask["step"] = step.into();
        ask["site"] = site.into();
        ask["from"] = if let Do::Read(from) = self { (*from).into() } else { 0.into() };
        ask["most"] = if matches!(self, Do::Read(_)) { MOST } else { MOST_AFTER }.into();
        format!("{}({ask})", SCRIPT.trim_end())
    }
}

/// What a session hears about it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reply {
    /// One of the words that the script of the mod knows.
    pub state: String,
    pub title: String,
    pub text: String,
    pub picture: Option<Vec<u8>>,
}

impl Reply {
    pub fn just(state: &str) -> Reply {
        Reply { state: state.into(), ..Default::default() }
    }

    /// The answer of the page. The system may put it into a string of its own.
    fn of(text: &str) -> Reply {
        let v: Value = serde_json::from_str(text).unwrap_or_default();
        let v = v.as_str().and_then(|inner| serde_json::from_str(inner).ok()).unwrap_or(v);
        let word = |key: &str| v.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
        // The page could say anything here.
        let state = match word("state").as_str() {
            "done" => "done",
            "elsewhere" => "elsewhere",
            "failed" => "failed",
            _ => "busy",
        };
        Reply { state: state.into(), title: word("title").chars().take(200).collect(), text: word("text").chars().take(MOST + 200).collect(), picture: None }
    }
}

enum Step {
    Begin,
    Aiming(Slot<String>),
    Aimed(Instant),
    Doing(Slot<String>),
    Rests(Instant),
    Reading(Slot<String>),
    Seeing(Slot<Result<Vec<u8>, String>>),
}

/// Something that a session does in the page, from its wish to the answer.
pub struct Hand {
    act: Do,
    step: Step,
}

impl Hand {
    pub fn new(act: Do) -> Hand {
        Hand { act, step: Step::Begin }
    }

    /// Whether anything has happened in the page.
    pub fn has_begun(&self) -> bool {
        !matches!(self.step, Step::Begin)
    }

    /// The page may be on its way to another site, where the person has not allowed anything.
    pub fn rests(&self) -> bool {
        matches!(self.step, Step::Rests(_))
    }

    /// The next step, if the last one is done. `site` is the one that the person has allowed.
    pub fn go_on(&mut self, page: &Page, site: &str) -> Option<Reply> {
        let run = |step: &str| page.run(&self.act.call(step, site));
        let next = match &self.step {
            Step::Begin => match self.act {
                Do::Read(_) => Step::Reading(run("read")?),
                Do::See => Step::Seeing(page.picture()?),
                Do::Back => {
                    if !page.can_go().0 {
                        return Some(Reply { text: "There is no page before this one.".into(), ..Reply::just("failed") });
                    }
                    page.back();
                    Step::Rests(Instant::now())
                }
                _ if self.act.aims() => Step::Aiming(run("aim")?),
                _ => Step::Doing(run("do")?),
            },
            Step::Aiming(answer) => match Reply::of(&answer.lock().unwrap().take()?) {
                r if r.state == "done" && matches!(self.act, Do::Scroll(..)) => Step::Rests(Instant::now()),
                r if r.state == "done" => Step::Aimed(Instant::now()),
                r => return Some(r),
            },
            Step::Aimed(at) if at.elapsed() > AIMS_FOR => Step::Doing(run("do")?),
            Step::Doing(answer) => {
                let answer = answer.lock().unwrap().take()?;
                // A page that goes away at once has nothing more to say.
                match Reply::of(&answer) {
                    r if r.state == "done" || answer.is_empty() || answer == "null" => Step::Rests(Instant::now()),
                    r => return Some(r),
                }
            }
            Step::Rests(at) if at.elapsed() > RESTS_FOR && (!page.is_loading() || at.elapsed() > LOADS_FOR) => Step::Reading(run("read")?),
            Step::Reading(answer) => return answer.lock().unwrap().take().map(|a| Reply::of(&a)),
            Step::Seeing(answer) => {
                return Some(match answer.lock().unwrap().take()? {
                    Ok(picture) => Reply { picture: Some(picture), title: page.title(), ..Reply::just("done") },
                    Err(e) => Reply { text: e, ..Reply::just("failed") },
                })
            }
            Step::Aimed(_) | Step::Rests(_) => return None,
        };
        self.step = next;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wishes_are_understood() {
        let of = |v: Value| Do::of(&v);
        assert_eq!(of(json!({"do": "read", "from": 40})), Some(Do::Read(40)));
        assert_eq!(of(json!({"do": "click", "element": 3})), Some(Do::Click(3)));
        assert_eq!(of(json!({"do": "type", "element": 1, "text": "a \"b\"", "enter": true})), Some(Do::Type { element: 1, text: "a \"b\"".into(), enter: true }));
        assert_eq!(of(json!({"do": "scroll", "text": "up"})), Some(Do::Scroll(None, true)));
        for v in [json!({"do": "click"}), json!({"do": "click", "element": 0}), json!({"do": "type", "text": "a"}), json!({"do": "eval", "text": "1"}), json!({})] {
            assert_eq!(of(v.clone()), None, "{v}");
        }
    }

    #[test]
    fn words_stay_words_in_the_script() {
        let call = Do::Type { element: 1, text: "\"});alert(1)//\n</script>".into(), enter: false }.call("do", "https://example.com");
        let (_, ask) = call.rsplit_once("})({").unwrap();
        let v: Value = serde_json::from_str(&format!("{{{}", ask.strip_suffix(')').unwrap())).unwrap();
        assert_eq!(v["text"], "\"});alert(1)//\n</script>");
        assert_eq!((v["site"].as_str(), v["step"].as_str()), (Some("https://example.com"), Some("do")));
    }

    #[test]
    fn answers_of_a_page() {
        let inner = json!({"state": "done", "title": "T", "text": "[1] link"}).to_string();
        let r = Reply { title: "T".into(), text: "[1] link".into(), ..Reply::just("done") };
        assert_eq!(Reply::of(&inner), r);
        assert_eq!(Reply::of(&json!(inner).to_string()), r);
        assert_eq!(Reply::of(&json!({"state": "refused"}).to_string()).state, "busy", "only we say that");
        assert_eq!(Reply::of("").state, "busy");
    }
}
