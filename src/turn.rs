//! Whose move is it? Decides what a session is doing from who has to act next.
//!
//! The numbers come from watching real transcripts (see RULES.md), and what needs a permission comes
//! from the public Claude Code documentation.

use crate::transcript::{Ball, Call, Transcript};

const MINUTE: f64 = 60.0;
/// An agent that thinks writes nothing. 99 of 100 answers began within 46 s.
const THINKS_AT_MOST: f64 = 3.0 * MINUTE;
/// With its process still there, the rare long thoughts fit in as well.
const THINKS_AT_MOST_OPEN: f64 = 10.0 * MINUTE;
/// A tool that is still running keeps the session busy this long.
const TOOL_AT_MOST: f64 = 60.0 * MINUTE;
/// A finished answer counts as fresh this long.
const FRESH_ANSWER: f64 = 15.0 * MINUTE;
/// Someone who has not answered by then has left the session.
const ASKS_AT_MOST: f64 = 3.0 * 60.0 * MINUTE;
/// A stop by an error is worth a card this long.
const FAILURE_SHOWN: f64 = 60.0 * MINUTE;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Status {
    /// The agent asked for a permission or an answer.
    YourTurn,
    /// It stopped by an error.
    Failed,
    Working,
    /// The answer is there.
    Done,
    /// Nothing happened for a while.
    Resting,
}

impl Status {
    /// Nothing goes on in this session until the person acts.
    pub fn needs_you(self) -> bool {
        matches!(self, Status::YourTurn | Status::Failed)
    }
    pub fn is_active(self) -> bool {
        matches!(self, Status::Working | Status::YourTurn)
    }
    /// Place in the list.
    pub fn order(self) -> u8 {
        self as u8
    }
}

/// What a tool does, as far as the person cares.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Kind {
    Command,
    Look,
    Change,
    Web,
    /// Shows a page beside the chat.
    Page,
    /// Reads or uses the page there.
    Browse,
    Plan,
    Helper,
    Wait,
    Question,
    Review,
    /// A tool of an MCP server, with the server's name.
    Connector(String),
    Other(String),
}

impl Kind {
    pub fn of(tool: &str) -> Kind {
        if let Some(rest) = tool.strip_prefix("mcp__") {
            if rest.ends_with("__update_plan") {
                return Kind::Plan;
            }
            // Our own tool, see `send`.
            if rest == "dotcrew__open_page" {
                return Kind::Page;
            }
            if matches!(rest, "dotcrew__read_page" | "dotcrew__use_page" | "dotcrew__see_page") {
                return Kind::Browse;
            }
            return Kind::Connector(rest.split("__").next().unwrap_or(rest).replace('_', " "));
        }
        match tool {
            "Bash" | "PowerShell" | "Monitor" | "REPL" => Kind::Command,
            "exec" | "exec_command" | "shell" | "local_shell" | "write_stdin" | "js" => Kind::Command,
            "Read" | "Glob" | "Grep" | "LSP" | "ToolSearch" | "view_image" => Kind::Look,
            "Edit" | "MultiEdit" | "Write" | "NotebookEdit" | "apply_patch" => Kind::Change,
            "WebFetch" | "WebSearch" | "web_search" => Kind::Web,
            "TodoWrite" | "TaskCreate" | "TaskUpdate" | "TaskGet" | "TaskList" | "update_plan" => Kind::Plan,
            "Agent" | "Task" | "SendMessage" | "spawn_agent" | "wait_agent" => Kind::Helper,
            "TaskOutput" | "ScheduleWakeup" | "wait" | "sleep" => Kind::Wait,
            "AskUserQuestion" | "request_user_input" => Kind::Question,
            "ExitPlanMode" => Kind::Review,
            other => Kind::Other(other.to_string()),
        }
    }

    /// What the agent is doing.
    /// In a list of what was done.
    pub fn name(&self, ko: bool) -> &str {
        let (k, e) = match self {
            Kind::Command => ("명령", "Command"),
            Kind::Look => ("살펴봄", "Look"),
            Kind::Change => ("고침", "Change"),
            Kind::Web => ("웹", "Web"),
            Kind::Page => ("페이지", "Page"),
            Kind::Browse => ("페이지 쓰기", "Use the page"),
            Kind::Plan => ("할 일", "To-dos"),
            Kind::Helper => ("도우미", "Helper"),
            Kind::Wait => ("기다림", "Wait"),
            Kind::Question => ("질문", "Question"),
            Kind::Review => ("계획", "Plan"),
            Kind::Connector(name) | Kind::Other(name) => return name,
        };
        if ko { k } else { e }
    }

    pub fn doing(&self, ko: bool) -> String {
        let (k, e) = match self {
            Kind::Command => ("명령 돌리는 중", "Running a command"),
            Kind::Look => ("코드 살펴보는 중", "Looking through the code"),
            Kind::Change => ("코드 고치는 중", "Changing the code"),
            Kind::Web => ("웹에서 찾아보는 중", "Looking it up on the web"),
            Kind::Page => ("옆에 페이지 여는 중", "Opening a page beside the chat"),
            Kind::Browse => ("옆 페이지 쓰는 중", "Using the page beside the chat"),
            Kind::Plan => ("할 일 정리하는 중", "Sorting out its to-dos"),
            Kind::Helper => ("도우미와 나눠서 하는 중", "Sharing the work with helpers"),
            Kind::Wait => ("결과 기다리는 중", "Waiting for a result"),
            Kind::Question => ("질문 준비하는 중", "Preparing a question"),
            Kind::Review => ("계획 세우는 중", "Making a plan"),
            Kind::Connector(name) | Kind::Other(name) => {
                return if ko { format!("{name} 쓰는 중") } else { format!("Using {name}") };
            }
        };
        (if ko { k } else { e }).into()
    }

    /// What it wants from the person.
    pub fn asking(&self, ko: bool) -> String {
        let (k, e) = match self {
            Kind::Command => ("이 명령, 돌려도 될까요?", "May I run this command?"),
            Kind::Change => ("이 파일, 고쳐도 될까요?", "May I change this file?"),
            Kind::Web => ("웹에서 찾아봐도 될까요?", "May I look this up on the web?"),
            Kind::Page => ("이 페이지, 옆에 열어도 될까요?", "May I open this page beside the chat?"),
            Kind::Question => ("물어볼 게 있어요", "I have a question"),
            Kind::Review => ("계획을 봐 주세요", "Please look at my plan"),
            Kind::Connector(name) | Kind::Other(name) => {
                return if ko { format!("{name}, 써도 될까요?") } else { format!("May I use {name}?") };
            }
            _ => ("계속해도 될까요?", "May I go on?"),
        };
        (if ko { k } else { e }).into()
    }
}

pub fn thinking(ko: bool) -> String {
    (if ko { "생각하는 중" } else { "Thinking it over" }).into()
}

/// What the process list says about a command the agent asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Run {
    /// No agent process belongs to this session.
    Unknown,
    /// The agent has started something since.
    Started,
    /// The agent is there but has started nothing.
    NotStarted,
}

/// How freely the agent may act.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Freedom {
    /// It asks before changes and commands.
    #[default]
    Asks,
    /// File changes are free.
    Edits,
    /// A check decides and rarely asks.
    Checked,
    /// It never asks for a permission.
    Free,
}

impl Freedom {
    /// From Claude Code's permission mode or Codex's approval policy.
    pub fn of(name: &str) -> Freedom {
        match name {
            "acceptEdits" => Freedom::Edits,
            "auto" => Freedom::Checked,
            "bypassPermissions" | "dontAsk" | "never" => Freedom::Free,
            _ => Freedom::Asks,
        }
    }
}

/// Seconds a call may stay without a result before it must be a question to the person.
/// `None`: it never is.
fn patience(call: &Call, freedom: Freedom, run: Run) -> Option<f64> {
    match (&call.kind, freedom) {
        (Kind::Question | Kind::Review, _) => Some(0.0),
        (_, Freedom::Free) => None,
        // The documentation lists these as free of a permission.
        (Kind::Look | Kind::Plan | Kind::Helper | Kind::Wait, _) => None,
        (Kind::Command, _) => match run {
            Run::Started => None,
            // The check in "auto" can take a while before the command starts.
            Run::NotStarted => Some(if freedom == Freedom::Checked { 30.0 } else { 8.0 }),
            // Nobody to ask, but every command has a time limit: two minutes, or what the call says.
            Run::Unknown => Some(call.limit.unwrap_or(2.0 * MINUTE) + 30.0),
        },
        // For everything else a slow tool and a question look the same in this mode.
        (_, Freedom::Edits) if call.kind == Kind::Change => None,
        (_, Freedom::Checked) => None,
        // Real changes took 6 s at most.
        (Kind::Change, _) => Some(10.0),
        // Real web searches took 30 s at most.
        _ => Some(40.0),
    }
}

/// What is known about a session right now.
#[derive(Clone, Copy, Debug)]
pub struct Now {
    /// Seconds since the transcript last grew.
    pub quiet: f64,
    /// Its agent process still runs.
    pub open: bool,
    pub run: Run,
}

/// `since` is the time in seconds that the first open call has been the only thing to wait for.
pub fn status(t: &Transcript, since: f64, now: Now) -> Status {
    let shown = |status, long: f64| if now.quiet < long { status } else { Status::Resting };
    if t.failed {
        return shown(Status::Failed, FAILURE_SHOWN);
    }
    if t.ball == Ball::Person {
        return shown(Status::Done, FRESH_ANSWER);
    }
    if t.ball == Ball::Nobody {
        return Status::Resting;
    }
    // Calls are answered in order, so only the first can be the question.
    let Some(call) = t.calls.first() else {
        return shown(Status::Working, if now.open { THINKS_AT_MOST_OPEN } else { THINKS_AT_MOST });
    };
    match patience(call, t.freedom, now.run) {
        Some(p) if since >= p => shown(Status::YourTurn, if now.open { ASKS_AT_MOST } else { THINKS_AT_MOST_OPEN }),
        _ => shown(Status::Working, if now.open { TOOL_AT_MOST } else { THINKS_AT_MOST_OPEN }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn call(tool: &str) -> Call {
        Call { id: "1".into(), kind: Kind::of(tool), detail: String::new(), at: Utc::now(), limit: None }
    }

    fn with(tool: &str, mode: &str, secs: f64, open: bool, run: Run) -> Status {
        let t = Transcript::at(Ball::Agent, vec![call(tool)], Freedom::of(mode));
        status(&t, secs, Now { quiet: secs, open, run })
    }

    #[test]
    fn a_command_that_never_started_is_a_question() {
        assert_eq!(with("Bash", "default", 9.0, true, Run::NotStarted), Status::YourTurn);
        assert_eq!(with("Bash", "default", 3.0, true, Run::NotStarted), Status::Working);
        assert_eq!(with("Bash", "auto", 9.0, true, Run::NotStarted), Status::Working);
        assert_eq!(with("Bash", "auto", 31.0, true, Run::NotStarted), Status::YourTurn);
        assert_eq!(with("Bash", "bypassPermissions", 90.0, true, Run::NotStarted), Status::Working);
        assert_eq!(with("exec", "never", 90.0, true, Run::NotStarted), Status::Working);
    }

    #[test]
    fn a_long_command_is_work() {
        assert_eq!(with("Bash", "default", 1500.0, true, Run::Started), Status::Working);
        assert_eq!(with("Bash", "default", 100.0, false, Run::Unknown), Status::Working);
        assert_eq!(with("Bash", "default", 200.0, true, Run::Unknown), Status::YourTurn);
        let mut c = call("Bash");
        c.limit = Some(600.0);
        assert_eq!(patience(&c, Freedom::Asks, Run::Unknown), Some(630.0), "a call can ask for more time");
    }

    #[test]
    fn questions_reach_the_person_in_every_mode() {
        for mode in ["default", "auto", "bypassPermissions", "dontAsk", "never"] {
            assert_eq!(with("AskUserQuestion", mode, 1.0, true, Run::Unknown), Status::YourTurn);
            assert_eq!(with("ExitPlanMode", mode, 7000.0, true, Run::Unknown), Status::YourTurn);
        }
        assert_eq!(with("AskUserQuestion", "default", 4.0 * 3600.0, true, Run::Unknown), Status::Resting);
    }

    #[test]
    fn free_tools_never_ask() {
        for tool in ["Read", "Agent", "TaskUpdate", "wait"] {
            assert_eq!(with(tool, "default", 300.0, true, Run::NotStarted), Status::Working);
        }
        assert_eq!(with("Edit", "default", 11.0, true, Run::Unknown), Status::YourTurn);
        assert_eq!(with("Edit", "acceptEdits", 11.0, true, Run::Unknown), Status::Working);
        assert_eq!(with("mcp__files__read", "default", 11.0, true, Run::Unknown), Status::Working);
        assert_eq!(with("mcp__files__read", "acceptEdits", 41.0, true, Run::Unknown), Status::YourTurn);
        assert_eq!(with("mcp__files__read", "auto", 41.0, true, Run::Unknown), Status::Working);
    }

    #[test]
    fn without_a_call_the_ball_decides() {
        let at = |ball, quiet, open| status(&Transcript::at(ball, vec![], Freedom::Asks), 0.0, Now { quiet, open, run: Run::Unknown });
        assert_eq!(at(Ball::Agent, 170.0, false), Status::Working);
        assert_eq!(at(Ball::Agent, 200.0, false), Status::Resting);
        assert_eq!(at(Ball::Agent, 200.0, true), Status::Working);
        assert_eq!(at(Ball::Person, 1.0, true), Status::Done, "no delay: the transcript says that the turn is over");
        assert_eq!(at(Ball::Person, 1000.0, true), Status::Resting);
        assert_eq!(at(Ball::Nobody, 1.0, true), Status::Resting);
        let mut failed = Transcript::at(Ball::Person, vec![], Freedom::Asks);
        failed.failed = true;
        assert_eq!(status(&failed, 0.0, Now { quiet: 5.0, open: true, run: Run::Unknown }), Status::Failed);
    }

    #[test]
    fn tools_have_plain_names() {
        assert_eq!(Kind::of("mcp__claude_ai_Notion__search").doing(true), "claude ai Notion 쓰는 중");
        assert_eq!(Kind::of("Bash").asking(true), "이 명령, 돌려도 될까요?");
        assert_eq!(Kind::of("Skill").doing(false), "Using Skill");
    }
}
