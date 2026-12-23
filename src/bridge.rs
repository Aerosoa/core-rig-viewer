//! Answers the page. Every command it may send is listed in [`Core::handle`];
//! anything else is ignored. The page can never name a path or a program.
use crate::export::{self, Source};
use crate::live::{Live, Sampler};
use crate::prefs::Prefs;
use crate::scan::{self, Event, Scan};
use crate::win::{is_admin, shell};
use crate::{actions, collectors, redact};
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;

/// Work for the window's own thread.
#[derive(Debug)]
pub enum Msg {
    Eval(String),
    /// Request id, the text, and what to answer once it is on the clipboard.
    Clipboard(u64, String, Value),
    Window(String),
    Dark(bool),
    Zoom(f64),
    Show,
    /// The page is gone or never came. Load it again.
    Reload,
    /// The engine is gone.
    Lost,
    Quit,
}

type Post = Box<dyn Fn(Msg) + Send + Sync>;

pub struct Core {
    post: Post,
    hwnd: isize,
    frosted: bool,
    scan: Mutex<Option<Arc<Scan>>>,
    live: Mutex<Option<Live>>,
    pub prefs: Mutex<Prefs>,
    scanning: AtomicBool,
    watching: AtomicBool,
    /// Whether the page has reported in.
    pub heard: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Core {
    pub fn new(hwnd: isize, frosted: bool, prefs: Prefs, post: Post) -> Arc<Core> {
        let c = Arc::new(Core {
            post,
            hwnd,
            frosted,
            scan: Mutex::default(),
            live: Mutex::default(),
            prefs: Mutex::new(prefs),
            scanning: AtomicBool::new(false),
            watching: AtomicBool::new(false),
            heard: AtomicBool::new(false),
        });
        let w = c.clone();
        std::thread::spawn(move || w.watch());
        c
    }

    fn hwnd(&self) -> HWND {
        HWND(self.hwnd as _)
    }

    fn event(&self, v: impl Serialize) {
        if let Ok(j) = serde_json::to_string(&v) {
            (self.post)(Msg::Eval(format!("window.__core?.event({j})")));
        }
    }

    pub fn reply(&self, id: u64, r: Result<Value, String>) {
        let (ok, v) = match r {
            Ok(v) => (true, v),
            Err(e) => (false, json!(e)),
        };
        (self.post)(Msg::Eval(format!("window.__core?.reply({id},{ok},{v})")));
    }

    /// Runs off the window thread and answers when done.
    fn later(self: &Arc<Core>, id: u64, f: impl FnOnce(&Arc<Core>) -> Option<Result<Value, String>> + Send + 'static) {
        let c = self.clone();
        std::thread::spawn(move || {
            if let Some(r) = f(&c) {
                c.reply(id, r);
            }
        });
    }

    pub fn handle(self: &Arc<Core>, body: &str) {
        let Ok(m) = serde_json::from_str::<Value>(body) else { return };
        let (Some(id), Some(cmd)) = (m["id"].as_u64(), m["cmd"].as_str()) else { return };
        let text = |k: &str| m[k].as_str().unwrap_or("").to_string();
        match cmd {
            "init" => {
                self.heard.store(true, SeqCst);
                self.reply(id, Ok(self.init()));
            }
            "shown" => (self.post)(Msg::Show),
            "scan" => {
                let started = self.start_scan();
                self.reply(id, Ok(json!(started)));
            }
            "watch" => self.watching.store(m["on"] == true, SeqCst),
            "dark" => (self.post)(Msg::Dark(m["on"] == true)),
            "zoom" => (self.post)(Msg::Zoom(m["factor"].as_f64().unwrap_or(1.0).clamp(0.7, 2.0))),
            "window" => (self.post)(Msg::Window(text("op"))),
            "prefs" => {
                let mut p = lock(&self.prefs);
                p.apply(&m["set"]);
                p.save();
            }
            "raw" => {
                let cat = text("category");
                let raw = lock(&self.scan).as_ref().and_then(|s| s.reports.iter().find(|r| r.id == cat).map(|r| json!(r.raw)));
                self.reply(id, raw.ok_or_else(|| "This part has not been scanned yet.".into()));
            }
            // What a copy would contain, for the numbers in the menu
            "preview" => {
                let (what, cat, shield) = (text("format"), text("category"), m["shield"] != false);
                self.later(id, move |c| Some(c.build(&what, &cat, shield).map(|x| json!({ "fields": x.fields, "hidden": x.hidden, "bytes": x.text.len() }))));
            }
            "copy" => {
                let (what, cat, shield) = (text("format"), text("category"), m["shield"] != false);
                self.later(id, move |c| match c.build(&what, &cat, shield) {
                    Ok(x) => {
                        (c.post)(Msg::Clipboard(id, x.text, json!({ "fields": x.fields, "hidden": x.hidden })));
                        None
                    }
                    Err(e) => Some(Err(e)),
                });
            }
            // A command or a single value the person clicked on
            "text" => (self.post)(Msg::Clipboard(id, text("text").chars().take(20_000).collect(), json!({ "fields": 1 }))),
            "save" => {
                let (what, shield) = (text("format"), m["shield"] != false);
                self.later(id, move |c| Some(c.save(&what, shield)));
            }
            "open" => {
                let a = text("action");
                self.later(id, move |c| Some(actions::open(c.hwnd(), &a).map(|a| json!(a.opens))));
            }
            "elevate" => self.later(id, |c| {
                let r = shell::restart_elevated(c.hwnd());
                if r == Ok(true) {
                    (c.post)(Msg::Quit);
                }
                Some(r.map(|b| json!(b)))
            }),
            _ => {}
        }
    }

    fn init(&self) -> Value {
        let cats: Vec<Value> = collectors::CATEGORIES.iter().map(|(id, title)| json!({ "id": id, "title": title })).collect();
        json!({
            "version": export::VERSION,
            "admin": is_admin(),
            "frosted": self.frosted,
            "prefs": *lock(&self.prefs),
            "actions": actions::available(),
            "categories": cats,
            "shield": redact::labels(),
        })
    }

    fn start_scan(self: &Arc<Core>) -> bool {
        if self.scanning.swap(true, SeqCst) {
            return false;
        }
        let c = self.clone();
        std::thread::spawn(move || {
            let before = lock(&c.scan).clone();
            let s = scan::run(before.as_ref().map(|s| &s.facts), &|e| {
                // "Done" waits until the result is stored, so a copy right after it is never stale
                if !matches!(e, Event::Done { .. }) {
                    c.event(e);
                }
            });
            let done = json!({ "type": "done", "finished": s.finished, "ms": s.ms });
            *lock(&c.scan) = Some(Arc::new(s));
            c.scanning.store(false, SeqCst);
            c.event(done);
        });
        true
    }

    fn build(&self, format: &str, category: &str, shield: bool) -> Result<export::Copy, String> {
        let scan = lock(&self.scan).clone().ok_or("The first scan is still running.")?;
        let live = lock(&self.live).clone();
        let dismissed = lock(&self.prefs).dismissed.clone();
        let s = Source { scan: &scan, live: live.as_ref(), dismissed: &dismissed, shield };
        match format {
            "markdown" => Ok(s.markdown()),
            "compact" => Ok(s.compact()),
            "json" => Ok(s.json()),
            "raw" => s.raw(category).ok_or_else(|| "CORE does not know that category.".into()),
            _ => Err("CORE does not know that format.".into()),
        }
    }

    fn save(&self, format: &str, shield: bool) -> Result<Value, String> {
        let (kind, ext) = if format == "json" { ("JSON file", "json") } else { ("Markdown file", "md") };
        let x = self.build(if ext == "json" { "json" } else { "markdown" }, "", shield)?;
        let day = crate::util::Date::from_unix(crate::util::now_unix() + crate::util::local_offset()).iso();
        let Some(path) = shell::ask_save_path(self.hwnd(), &format!("My rig {day}"), kind, ext)? else { return Ok(Value::Null) };
        std::fs::write(&path, &x.text).map_err(|e| format!("The file could not be saved: {e}"))?;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        Ok(json!({ "fields": x.fields, "hidden": x.hidden, "name": name }))
    }

    /// Sends a reading about once a second, and rests while nobody can see it.
    fn watch(self: Arc<Core>) {
        let mut sampler: Option<Sampler> = None;
        let mut rested = true;
        loop {
            if !self.watching.load(SeqCst) || shell::hidden(self.hwnd()) {
                rested = true;
                std::thread::sleep(Duration::from_millis(250));
                continue;
            }
            let s = sampler.get_or_insert_with(Sampler::new);
            if rested {
                // Start a fresh interval, or the first value would average over the whole pause
                s.sample();
                std::thread::sleep(Duration::from_millis(500));
                rested = false;
            }
            let t = Instant::now();
            let l = s.sample();
            self.event(json!({ "type": "live", "live": l }));
            *lock(&self.live) = Some(l);
            std::thread::sleep(Duration::from_millis(1000).saturating_sub(t.elapsed()).max(Duration::from_millis(200)));
        }
    }
}
