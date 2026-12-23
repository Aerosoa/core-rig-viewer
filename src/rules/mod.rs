//! Diagnostics: turns facts about this PC into plain-English advice.
//!
//! Every rule is a function from [`Facts`] to verdicts. A rule whose facts have not
//! arrived yet says nothing, so the same code serves partial and finished scans.
pub mod bios;
mod display;
mod gpu;
mod memory;
mod network;
mod security;
mod storage;
mod system;

use crate::facts::Facts;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Critical,
    Warning,
    Optimization,
    Upgrade,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    High,
    Medium,
    Low,
}

#[derive(Clone, Debug, Serialize)]
pub struct Step {
    pub title: String,
    pub body: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<&'static str>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Guide {
    pub intro: String,
    /// Rough time a person needs.
    pub time: String,
    pub steps: Vec<Step>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caution: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Finding {
    /// Stable across scans, so a dismissal sticks.
    pub id: String,
    pub severity: Severity,
    pub category: &'static str,
    pub title: String,
    pub detected: String,
    pub target: String,
    pub why: String,
    pub impact: String,
    pub level: Level,
    /// Health points this costs.
    pub points: u32,
    pub actions: Vec<&'static str>,
    pub guide: Guide,
    /// A read-only PowerShell line that shows the same fact.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<&'static str>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Check {
    pub id: String,
    pub category: &'static str,
    pub title: String,
    pub detail: String,
}

pub enum Verdict {
    Find(Box<Finding>),
    Pass(Check),
    Unknown(Check),
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Analysis {
    pub findings: Vec<Finding>,
    pub passed: Vec<Check>,
    pub unknown: Vec<Check>,
}

impl Analysis {
    pub fn score(&self, dismissed: &[String]) -> u32 {
        let lost: u32 = self.findings.iter().filter(|f| !dismissed.contains(&f.id)).map(|f| f.points).sum();
        100 - lost.min(100)
    }
}

pub fn grade(score: u32) -> &'static str {
    match score {
        90.. => "Excellent",
        75..=89 => "Good",
        55..=74 => "Fair",
        _ => "Needs attention",
    }
}

type Rule = fn(&Facts) -> Vec<Verdict>;

const RULES: [&[Rule]; 7] =
    [&memory::RULES, &gpu::RULES, &display::RULES, &storage::RULES, &network::RULES, &security::RULES, &system::RULES];

pub fn analyze(f: &Facts) -> Analysis {
    let mut a = Analysis::default();
    for v in RULES.iter().flat_map(|r| r.iter()).flat_map(|r| r(f)) {
        match v {
            Verdict::Find(x) => a.findings.push(*x),
            Verdict::Pass(c) => a.passed.push(c),
            Verdict::Unknown(c) => a.unknown.push(c),
        }
    }
    a.findings.sort_by_key(|x| (x.severity, x.level));
    a
}

// ---- small builders that keep the rules readable ----

fn find(id: impl Into<String>, severity: Severity, category: &'static str, title: impl Into<String>) -> Finding {
    Finding {
        id: id.into(),
        severity,
        category,
        title: title.into(),
        detected: String::new(),
        target: String::new(),
        why: String::new(),
        impact: String::new(),
        level: Level::Medium,
        points: 0,
        actions: vec![],
        guide: Guide::default(),
        command: None,
    }
}

impl Finding {
    fn values(mut self, detected: impl Into<String>, target: impl Into<String>) -> Self {
        self.detected = detected.into();
        self.target = target.into();
        self
    }
    fn why(mut self, s: impl Into<String>) -> Self {
        self.why = s.into();
        self
    }
    fn impact(mut self, l: Level, s: impl Into<String>) -> Self {
        self.level = l;
        self.impact = s.into();
        self
    }
    fn open(mut self, ids: &[&'static str]) -> Self {
        self.actions = ids.to_vec();
        self
    }
    fn command(mut self, c: &'static str) -> Self {
        self.command = Some(c);
        self
    }
    fn guide(mut self, time: &str, intro: impl Into<String>, steps: Vec<Step>) -> Self {
        self.guide = Guide { intro: intro.into(), time: time.into(), steps, caution: None };
        self
    }
    fn caution(mut self, s: impl Into<String>) -> Self {
        self.guide.caution = Some(s.into());
        self
    }
    fn done(mut self) -> Vec<Verdict> {
        self.points = match (self.severity, self.level) {
            (Severity::Critical, _) => 25,
            (Severity::Warning, Level::High) => 10,
            (Severity::Warning, Level::Medium) => 7,
            (Severity::Warning, Level::Low) => 4,
            (Severity::Optimization, Level::High) => 4,
            (Severity::Optimization, Level::Medium) => 3,
            (Severity::Optimization, Level::Low) => 2,
            (Severity::Upgrade, _) => 0,
        };
        vec![Verdict::Find(Box::new(self))]
    }
}

fn step(title: &str, body: impl Into<String>) -> Step {
    Step { title: title.into(), body: body.into(), action: None }
}

fn step_open(title: &str, body: impl Into<String>, action: &'static str) -> Step {
    Step { title: title.into(), body: body.into(), action: Some(action) }
}

fn pass(id: impl Into<String>, category: &'static str, title: impl Into<String>, detail: impl Into<String>) -> Vec<Verdict> {
    vec![Verdict::Pass(Check { id: id.into(), category, title: title.into(), detail: detail.into() })]
}

fn unknown(id: impl Into<String>, category: &'static str, title: impl Into<String>, why: impl Into<String>) -> Vec<Verdict> {
    vec![Verdict::Unknown(Check { id: id.into(), category, title: title.into(), detail: why.into() })]
}

/// "a, b and c"
fn join(v: &[String]) -> String {
    match v {
        [] => String::new(),
        [a] => a.clone(),
        [head @ .., last] => format!("{} and {last}", head.join(", ")),
    }
}

#[cfg(test)]
mod tests;
