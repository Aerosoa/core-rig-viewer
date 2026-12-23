//! Runs every collector on its own thread and reports each one the moment it is done.
use crate::collectors::{self, Shared, CATEGORIES};
use crate::facts::Facts;
use crate::model::{Output, Raw, Report};
use crate::rules::{self, Analysis};
use crate::util::now_unix;
use serde::Serialize;
use serde_json::{json, Value};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Mutex;
use std::time::Instant;

#[derive(Debug, Default)]
pub struct Scan {
    /// In sidebar order once finished.
    pub reports: Vec<Report>,
    pub facts: Facts,
    pub analysis: Analysis,
    pub finished: i64,
    pub ms: u64,
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Event<'a> {
    Part { report: &'a Report, facts: Value },
    Findings { analysis: &'a Analysis },
    Done { finished: i64, ms: u64 },
}

/// `previous` keeps earlier facts in place until the new ones arrive, so advice does
/// not vanish and come back during a re-scan.
pub fn run(previous: Option<&Facts>, emit: &(dyn Fn(Event) + Sync)) -> Scan {
    let start = Instant::now();
    let shared = Shared::default();
    let state = Mutex::new(Scan { facts: previous.cloned().unwrap_or_default(), ..Default::default() });
    macro_rules! spawn_all {
        ($scope:ident, $($m:ident),*) => { $(
            $scope.spawn(|| {
                let t = Instant::now();
                let r = catch_unwind(AssertUnwindSafe(|| collectors::$m::collect(&shared)));
                let ms = t.elapsed().as_millis() as u64;
                let (id, title) = CATEGORIES.iter().find(|c| c.0 == stringify!($m)).copied().unwrap_or((stringify!($m), stringify!($m)));
                let (sections, facts, raw, error) = match r {
                    Ok(Output { sections, facts, raw }) => (sections, Some(facts), raw, None),
                    Err(e) => (vec![], None, Raw::default(), Some(why(&*e))),
                };
                let report = Report { id, title, sections, ms, error, raw };
                let mut s = state.lock().unwrap_or_else(|e| e.into_inner());
                emit(Event::Part { report: &report, facts: json!(facts) });
                s.facts.$m = facts;
                s.reports.push(report);
                s.analysis = rules::analyze(&s.facts);
                emit(Event::Findings { analysis: &s.analysis });
            });
        )* };
    }
    std::thread::scope(|scope| {
        spawn_all!(scope, overview, cpu, gpu, memory, board, storage, displays, network, power, peripherals, system);
    });
    let mut s = state.into_inner().unwrap_or_else(|e| e.into_inner());
    s.reports.sort_by_key(|r| CATEGORIES.iter().position(|c| c.0 == r.id));
    s.finished = now_unix();
    s.ms = start.elapsed().as_millis() as u64;
    emit(Event::Done { finished: s.finished, ms: s.ms });
    s
}

fn why(e: &(dyn std::any::Any + Send)) -> String {
    let m = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()));
    format!("This part of the scan stopped unexpectedly: {}", m.unwrap_or_else(|| "unknown reason".into()))
}
