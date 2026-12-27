use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiPrefs {
    pub custom_order: Vec<String>,
    pub sort_mode: String,
    /// "list" (the compact list, default) or "cards" (the grid of narrow cards).
    pub layout: String,
    /// "system" (default), "light" or "dark".
    pub theme: String,
    /// Leave cards with no usable window out of the dashboard.
    pub hide_unavailable: bool,
    /// Keep the window above others: "list" (in the small list, default),
    /// "always" or "off".
    pub on_top: String,
    /// Window sizes in points, 0 = the default: the small list's width (its
    /// height follows the list), and the full cards' width and height.
    pub list_width: u32,
    pub cards_width: u32,
    pub cards_height: u32,
}

impl Default for UiPrefs {
    fn default() -> Self {
        Self {
            custom_order: Vec::new(),
            sort_mode: "alpha".to_string(),
            layout: "list".to_string(),
            theme: "system".to_string(),
            hide_unavailable: false,
            on_top: "list".to_string(),
            list_width: 0,
            cards_width: 0,
            cards_height: 0,
        }
    }
}

impl UiPrefs {
    pub fn list_layout(&self) -> bool {
        self.layout != "cards"
    }

    /// Whether the window should float above others right now.
    pub fn on_top_now(&self) -> bool {
        match self.on_top.as_str() {
            "always" => true,
            "off" => false,
            _ => self.list_layout(),
        }
    }
}

fn normalize_choice(value: &str, allowed: &[&str]) -> String {
    if allowed.contains(&value) { value } else { allowed[0] }.to_string()
}

fn normalize_sort_mode(mode: &str, has_custom_order: bool) -> String {
    match mode {
        "alpha" | "availability" | "underutilized" | "expiring" => mode.to_string(),
        "custom" if has_custom_order => "custom".to_string(),
        _ => "alpha".to_string(),
    }
}

pub fn load(path: &Path) -> UiPrefs {
    let Ok(raw) = fs::read_to_string(path) else {
        return UiPrefs::default();
    };
    let Ok(mut prefs) = serde_json::from_str::<UiPrefs>(&raw) else {
        return UiPrefs::default();
    };
    prefs.sort_mode = normalize_sort_mode(&prefs.sort_mode, !prefs.custom_order.is_empty());
    prefs.layout = normalize_choice(&prefs.layout, &["list", "cards"]);
    prefs.theme = normalize_choice(&prefs.theme, &["system", "light", "dark"]);
    prefs.on_top = normalize_choice(&prefs.on_top, &["list", "always", "off"]);
    for v in [&mut prefs.list_width, &mut prefs.cards_width, &mut prefs.cards_height] {
        if !(200..=20000).contains(v) {
            *v = 0;
        }
    }
    prefs
}

pub fn save(path: &Path, prefs: &UiPrefs) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let json = serde_json::to_string_pretty(prefs)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("prefs.json");
    let tmp = path.with_file_name(format!(".{file_name}.tmp.{}", std::process::id()));
    fs::write(&tmp, json)?;
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("llmquota-egui-{tag}-{}-{nanos}", std::process::id()))
    }

    #[test]
    fn load_missing_or_corrupt_returns_default_and_round_trips() {
        let dir = temp_dir("prefs");
        let path = dir.join("nested").join("native-egui-ui.json");

        assert_eq!(load(&path), UiPrefs::default());

        let saved = UiPrefs {
            custom_order: vec!["claude:".into(), "openai:".into()],
            sort_mode: "custom".into(),
            layout: "cards".into(),
            theme: "light".into(),
            hide_unavailable: true,
            on_top: "always".into(),
            list_width: 340,
            cards_width: 900,
            cards_height: 700,
        };
        save(&path, &saved).expect("save succeeds");
        assert_eq!(load(&path), saved);

        fs::write(&path, "{not-json").expect("write corrupt");
        assert_eq!(load(&path), UiPrefs::default());

        let empty_custom = UiPrefs {
            custom_order: Vec::new(),
            sort_mode: "custom".into(),
            ..UiPrefs::default()
        };
        save(&path, &empty_custom).expect("save empty custom");
        let loaded = load(&path);
        assert_eq!(loaded.sort_mode, "alpha");

        // Older files (the `compact` density flag) and unknown values load as defaults.
        fs::write(&path, r#"{"compact":true,"layout":"wide","theme":"blue"}"#).expect("write old");
        let old = load(&path);
        assert!(old.list_layout());
        assert_eq!(old.theme, "system");
        // Always on top defaults to on in the small list only.
        assert_eq!(old.on_top, "list");
        assert!(old.on_top_now());
        assert!(!UiPrefs { layout: "cards".into(), ..UiPrefs::default() }.on_top_now());
        assert!(UiPrefs { layout: "cards".into(), on_top: "always".into(), ..UiPrefs::default() }.on_top_now());
        assert!(!UiPrefs { on_top: "off".into(), ..UiPrefs::default() }.on_top_now());

        let _ = fs::remove_dir_all(&dir);
    }
}
