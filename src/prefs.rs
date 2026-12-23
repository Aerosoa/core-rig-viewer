//! CORE's own preferences: one small JSON file in the user's local app data folder.
//! Next to it is the browser engine's folder, which starts empty every time (see `app.rs`).
//! Nothing else is ever written without being asked to save a file.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// "auto", "light" or "dark"
    pub theme: String,
    /// "right" or "bottom"
    pub dock: String,
    pub panel_open: bool,
    pub shield: bool,
    pub dismissed: Vec<String>,
    /// Logical x, y, width, height of the window.
    pub window: Option<[f64; 4]>,
    pub maximized: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            theme: "auto".into(),
            dock: "right".into(),
            panel_open: true,
            shield: true,
            dismissed: vec![],
            window: None,
            maximized: false,
        }
    }
}

pub fn folder() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("CORE")
}

impl Prefs {
    pub fn load() -> Prefs {
        // The shield always starts on: turning it off is a choice for one session
        let p: Prefs = std::fs::read_to_string(folder().join("preferences.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        Prefs { shield: true, ..p }.valid()
    }

    fn valid(mut self) -> Prefs {
        if !matches!(self.theme.as_str(), "auto" | "light" | "dark") {
            self.theme = "auto".into();
        }
        if !matches!(self.dock.as_str(), "right" | "bottom") {
            self.dock = "right".into();
        }
        self
    }

    pub fn save(&self) {
        let dir = folder();
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(s) = serde_json::to_string_pretty(self) {
            // Write beside, then swap, so a crash never leaves half a file
            let tmp = dir.join("preferences.tmp");
            if std::fs::write(&tmp, s).is_ok() {
                let _ = std::fs::rename(&tmp, dir.join("preferences.json"));
            }
        }
    }

    /// Applies the keys the interface is allowed to change.
    pub fn apply(&mut self, v: &serde_json::Value) {
        let mut all = serde_json::to_value(&*self).unwrap_or_default();
        for k in ["theme", "dock", "panel_open", "shield", "dismissed"] {
            if let Some(x) = v.get(k) {
                all[k] = x.clone();
            }
        }
        if let Ok(p) = serde_json::from_value::<Prefs>(all) {
            *self = p.valid();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_accepts_known_values() {
        let mut p = Prefs::default();
        p.apply(&json!({ "theme": "dark", "dock": "ceiling", "window": [1, 2, 3, 4], "dismissed": ["a"] }));
        assert_eq!((p.theme.as_str(), p.dock.as_str(), p.window), ("dark", "right", None));
        assert_eq!(p.dismissed, ["a"]);
        p.apply(&json!({ "dismissed": 5 }));
        assert_eq!(p.dismissed, ["a"]); // a malformed message changes nothing
    }
}
