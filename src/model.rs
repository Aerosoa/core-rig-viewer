//! What a collector returns: sections for people, facts for rules and visuals,
//! raw for the inspector.
use serde::Serialize;
use serde_json::{Map, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Ok,
    Warn,
    Bad,
    Off,
    /// Readable only by an elevated process.
    Admin,
    /// Not provided by firmware, driver or sensor.
    Na,
}

/// Why a value is private. Drives the Privacy Shield.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Sens {
    Serial,
    Mac,
    Ip,
    Host,
    User,
    Id,
    Ssid,
}

pub const ADMIN_NOTE: &str =
    "Windows only returns this to elevated programs. Close CORE and run start-admin.bat, or use Restart as administrator.";
const NA_NOTE: &str = "Neither Windows nor the hardware reports this value on this PC.";

#[derive(Clone, Debug, Serialize)]
pub struct Row {
    pub k: String,
    pub v: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sens: Option<Sens>,
    /// Key of a live reading that replaces the value while the app is open.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub live: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub mono: bool,
}

impl Row {
    /// A missing or empty value becomes a badge, never an invented number.
    pub fn new(k: impl Into<String>, v: impl IntoVal) -> Row {
        let v = v.into_val().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let missing = v.is_none();
        Row {
            k: k.into(),
            v,
            status: missing.then_some(Status::Na),
            note: missing.then(|| NA_NOTE.to_string()),
            sens: None,
            live: None,
            mono: false,
        }
    }

    pub fn na(k: impl Into<String>, why: impl Into<String>) -> Row {
        Row::new(k, None::<String>).note(why)
    }

    pub fn admin(k: impl Into<String>) -> Row {
        Row { status: Some(Status::Admin), note: Some(ADMIN_NOTE.into()), ..Row::new(k, None::<String>) }
    }

    /// Only applies when the row has a value, so a badge keeps its explanation.
    pub fn status(mut self, s: Status) -> Row {
        if self.v.is_some() {
            self.status = Some(s);
        }
        self
    }

    pub fn note(mut self, n: impl Into<String>) -> Row {
        self.note = Some(n.into());
        self
    }

    /// A note for the present value; leaves the badge explanation alone when missing.
    pub fn hint(mut self, n: impl Into<String>) -> Row {
        if self.v.is_some() {
            self.note = Some(n.into());
        }
        self
    }

    /// Replaces the generic explanation shown when the value is missing.
    pub fn missing(mut self, why: impl Into<String>) -> Row {
        if self.v.is_none() {
            self.note = Some(why.into());
        }
        self
    }

    /// For a gap that is an answer in itself: nothing is there, and that is certain.
    pub fn otherwise(self, v: &str, why: impl Into<String>) -> Row {
        if self.v.is_some() {
            return self;
        }
        Row { v: Some(v.into()), status: Some(Status::Off), note: Some(why.into()), sens: None, live: None, mono: false, k: self.k }
    }

    pub fn sens(mut self, s: Sens) -> Row {
        self.sens = Some(s);
        self
    }

    pub fn live(mut self, key: impl Into<String>) -> Row {
        self.live = Some(key.into());
        self
    }

    pub fn mono(mut self) -> Row {
        self.mono = true;
        self
    }

    /// Green/grey style on-off value.
    pub fn flag(k: impl Into<String>, on: Option<bool>, yes: &str, no: &str, good: bool) -> Row {
        let r = Row::new(k, on.map(|b| if b { yes } else { no }));
        match on {
            Some(b) if b == good => r.status(Status::Ok),
            Some(_) => r.status(Status::Off),
            None => r,
        }
    }
}

pub trait IntoVal {
    fn into_val(self) -> Option<String>;
}
impl IntoVal for &str {
    fn into_val(self) -> Option<String> {
        Some(self.to_string())
    }
}
impl IntoVal for String {
    fn into_val(self) -> Option<String> {
        Some(self)
    }
}
impl IntoVal for &String {
    fn into_val(self) -> Option<String> {
        Some(self.clone())
    }
}
impl IntoVal for bool {
    fn into_val(self) -> Option<String> {
        Some(if self { "Yes" } else { "No" }.into())
    }
}
macro_rules! num_val { ($($t:ty)*) => { $(impl IntoVal for $t { fn into_val(self) -> Option<String> { Some(self.to_string()) } })* } }
num_val!(u8 u16 u32 u64 usize i32 i64);
impl<T: IntoVal> IntoVal for Option<T> {
    fn into_val(self) -> Option<String> {
        self.and_then(IntoVal::into_val)
    }
}
impl<T: IntoVal + Clone> IntoVal for &Option<T> {
    fn into_val(self) -> Option<String> {
        self.clone().into_val()
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Section {
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sub: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub rows: Vec<Row>,
    /// Starts folded in the interface (long secondary lists).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub folded: bool,
}

impl Section {
    pub fn new(title: impl Into<String>, rows: Vec<Row>) -> Section {
        Section { title: title.into(), rows, ..Default::default() }
    }
    pub fn sub(mut self, s: impl Into<String>) -> Section {
        self.sub = Some(s.into());
        self
    }
    pub fn note(mut self, s: impl Into<String>) -> Section {
        self.note = Some(s.into());
        self
    }
    pub fn folded(mut self) -> Section {
        self.folded = true;
        self
    }
}

/// Raw properties keyed by where they came from ("WMI · Win32_Processor").
#[derive(Clone, Debug, Default, Serialize)]
#[serde(transparent)]
pub struct Raw(pub Map<String, Value>);

impl Raw {
    pub fn put(&mut self, source: impl Into<String>, v: impl Serialize) {
        self.0.insert(source.into(), serde_json::to_value(v).unwrap_or(Value::Null));
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub id: &'static str,
    pub title: &'static str,
    pub sections: Vec<Section>,
    pub ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip)]
    pub raw: Raw,
}

/// Collector output before the runner stamps id and timing on it.
pub struct Output<F> {
    pub sections: Vec<Section>,
    pub facts: F,
    pub raw: Raw,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_values_become_badges() {
        let r = Row::new("CPU temperature", None::<String>).status(Status::Ok);
        assert_eq!(r.v, None);
        assert_eq!(r.status, Some(Status::Na));
        assert!(r.note.is_some());
        assert_eq!(Row::new("x", "  ").v, None);
        assert_eq!(Row::new("x", 0u32).v.as_deref(), Some("0"));
    }
}
