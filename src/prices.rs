//! What the tokens would cost through the API.
//!
//! Copied from the makers' public price lists on the day in `CHECKED_ON`:
//! https://platform.claude.com/docs/en/about-claude/pricing
//! https://developers.openai.com/api/docs/pricing

pub const CHECKED_ON: &str = "2026-12-23";

/// Tokens of one request, by how they are charged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Request {
    /// Read for the first time and not kept.
    pub fresh: u64,
    /// Put into the cache for minutes, and for an hour.
    pub kept_short: u64,
    pub kept_long: u64,
    /// Read again from the cache.
    pub again: u64,
    pub output: u64,
    /// Fast mode costs twice as much.
    pub fast: bool,
    /// Kept inside the US: a tenth more.
    pub us_only: bool,
}

impl Request {
    pub fn prompt(&self) -> u64 {
        self.fresh + self.kept_short + self.kept_long + self.again
    }
    pub fn tokens(&self) -> u64 {
        self.prompt() + self.output
    }
}

/// Long prompts cost more with some models.
#[derive(Clone, Copy)]
enum Long {
    Same,
    /// Above this many tokens the whole request costs more: factors for the prompt and the output.
    Above(u64, f64, f64),
}

/// Model, then US dollars per million tokens: input, output, input from the cache.
type Row = (&'static str, f64, f64, f64, Long);

const GPT_LONG: Long = Long::Above(272_000, 2.0, 1.5);

const ROWS: &[Row] = &[
    ("claude-fable-5-2", 8.0, 40.0, 0.20, Long::Same),
    ("claude-mythos-5-2", 8.0, 40.0, 0.20, Long::Same),
    ("claude-fable-5-1", 10.0, 50.0, 0.25, Long::Same),
    ("claude-mythos-5-1", 10.0, 50.0, 0.25, Long::Same),
    ("claude-fable-5", 10.0, 50.0, 1.0, Long::Same),
    ("claude-mythos-5", 10.0, 50.0, 1.0, Long::Same),
    ("claude-opus-5-6", 4.0, 20.0, 0.20, Long::Same),
    ("claude-opus-5-5", 4.0, 20.0, 0.20, Long::Same),
    ("claude-opus-5", 5.0, 25.0, 0.50, Long::Same),
    ("claude-opus-4-8", 5.0, 25.0, 0.50, Long::Same),
    ("claude-opus-4-7", 5.0, 25.0, 0.50, Long::Same),
    ("claude-opus-4-6", 5.0, 25.0, 0.50, Long::Same),
    ("claude-opus-4-5", 5.0, 25.0, 0.50, Long::Same),
    ("claude-opus-4-1", 15.0, 75.0, 1.50, Long::Same),
    ("claude-opus-4", 15.0, 75.0, 1.50, Long::Same),
    ("claude-sonnet-5-6", 2.0, 10.0, 0.10, Long::Same),
    ("claude-sonnet-5-5", 2.0, 10.0, 0.10, Long::Same),
    ("claude-sonnet-5", 2.0, 10.0, 0.20, Long::Same),
    ("claude-sonnet-4-6", 3.0, 15.0, 0.30, Long::Same),
    ("claude-sonnet-4-5", 3.0, 15.0, 0.30, Long::Same),
    ("claude-sonnet-4", 3.0, 15.0, 0.30, Long::Same),
    ("claude-haiku-5-5", 0.10, 0.50, 0.01, Long::Above(100_000, 5.0, 5.0)),
    ("claude-haiku-4-5", 1.0, 5.0, 0.10, Long::Same),
    ("gpt-6.3-astra", 8.0, 40.0, 0.40, GPT_LONG),
    ("gpt-6.2-astra", 8.0, 40.0, 0.40, GPT_LONG),
    ("gpt-6-astra", 10.0, 50.0, 1.0, GPT_LONG),
    ("gpt-6.2-sol", 2.0, 10.0, 0.10, GPT_LONG),
    ("gpt-6.1-sol", 2.0, 10.0, 0.10, GPT_LONG),
    ("gpt-6-sol", 2.0, 10.0, 0.20, GPT_LONG),
    ("gpt-6.1-terra", 1.0, 5.0, 0.05, GPT_LONG),
    ("gpt-6-luna", 0.10, 0.50, 0.01, GPT_LONG),
    ("gpt-5.6-sol", 5.0, 30.0, 0.50, GPT_LONG),
    ("gpt-5.6-terra", 2.0, 12.0, 0.20, GPT_LONG),
    ("gpt-5.6-luna", 0.20, 1.20, 0.02, GPT_LONG),
    ("gpt-5.5", 5.0, 30.0, 0.50, GPT_LONG),
    ("gpt-5.4", 2.50, 15.0, 0.25, GPT_LONG),
    ("gpt-5.4-mini", 0.75, 4.50, 0.075, Long::Same),
    ("gpt-5.4-nano", 0.20, 1.25, 0.02, Long::Same),
    ("gpt-5.2", 1.75, 14.0, 0.175, Long::Same),
    ("gpt-5.1", 1.25, 10.0, 0.125, Long::Same),
];

/// The name in the price list: "us.anthropic.claude-opus-4-5-20251101-v1:0" is "claude-opus-4-5".
fn list_name(model: &str) -> String {
    let m = model.to_lowercase();
    let m = m.find("claude-").map_or(m.as_str(), |i| &m[i..]);
    let m = m.split(['[', '@', ':']).next().unwrap_or(m);
    let mut parts: Vec<&str> = m.split('-').collect();
    while parts.last().is_some_and(|p| *p == "latest" || *p == "v1" || (p.len() == 8 && p.bytes().all(|b| b.is_ascii_digit()))) {
        parts.pop();
    }
    parts.join("-")
}

/// Dollars for one request, or `None` for a model that is not in the list. A guess from a similar
/// name would look as exact as a real price.
pub fn price(model: &str, r: &Request) -> Option<f64> {
    let name = list_name(model);
    let (_, input, output, again, long) = ROWS.iter().find(|row| row.0 == name)?;
    let (up_in, up_out) = match long {
        Long::Above(limit, i, o) if r.prompt() > *limit => (*i, *o),
        _ => (1.0, 1.0),
    };
    // Keeping costs a quarter more than reading, and twice as much for an hour, with every model here.
    let read = input * (r.fresh as f64 + 1.25 * r.kept_short as f64 + 2.0 * r.kept_long as f64) + again * r.again as f64;
    let sum = (read * up_in + output * r.output as f64 * up_out) / 1e6;
    Some(sum * if r.fast { 2.0 } else { 1.0 } * if r.us_only { 1.1 } else { 1.0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    const M: u64 = 1_000_000;

    fn dollars(model: &str, r: Request) -> f64 {
        (price(model, &r).unwrap() * 1e6).round() / 1e6
    }

    #[test]
    fn every_kind_of_token_has_its_price() {
        let one = |f: fn(&mut Request)| {
            let mut r = Request::default();
            f(&mut r);
            dollars("claude-opus-5-6", r)
        };
        assert_eq!(one(|r| r.fresh = M), 4.0);
        assert_eq!(one(|r| r.kept_short = M), 5.0);
        assert_eq!(one(|r| r.kept_long = M), 8.0);
        assert_eq!(one(|r| r.again = M), 0.2);
        assert_eq!(one(|r| r.output = M), 20.0);
        assert_eq!(one(|r| (r.output, r.fast) = (M, true)), 40.0);
    }

    #[test]
    fn long_prompts_cost_more() {
        assert_eq!(dollars("claude-haiku-5-5", Request { fresh: 100_000, ..Default::default() }), 0.01);
        assert_eq!(dollars("claude-haiku-5-5", Request { fresh: 200_000, output: 10_000, ..Default::default() }), 0.125);
        assert_eq!(dollars("gpt-6.3-astra", Request { fresh: M, output: M, ..Default::default() }), 76.0);
        assert_eq!(dollars("claude-opus-5-6", Request { fresh: 2 * M, ..Default::default() }), 8.0);
    }

    #[test]
    fn names_are_matched_exactly() {
        assert_eq!(list_name("us.anthropic.claude-opus-4-5-20251101-v1:0"), "claude-opus-4-5");
        assert_eq!(list_name("claude-opus-5-6[1m]"), "claude-opus-5-6");
        assert!(price("claude-opus-4-20250514", &Request::default()).is_some());
        for unknown in ["claude-opus-6", "gpt-5", "codex-auto-review", "<synthetic>", ""] {
            assert!(price(unknown, &Request::default()).is_none(), "{unknown}");
        }
        let mut names: Vec<_> = ROWS.iter().map(|r| r.0).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), ROWS.len());
    }
}
