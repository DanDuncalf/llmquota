use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiPrefs {
    pub custom_order: Vec<String>,
    pub sort_mode: String,
    /// Reverse the active sort order (unavailable cards stay at the bottom).
    pub sort_reversed: bool,
    /// "list" (the compact list, default) or "cards" (the grid of narrow cards).
    pub layout: String,
    /// "system" (default), "light" or "dark".
    pub theme: String,
    /// Leave cards with no usable window out of the dashboard.
    pub hide_unavailable: bool,
    /// The full cards' style: "bars" (default) or "dials".
    pub card_style: String,
    /// Keep the window above others: "list" (in the small list, default),
    /// "always" or "off".
    pub on_top: String,
    /// Window sizes in points, 0 = the default: the small list's width (its
    /// height follows the list), and the full cards' width and height.
    pub list_width: u32,
    pub cards_width: u32,
    pub cards_height: u32,
    /// The window's top-left corner in points, as it was when the app last
    /// closed; None puts it where the system likes.
    pub window_pos: Option<[i32; 2]>,
    /// The graph range is how this window looks, so it is kept here, not on
    /// the server. Until it is first changed here (`views_local` false) the
    /// server's old values show; the first change copies them in.
    pub views_local: bool,
    pub view_seconds: i64,
    pub card_views: BTreeMap<String, i64>,
    /// Remote llmquota servers, in list order. This computer's server is not
    /// listed: it is always first, keeps `custom_order` above, and needs no key.
    pub servers: Vec<Server>,
    /// The server on screen: a `Server::id`, or "" for this computer.
    pub active_server: String,
    /// This computer's name in the server list ("" means "This computer").
    pub local_alias: String,
    /// Alerts already notified for this computer's server (only active ones are kept).
    pub alerts_seen: Vec<String>,
}

/// A remote server, added from its link. Never holds provider keys: only the
/// llmquota server's own access key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Server {
    pub id: String,
    pub alias: String,
    /// `http://host:port`, no trailing slash.
    pub url: String,
    pub key: String,
    /// An https:// server's certificate fingerprint (the link's `fp`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fp: Option<String>,
    /// "read" or "admin", as the server last said.
    pub role: String,
    pub custom_order: Vec<String>,
    pub alerts_seen: Vec<String>,
    pub added_at: String,
}

impl Server {
    /// The link to share it again (the same form the server hands out).
    pub fn link(&self) -> String {
        match &self.fp {
            Some(fp) => format!("{}/#key={}&fp={fp}", self.url, self.key),
            None => format!("{}/#key={}", self.url, self.key),
        }
    }
}

impl Default for UiPrefs {
    fn default() -> Self {
        Self {
            custom_order: Vec::new(),
            sort_mode: "alpha".to_string(),
            sort_reversed: false,
            layout: "list".to_string(),
            theme: "system".to_string(),
            hide_unavailable: false,
            card_style: "bars".to_string(),
            on_top: "list".to_string(),
            list_width: 0,
            cards_width: 0,
            cards_height: 0,
            window_pos: None,
            views_local: false,
            view_seconds: 0,
            card_views: BTreeMap::new(),
            servers: Vec::new(),
            active_server: String::new(),
            local_alias: String::new(),
            alerts_seen: Vec::new(),
        }
    }
}

impl UiPrefs {
    /// The remote server on screen, if any.
    pub fn active(&self) -> Option<&Server> {
        self.servers.iter().find(|s| !self.active_server.is_empty() && s.id == self.active_server)
    }

    pub fn local_name(&self) -> &str {
        if self.local_alias.trim().is_empty() { "This computer" } else { &self.local_alias }
    }

    /// The alias of the server on screen.
    pub fn active_alias(&self) -> &str {
        self.active().map_or(self.local_name(), |s| s.alias.as_str())
    }

    /// The card order of the server on screen.
    pub fn order(&self) -> &Vec<String> {
        self.active().map_or(&self.custom_order, |s| &s.custom_order)
    }

    pub fn set_order(&mut self, order: Vec<String>) {
        let id = self.active_server.clone();
        match self.servers.iter_mut().find(|s| !id.is_empty() && s.id == id) {
            Some(s) => s.custom_order = order,
            None => self.custom_order = order,
        }
    }

    /// The new alerts among `ids`, remembering only the ones still active.
    pub fn take_new_alerts(&mut self, ids: &[String]) -> Vec<String> {
        let id = self.active_server.clone();
        let seen = match self.servers.iter_mut().find(|s| !id.is_empty() && s.id == id) {
            Some(s) => &mut s.alerts_seen,
            None => &mut self.alerts_seen,
        };
        let new: Vec<String> = ids.iter().filter(|a| !seen.contains(a)).cloned().collect();
        *seen = ids.to_vec();
        new
    }

    /// The full cards show dials rather than bars.
    pub fn dials(&self) -> bool {
        self.card_style == "dials"
    }

    pub fn list_layout(&self) -> bool {
        self.layout != "cards"
    }

    /// Whether the window should float above others right now.
    /// Show this window's graph ranges in `s` (the server's settings).
    pub fn apply_views(&self, s: &mut crate::model::PulseSettings) {
        if self.views_local {
            s.view_seconds = self.view_seconds;
            s.card_views = self.card_views.iter().map(|(k, v)| (k.clone(), Some(*v))).collect();
        }
    }

    /// Set the graph range here: for one card (`None` = back to this
    /// window's default) or, with no card, the default. `server` holds the
    /// values to start from the first time.
    pub fn set_view(&mut self, server: &crate::model::PulseSettings, card: Option<&str>, seconds: Option<i64>) {
        if !self.views_local {
            self.views_local = true;
            self.view_seconds = server.view_seconds;
            self.card_views = server.card_views.iter().filter_map(|(k, v)| v.map(|v| (k.clone(), v))).collect();
        }
        match (card, seconds) {
            (Some(c), Some(v)) => {
                self.card_views.insert(c.to_string(), v);
            }
            (Some(c), None) => {
                self.card_views.remove(c);
            }
            (None, Some(v)) => self.view_seconds = v,
            (None, None) => {}
        }
    }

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
    if prefs.active().is_none() {
        prefs.active_server.clear();
    }
    for v in [&mut prefs.list_width, &mut prefs.cards_width, &mut prefs.cards_height] {
        if !(200..=20000).contains(v) {
            *v = 0;
        }
    }
    if prefs.window_pos.is_some_and(|[x, y]| x.abs() >= 20000 || y.abs() >= 20000) {
        prefs.window_pos = None;
    }
    if prefs.view_seconds <= 0 {
        prefs.views_local = false;
    }
    prefs.card_views.retain(|_, v| *v > 0);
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
    // It holds remote servers' keys: this user only.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600))?;
    }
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
    fn an_https_server_keeps_its_fingerprint_in_its_link() {
        let fp = "1KS5NJQXXPBJH8QT14T6P2J8ZRGDV8SHZHAZEMT8NFJZ4ANCKEYY";
        let s = Server { url: "https://192.168.0.99:8787".into(), key: "3QZ7K9M2D4X8V1R6T0N5B2C7HF".into(), fp: Some(fp.into()), ..Default::default() };
        let l = llmquota_core::link::Link::parse(&s.link()).unwrap();
        assert!(l.https);
        assert_eq!(l.fp.as_deref(), Some(fp));
        let plain = Server { fp: None, url: "http://192.168.0.99:8787".into(), ..s.clone() };
        assert!(!plain.link().contains("fp="));
        assert!(!serde_json::to_string(&plain).unwrap().contains("\"fp\""));
    }

    #[test]
    fn load_missing_or_corrupt_returns_default_and_round_trips() {
        let dir = temp_dir("prefs");
        let path = dir.join("nested").join("native-egui-ui.json");

        assert_eq!(load(&path), UiPrefs::default());

        let saved = UiPrefs {
            custom_order: vec!["claude:".into(), "openai:".into()],
            sort_mode: "custom".into(),
            sort_reversed: true,
            layout: "cards".into(),
            theme: "light".into(),
            hide_unavailable: true,
            card_style: "dials".into(),
            on_top: "always".into(),
            list_width: 340,
            cards_width: 900,
            cards_height: 700,
            window_pos: Some([120, -8]),
            views_local: true,
            view_seconds: 3600,
            card_views: [("kimi".to_string(), 86400)].into_iter().collect(),
            servers: vec![Server { id: "s-1".into(), alias: "Office".into(), url: "http://192.168.0.99:8787".into(), key: "3QZ7K9M2D4X8V1R6T0N5B2C7HF".into(), role: "read".into(), ..Default::default() }],
            active_server: "s-1".into(),
            local_alias: String::new(),
            alerts_seen: vec!["threshold:claude-weekly".into()],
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

        // Graph ranges: the server's until the first change here, which
        // copies the server's in; then only this window's.
        let mut server = crate::model::PulseSettings { view_seconds: 21600, ..Default::default() };
        server.card_views.insert("claude".into(), Some(3600));
        let mut p = UiPrefs::default();
        let mut shown = server.clone();
        p.apply_views(&mut shown);
        assert_eq!(shown.view_seconds, 21600);
        p.set_view(&server, Some("kimi"), Some(86400));
        assert!(p.views_local);
        assert_eq!((p.view_seconds, p.card_views.get("claude"), p.card_views.get("kimi")), (21600, Some(&3600), Some(&86400)));
        p.set_view(&server, Some("claude"), None);
        p.set_view(&server, None, Some(900));
        let mut shown = server.clone();
        p.apply_views(&mut shown);
        assert_eq!((shown.view_seconds, shown.card_views.get("claude").cloned()), (900, None));

        // Older files (the `compact` density flag) and unknown values load as defaults.
        fs::write(&path, r#"{"compact":true,"layout":"wide","theme":"blue"}"#).expect("write old");
        let old = load(&path);
        assert!(old.list_layout());
        assert_eq!(old.theme, "system");
        assert!(!old.sort_reversed);
        // Always on top defaults to on in the small list only.
        assert_eq!(old.on_top, "list");
        assert!(old.on_top_now());
        assert!(!UiPrefs { layout: "cards".into(), ..UiPrefs::default() }.on_top_now());
        assert!(UiPrefs { layout: "cards".into(), on_top: "always".into(), ..UiPrefs::default() }.on_top_now());
        assert!(!UiPrefs { on_top: "off".into(), ..UiPrefs::default() }.on_top_now());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn server_order_and_alerts_follow_the_active_server() {
        let mut p = UiPrefs { custom_order: vec!["a".into()], ..Default::default() };
        p.servers.push(Server { id: "s-1".into(), alias: "Office".into(), ..Default::default() });
        assert_eq!(p.active_alias(), "This computer");
        p.active_server = "s-1".into();
        assert_eq!(p.active_alias(), "Office");
        assert!(p.order().is_empty());
        p.set_order(vec!["b".into()]);
        assert_eq!(p.custom_order, vec!["a".to_string()], "this computer's order stays");
        assert_eq!(p.take_new_alerts(&["x".into(), "y".into()]), vec!["x".to_string(), "y".to_string()]);
        assert_eq!(p.take_new_alerts(&["y".into(), "z".into()]), vec!["z".to_string()]);
        assert_eq!(p.servers[0].alerts_seen, vec!["y".to_string(), "z".to_string()], "only active alerts are kept");
        p.active_server = "gone".into();
        assert_eq!(p.active_alias(), "This computer", "an unknown server falls back to this computer");
    }
}
