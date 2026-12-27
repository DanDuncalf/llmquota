//! The Add server / Edit dialog, the yes/no box for resets and removals,
//! and the check a link gets before it is saved.

use crate::settings_menu::ADMIN_WARNING;
use eframe::egui;
use llmquota_core::link::Link;
use llmquota_egui::client::{key_problem_message, KEY_HEADER};
use llmquota_egui::prefs::{Server, UiPrefs};
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
pub enum Check {
    /// The server answered: "read" or "admin".
    Ok(String),
    Refused(String),
    Unreachable(String),
}

/// `GET /api/access` with the link's key: the role, or why not.
pub fn check_link(link: &Link) -> Check {
    let agent = llmquota_egui::client::agent_for(link.fp.as_deref(), Duration::from_secs(6));
    let base = link.base_url();
    match agent.get(&format!("{base}/api/access")).set(KEY_HEADER, &link.key).call() {
        Ok(r) => {
            let v: serde_json::Value = serde_json::from_str(&r.into_string().unwrap_or_default()).unwrap_or_default();
            match v["role"].as_str() {
                Some(role) => Check::Ok(role.to_string()),
                // An older server answers with no role: it checks no key.
                None => Check::Refused("That server doesn't check keys. Update llmquota there.".into()),
            }
        }
        Err(ureq::Error::Status(code, r)) => {
            let v: serde_json::Value = serde_json::from_str(&r.into_string().unwrap_or_default()).unwrap_or_default();
            match v["error"].as_str() {
                Some(e) => Check::Refused(key_problem_message(e, "The server")),
                None if code == 404 => Check::Refused("That address answered, but it isn't an llmquota server (or it is too old for keys).".into()),
                None => Check::Refused(format!("That address answered HTTP {code}, but it isn't an llmquota server.")),
            }
        }
        Err(e) if llmquota_egui::client::pin_problem(&e) => Check::Refused("That server's certificate doesn't match this link. Get a new link from it.".into()),
        Err(ureq::Error::Transport(_)) => Check::Unreachable(format!("Can't reach {base}. It may be off, or its LAN connections are off.")),
    }
}

/// Addresses a link may cross the internet to, unencrypted.
fn is_public(host: &str) -> bool {
    match host.trim_matches(['[', ']']).parse::<IpAddr>() {
        Ok(IpAddr::V4(v)) => !(v.is_private() || v.is_loopback() || v.is_link_local() || (v.octets()[0] == 100 && (v.octets()[1] & 0xC0) == 64)),
        Ok(IpAddr::V6(v)) => !(v.is_loopback() || (v.segments()[0] & 0xfe00) == 0xfc00 || (v.segments()[0] & 0xffc0) == 0xfe80),
        Err(_) => false, // a name: usually local (name.local, a tailnet)
    }
}

fn is_this_computer(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "localhost" | "[::1]")
}

pub struct ServerDialog {
    /// The server being edited, or None to add one.
    pub editing: Option<String>,
    pub alias: String,
    pub link: String,
    check: Option<Arc<Mutex<Option<Check>>>>,
    result: Option<Check>,
}

pub enum DialogOutcome {
    Open,
    Cancel,
    /// Save this server (new or changed) and show it.
    Save(Server),
}

impl ServerDialog {
    pub fn add(clipboard_link: Option<String>) -> ServerDialog {
        let alias = clipboard_link.as_deref().and_then(|l| Link::parse(l).ok()).and_then(|l| l.name).unwrap_or_default();
        ServerDialog { editing: None, alias, link: clipboard_link.unwrap_or_default(), check: None, result: None }
    }

    pub fn edit(s: &Server, clear_link: bool) -> ServerDialog {
        ServerDialog { editing: Some(s.id.clone()), alias: s.alias.clone(), link: if clear_link { String::new() } else { s.link() }, check: None, result: None }
    }

    fn server(&self, link: &Link, role: &str, prefs: &UiPrefs) -> Server {
        let existing = self.editing.as_ref().and_then(|id| prefs.servers.iter().find(|s| &s.id == id)).or_else(|| prefs.servers.iter().find(|s| s.url == link.base_url()));
        let alias = Some(self.alias.trim().to_string()).filter(|a| !a.is_empty()).or_else(|| existing.map(|e| e.alias.clone())).or_else(|| link.name.clone()).unwrap_or_else(|| link.host.clone());
        let mut s = existing.cloned().unwrap_or_else(|| Server { id: format!("s-{}", llmquota_core::access::generate()[..8].to_lowercase()), added_at: chrono::Utc::now().to_rfc3339(), ..Default::default() });
        s.alias = alias;
        s.url = link.base_url();
        s.key = link.key.clone();
        s.fp = link.fp.clone();
        s.role = role.to_string();
        s
    }

    pub fn show(&mut self, ctx: &egui::Context, prefs: &UiPrefs) -> DialogOutcome {
        let done = self.check.as_ref().and_then(|slot| slot.lock().unwrap().take());
        if let Some(r) = done {
            self.result = Some(r);
            self.check = None;
        }
        let mut out = DialogOutcome::Open;
        let title = if self.editing.is_some() { "Edit server" } else { "Add server" };
        egui::Window::new(title).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).default_width(300.0).show(ctx, |ui| {
            ui.label("Alias");
            ui.add(egui::TextEdit::singleline(&mut self.alias).hint_text("Office").desired_width(280.0));
            ui.add_space(6.0);
            ui.label("Link");
            let edited = ui.add(egui::TextEdit::multiline(&mut self.link).hint_text("http://192.168.0.99:8787/#key=...").font(egui::TextStyle::Monospace).desired_rows(2).desired_width(280.0)).changed();
            if edited {
                self.result = None;
            }
            let parsed = Link::parse(&self.link);
            let mut ok_to_add = false;
            match &parsed {
                _ if self.link.trim().is_empty() => {}
                Err(e) => {
                    ui.colored_label(egui::Color32::from_rgb(0xF8, 0x71, 0x71), e.message());
                }
                Ok(l) if is_this_computer(&l.host) => {
                    ui.label("That's this computer. Choose This computer in the server list instead.");
                }
                Ok(l) => {
                    ok_to_add = true;
                    let dup = prefs.servers.iter().find(|s| s.url == l.base_url() && Some(&s.id) != self.editing.as_ref());
                    match dup {
                        Some(d) => ui.label(format!("Already in your list as {}. Saving updates its key.", d.alias)),
                        None => ui.label("Looks good"),
                    };
                    if !l.https && is_public(&l.host) {
                        ui.colored_label(egui::Color32::from_rgb(0xF5, 0x9E, 0x0B), "This connection isn't encrypted. Use it only on networks you trust, or turn on HTTPS on that server, or connect through Tailscale, WireGuard or an SSH tunnel.");
                    }
                }
            }
            ui.add_space(8.0);
            match (&self.result, &parsed) {
                (Some(Check::Ok(role)), Ok(l)) if role == "admin" => {
                    ui.colored_label(egui::Color32::from_rgb(0xF5, 0x9E, 0x0B), format!("This is an admin link. {ADMIN_WARNING}"));
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() {
                            out = DialogOutcome::Cancel;
                        }
                        if ui.button("Add as admin").clicked() {
                            out = DialogOutcome::Save(self.server(l, "admin", prefs));
                        }
                    });
                    return;
                }
                (Some(Check::Ok(role)), Ok(l)) => {
                    out = DialogOutcome::Save(self.server(l, role, prefs));
                    return;
                }
                (Some(Check::Refused(m)), _) => {
                    ui.colored_label(egui::Color32::from_rgb(0xF8, 0x71, 0x71), m);
                }
                (Some(Check::Unreachable(m)), Ok(l)) => {
                    ui.label(m);
                    if ui.button("Save anyway").clicked() {
                        out = DialogOutcome::Save(self.server(l, "", prefs));
                    }
                }
                _ => {}
            }
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    out = DialogOutcome::Cancel;
                }
                let checking = self.check.is_some();
                let label = if checking { "Checking\u{2026}" } else if self.editing.is_some() { "Save" } else { "Add" };
                if ui.add_enabled(ok_to_add && !checking, egui::Button::new(label)).clicked() {
                    if let Ok(l) = parsed.clone() {
                        let slot = Arc::new(Mutex::new(None));
                        self.check = Some(slot.clone());
                        self.result = None;
                        let ctx = ctx.clone();
                        std::thread::spawn(move || {
                            *slot.lock().unwrap() = Some(check_link(&l));
                            ctx.request_repaint();
                        });
                    }
                }
            });
        });
        out
    }
}

/// A yes/no box: the question, then Cancel (default) and the danger button.
pub struct Confirm {
    pub title: String,
    pub body: String,
    pub yes: String,
    pub action: ConfirmAction,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ConfirmAction {
    ResetKey(String),
    SetTls(bool),
    RemoveServer(String),
}

impl Confirm {
    pub fn reset(role: &str) -> Confirm {
        let (this, other) = if role == "read" { ("read-only", "admin") } else { ("admin", "read-only") };
        Confirm {
            title: format!("Reset the {this} key?"),
            body: format!("Every device using the {this} link will be disconnected until you give it the new one. Devices using the {other} link, and this computer, keep working. This can't be undone."),
            yes: "Reset key".into(),
            action: ConfirmAction::ResetKey(role.to_string()),
        }
    }

    pub fn tls(on: bool) -> Confirm {
        let (title, scheme) = if on { ("Turn on HTTPS?", "https://") } else { ("Turn off HTTPS?", "http://") };
        Confirm {
            title: title.into(),
            body: format!("Every other device will need the new links, which start with {scheme}. The keys don't change."),
            yes: if on { "Turn on".into() } else { "Turn off".into() },
            action: ConfirmAction::SetTls(on),
        }
    }

    pub fn remove(s: &Server) -> Confirm {
        Confirm { title: format!("Remove {}?", s.alias), body: "This computer forgets its link and key. You can add it again from its link.".into(), yes: "Remove".into(), action: ConfirmAction::RemoveServer(s.id.clone()) }
    }

    /// Some(true) on yes, Some(false) on Cancel, None while open.
    pub fn show(&self, ctx: &egui::Context) -> Option<bool> {
        let mut out = None;
        egui::Window::new(&self.title).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).default_width(300.0).show(ctx, |ui| {
            ui.add(egui::Label::new(&self.body).wrap());
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    out = Some(false);
                }
                if ui.button(egui::RichText::new(&self.yes).color(egui::Color32::from_rgb(0xF8, 0x71, 0x71))).clicked() {
                    out = Some(true);
                }
            });
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_addresses_are_warned() {
        assert!(is_public("203.0.113.5"));
        assert!(!is_public("192.168.0.99") && !is_public("10.1.2.3") && !is_public("100.101.1.2") && !is_public("office.local"));
        assert!(!is_public("[fd00::1]") && is_public("[2001:db8::1]"));
    }

    #[test]
    fn saving_keeps_an_existing_entry_for_the_same_address() {
        let mut prefs = UiPrefs::default();
        prefs.servers.push(Server { id: "s-1".into(), alias: "Office".into(), url: "http://192.168.0.99:8787".into(), key: "OLD".into(), custom_order: vec!["a".into()], ..Default::default() });
        let d = ServerDialog::add(None);
        let l = Link::parse("http://192.168.0.99:8787/#key=3QZ7K9M2D4X8V1R6T0N5B2C7HF&name=desk").unwrap();
        let s = d.server(&l, "read", &prefs);
        assert_eq!((s.id.as_str(), s.alias.as_str(), s.key.as_str()), ("s-1", "Office", "3QZ7K9M2D4X8V1R6T0N5B2C7HF"));
        assert_eq!(s.custom_order, vec!["a".to_string()]);
    }
}
