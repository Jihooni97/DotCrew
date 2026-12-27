//! The steps that an agent has written down for its work, as its tools for that say. Claude Code has two of them,
//! the Claude app has one of its own, and so has Codex.

use serde_json::Value;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Waits,
    Runs,
    Done,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Step {
    pub text: String,
    pub state: State,
    /// Claude Code's own number for it, once that is known.
    id: String,
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Plan {
    /// What the agent says about it, if it does.
    pub intro: String,
    pub steps: Vec<Step>,
    /// It belongs to what the person has asked for last.
    pub fresh: bool,
    /// Something was said about steps that were written down before the part that was read.
    pub torn: bool,
}

/// The longest text of a step that is kept.
const LONGEST: usize = 300;

fn state(word: &str) -> State {
    match word {
        "completed" => State::Done,
        "in_progress" => State::Runs,
        _ => State::Waits,
    }
}

fn words(v: &Value, names: &[&str]) -> String {
    let text = names.iter().find_map(|n| v[*n].as_str()).unwrap_or_default();
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(LONGEST).collect()
}

impl Plan {
    /// The person has asked for something new.
    pub fn next_turn(&mut self) {
        self.fresh = false;
    }

    /// Worth showing while the agent works.
    pub fn is_shown(&self) -> bool {
        self.fresh && self.steps.iter().any(|s| s.state != State::Done)
    }

    /// What the agent is at.
    pub fn at_work(&self) -> Option<&str> {
        self.steps.iter().find(|s| self.fresh && s.state == State::Runs).map(|s| s.text.as_str())
    }

    /// One call of a tool. `call` is its name in the transcript.
    pub fn take(&mut self, tool: &str, input: &Value, call: &str) {
        let is_plan = tool == "update_plan" || tool.starts_with("mcp__") && tool.ends_with("__update_plan");
        let whole = ["todos", "plan", "items"].iter().find_map(|n| input[*n].as_array());
        match tool {
            _ if tool == "TodoWrite" || is_plan && whole.is_some() => {
                let Some(all) = whole else { return };
                let step = |v: &Value| Step { text: words(v, &["content", "step"]), state: state(v["status"].as_str().unwrap_or_default()), id: String::new() };
                self.steps = all.iter().map(step).filter(|s| !s.text.is_empty()).collect();
                self.intro = words(input, &["intro", "explanation"]);
                self.torn = false;
            }
            _ if is_plan => {
                if self.steps.is_empty() {
                    self.torn = true;
                }
                if input["advance"].as_bool() == Some(true) {
                    if let Some(at) = self.steps.iter().position(|s| s.state == State::Runs) {
                        self.steps[at].state = State::Done;
                    }
                    if let Some(next) = self.steps.iter_mut().find(|s| s.state == State::Waits) {
                        next.state = State::Runs;
                    }
                }
                let numbers = input["done"].as_array().into_iter().flatten().filter_map(number);
                numbers.for_each(|n| self.set(n, State::Done));
                if let Some(n) = number(&input["start"]) {
                    self.set(n, State::Runs);
                }
            }
            "TaskCreate" => {
                // A new list after everything of the last one was done.
                if !self.fresh && self.steps.iter().all(|s| s.state == State::Done) {
                    self.steps.clear();
                }
                self.intro.clear();
                let text = words(input, &["subject", "description"]);
                if !text.is_empty() {
                    self.steps.push(Step { text, state: State::Waits, id: call.into() });
                }
            }
            "TaskUpdate" => {
                let id = input["taskId"].as_str().map(String::from).or_else(|| input["taskId"].as_u64().map(|n| n.to_string())).unwrap_or_default();
                let Some(at) = self.steps.iter().position(|s| !id.is_empty() && s.id == id) else { return };
                match input["status"].as_str() {
                    Some("deleted") => drop(self.steps.remove(at)),
                    Some(word) => self.steps[at].state = state(word),
                    None => {}
                }
                let text = words(input, &["subject"]);
                if !text.is_empty() {
                    if let Some(step) = self.steps.get_mut(at) {
                        step.text = text;
                    }
                }
            }
            _ => return,
        }
        self.fresh = true;
    }

    /// The answer to a call: Claude Code numbers its steps only there.
    pub fn answered(&mut self, call: &str, answer: &str) {
        let Some(step) = self.steps.iter_mut().find(|s| !call.is_empty() && s.id == call) else { return };
        // "Task #3 created successfully: …"
        if let Some(rest) = answer.strip_prefix("Task #") {
            step.id = rest.chars().take_while(char::is_ascii_digit).collect();
        }
    }

    /// Steps are counted from 1.
    fn set(&mut self, number: usize, state: State) {
        if let Some(step) = number.checked_sub(1).and_then(|i| self.steps.get_mut(i)) {
            step.state = state;
        }
    }
}

fn number(v: &Value) -> Option<usize> {
    v.as_u64().map(|n| n as usize).or_else(|| v.as_f64().map(|n| n as usize))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use State::*;

    fn states(p: &Plan) -> Vec<State> {
        p.steps.iter().map(|s| s.state).collect()
    }

    #[test]
    fn the_claude_app_goes_from_step_to_step() {
        let mut p = Plan::default();
        let tool = "mcp__ccd_turn__update_plan";
        p.take(tool, &json!({"intro": "Two things.", "items": [{"content": "A", "status": "in_progress"}, {"content": "B  b", "status": "pending"}, {"content": "C", "status": "pending"}]}), "");
        assert_eq!((p.intro.as_str(), states(&p), p.steps[1].text.as_str()), ("Two things.", vec![Runs, Waits, Waits], "B b"));
        p.take(tool, &json!({"advance": true}), "");
        assert_eq!(states(&p), [Done, Runs, Waits]);
        p.take(tool, &json!({"done": [2], "start": 3}), "");
        assert_eq!(states(&p), [Done, Done, Runs]);
        assert!(p.is_shown());
        assert_eq!(p.at_work(), Some("C"));
        p.next_turn();
        assert_eq!(p.at_work(), None);
        assert!(!p.is_shown());
        // Numbers that do not exist do no harm.
        p.take(tool, &json!({"done": [0, 9], "start": 44}), "");
        assert!(p.is_shown() && !p.torn);
    }

    #[test]
    fn the_start_can_be_missing() {
        let mut p = Plan::default();
        p.take("mcp__ccd_turn__update_plan", &json!({"advance": true}), "");
        assert!(p.torn && !p.is_shown());
    }

    #[test]
    fn claude_code_and_codex_have_their_own_tools() {
        let mut p = Plan::default();
        p.take("TodoWrite", &json!({"todos": [{"content": "A", "status": "completed", "activeForm": "x"}, {"content": "B", "status": "in_progress"}]}), "");
        assert_eq!(states(&p), [Done, Runs]);
        p.take("update_plan", &json!({"explanation": "why", "plan": [{"step": "S", "status": "pending"}]}), "");
        assert_eq!((states(&p), p.steps[0].text.as_str(), p.intro.as_str()), (vec![Waits], "S", "why"));

        let mut p = Plan::default();
        for (call, text) in [("t1", "A"), ("t2", "B")] {
            p.take("TaskCreate", &json!({"subject": text, "description": "more"}), call);
        }
        p.answered("t1", "Task #1 created successfully: A");
        p.answered("t2", "Task #2 created successfully: B");
        p.take("TaskUpdate", &json!({"taskId": "2", "status": "in_progress"}), "");
        assert_eq!(states(&p), [Waits, Runs]);
        p.take("TaskUpdate", &json!({"taskId": "1", "status": "deleted"}), "");
        p.take("TaskUpdate", &json!({"taskId": "2", "status": "completed"}), "");
        assert_eq!(states(&p), [Done]);
        assert!(!p.is_shown());
        p.next_turn();
        p.take("TaskCreate", &json!({"subject": "C"}), "t3");
        assert_eq!((states(&p), p.steps[0].text.as_str()), (vec![Waits], "C"));
        // Other tools have fields of the same name.
        p.take("mcp__calendar__list", &json!({"items": [{"content": "x"}]}), "");
        assert_eq!(p.steps.len(), 1);
    }
}
