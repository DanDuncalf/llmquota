//! Read-only API handlers. Port of the GET routes in src/server/index.ts.

use crate::express::{self, Resp};
use crate::App;
use hyper::HeaderMap;
use llmquota_core::{cards, clock, json, settings, state};
use serde_json::{json, Value};

/// `loadOrCreateApiToken()` (src/server/auth.ts).
pub fn load_or_create_token(data: &std::path::Path) -> String {
    let path = data.join("api-token");
    if let Ok(existing) = std::fs::read_to_string(&path) {
        let t = existing.trim();
        if !t.is_empty() {
            return t.to_string();
        }
    }
    // 24 bytes from the OS random source, as crypto.randomBytes(24) in TS.
    let token = llmquota_core::encoding::base64url_encode(&llmquota_core::encoding::random_bytes(24));
    let _ = std::fs::create_dir_all(data);
    let _ = std::fs::write(&path, format!("{token}\n"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    token
}

impl App {
    pub(crate) fn registry(&self) -> cards::Registry {
        cards::load_registry(&self.cfg.root, &self.cfg.data)
    }

    pub(crate) fn read_state(&self) -> Option<Value> {
        state::read_state(&self.cfg.data.join("state.json"))
    }

    /// `pulseSettingsView(state)`: card ids, then pulse providers, then bucket providers.
    pub(crate) fn pulse_settings_view(&self, st: Option<&Value>) -> Value {
        let reg = self.registry();
        let mut ids: Vec<String> = reg.cards.iter().map(|c| c.id.clone()).collect();
        let mut add = |p: &Value| {
            let p = p.as_str().unwrap_or("").to_string();
            if !ids.contains(&p) {
                ids.push(p);
            }
        };
        if let Some(st) = st {
            for p in st["usage_pulse"]["providers"].as_array().into_iter().flatten() {
                add(&p["provider"]);
            }
            for b in st["buckets"].as_array().into_iter().flatten() {
                add(&b["provider"]);
            }
        }
        settings::view(&settings::load(&self.cfg.data), st, &ids, clock::now_ms())
    }

    pub(crate) fn settings_get(&self, h: &HeaderMap) -> Resp {
        let st = self.read_state();
        express::json(h, 200, json::stringify(&self.pulse_settings_view(st.as_ref())))
    }

    pub(crate) fn session(&self, h: &HeaderMap) -> Resp {
        express::json(h, 200, json::stringify(&json!({ "token": self.token })))
    }

    pub(crate) fn health(&self, h: &HeaderMap) -> Resp {
        let st = self.read_state();
        let reg = self.registry();
        let empty = vec![];
        let buckets = st.as_ref().and_then(|s| s["buckets"].as_array()).unwrap_or(&empty);
        let mut bucket_providers: Vec<String> = Vec::new();
        for b in buckets {
            let p = b["provider"].as_str().unwrap_or("").to_string();
            if !bucket_providers.contains(&p) {
                bucket_providers.push(p);
            }
        }
        let model_count: usize = st
            .as_ref()
            .and_then(|s| s["provider_models"].as_array())
            .map(|pm| pm.iter().map(|m| m["usage"].as_array().map_or(0, |u| u.len())).sum())
            .unwrap_or(0);
        let mut body = json!({
            "ok": true,
            "state_present": st.is_some(),
            "state_generated_at": st.as_ref().map(|s| s["generated_at"].clone()).unwrap_or(Value::Null),
            "bucket_count": buckets.len(),
            "provider_count": bucket_providers.len(),
            "model_count": model_count,
            "card_count": reg.cards.len(),
            "card_errors": reg.errors_json(),
            "orphan_providers": bucket_providers.iter().filter(|p| reg.find(p).is_none()).collect::<Vec<_>>(),
            "cards_without_data": reg.cards.iter().filter(|c| c.shown && !bucket_providers.contains(&c.id)).map(|c| c.id.clone()).collect::<Vec<_>>(),
            "cards_hidden": reg.cards.iter().filter(|c| !c.shown).count(),
            "card_dirs": reg.dirs_json(),
        });
        // Present only during the daemon's graceful-shutdown grace window, so
        // open browser tabs know to stop retrying and show the stopped notice.
        if self.cfg.data.join("shutdown-notice").exists() {
            body["shutting_down"] = Value::Bool(true);
        }
        express::json(h, 200, json::stringify(&body))
    }

    pub(crate) fn cards(&self, h: &HeaderMap) -> Resp {
        let reg = self.registry();
        let body = json!({
            "cards": cards_with_data(&reg),
            "errors": reg.errors_json(),
            "dirs": reg.dirs_json(),
            "writable_dir": reg.dirs.last().map(|d| cards::path_str(d)),
        });
        express::json(h, 200, json::stringify(&body))
    }

    /// `GET /api/discover`: read-only local provider detection (owner-only).
    /// Returns only presence/reason strings — never key values, emails, or paths.
    pub(crate) fn discover_get(&self, h: &HeaderMap) -> Resp {
        let mut env = llmquota_core::env::load(&self.cfg.root);
        let data_env = self.cfg.data.join(".env");
        if data_env != self.cfg.root.join(".env") {
            if let Ok(text) = std::fs::read_to_string(&data_env) {
                llmquota_core::env::merge(&mut env, &text);
            }
        }
        let home = llmquota_scrapers::ctx::home_from(&env);
        let st = self.read_state();
        let reg = self.registry();
        let report = llmquota_scrapers::discover::discover(&env, &home, &self.cfg.data, st.as_ref(), true);
        let detected: Vec<Value> = report
            .detected
            .into_iter()
            .filter_map(|d| {
                let card = reg.find(&d.id)?;
                Some(json!({
                    "id": d.id,
                    "confidence": d.confidence,
                    "reason": d.reason,
                    "has_scraper": llmquota_scrapers::providers::data_method(&d.id).is_some(),
                    "shown": card.shown,
                }))
            })
            .collect();
        let body = json!({
            "ok": true,
            "needs_onboarding": report.needs_onboarding,
            "detected": detected,
        });
        express::json(h, 200, json::stringify(&body))
    }
}

/// The cards, each with `data_method`: how its scraper gets the numbers
/// ("API key", "Claude Code sign-in", ...), or null for a template card.
fn cards_with_data(reg: &llmquota_core::cards::Registry) -> serde_json::Value {
    let mut cards = reg.cards_json();
    if let Some(list) = cards.as_array_mut() {
        for c in list {
            let method = c["id"].as_str().and_then(llmquota_scrapers::providers::data_method);
            if let Some(o) = c.as_object_mut() {
                o.insert("data_method".into(), method.map_or(serde_json::Value::Null, |m| serde_json::Value::String(m.into())));
            }
        }
    }
    cards
}

/// `qs`-style query values for one key (percent-decoded, `+` as space).
pub fn query_values(url: &str, key: &str) -> Vec<String> {
    let Some((_, q)) = url.split_once('?') else { return vec![] };
    q.split('&')
        .filter_map(|pair| {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            (decode_component(k) == key).then(|| decode_component(v))
        })
        .collect()
}

fn decode_component(s: &str) -> String {
    let s = s.replace('+', " ");
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        if let (b'%', Some(byte)) = (b[i], hex) {
            out.push(byte);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

impl App {
    /// `buildResponse(state, providerFilter)`.
    pub(crate) fn quota_state_json(&self, st: &Value, filter: Option<&str>) -> Value {
        use llmquota_core::rules;
        let reg = self.registry();
        let sum = rules::summarize(st, &reg);
        let alert_settings = settings::load(&self.cfg.data).0["alerts"].clone();
        let all: Vec<Value> = st["buckets"].as_array().cloned().unwrap_or_default();
        let alerts = rules::active_alerts(&all, &alert_settings, &sum.unavailable_providers, &reg);
        let out_state = match filter {
            None => st.clone(),
            Some(p) => {
                let mut o = st.as_object().cloned().unwrap_or_default();
                let keep = |v: &Value| -> Value {
                    Value::Array(v.as_array().into_iter().flatten().filter(|x| x["provider"] == p).cloned().collect())
                };
                o.insert("buckets".into(), keep(&st["buckets"]));
                if let Some(pm) = st.get("provider_models") {
                    o.insert("provider_models".into(), keep(pm));
                }
                if let Some(up) = st.get("usage_pulse") {
                    let mut u = up.as_object().cloned().unwrap_or_default();
                    u.insert("providers".into(), keep(&up["providers"]));
                    o.insert("usage_pulse".into(), Value::Object(u));
                }
                Value::Object(o)
            }
        };
        let mut summary = serde_json::Map::new();
        summary.insert("total_buckets".into(), json!(sum.visible.len()));
        summary.insert("total_providers".into(), json!(sum.providers.len()));
        summary.insert("providers".into(), json!(sum.providers));
        summary.insert("available".into(), sum.available);
        summary.insert("backup".into(), sum.backup);
        summary.insert("critical".into(), sum.critical);
        summary.insert("high".into(), sum.high);
        summary.insert("exhausted".into(), sum.exhausted);
        summary.insert("unavailable".into(), sum.unavailable);
        summary.insert("metered".into(), sum.metered);
        summary.insert("metered_fallback".into(), json!(sum.metered_fallback));
        if let Some(top) = sum.top {
            summary.insert("top_recommendation".into(), top);
        }
        json!({
            "state": out_state,
            "cards": cards_with_data(&reg),
            "card_errors": reg.errors_json(),
            "pulse_settings": self.pulse_settings_view(Some(st)),
            "alerts": alerts,
            "summary": Value::Object(summary),
        })
    }

    pub(crate) fn quota_state(&self, url: &str, h: &HeaderMap) -> Option<Resp> {
        let Some(st) = self.read_state() else {
            return Some(express::json(
                h,
                503,
                json::stringify(&json!({"error": "state_unavailable", "message": "state.json not found or invalid — is the scraper running?"})),
            ));
        };
        if crate::wants_text(url, h) {
            return Some(self.quota_state_text(&st, url, h));
        }
        let provider = query_values(url, "provider");
        let filter = (provider.len() == 1 && !provider[0].is_empty()).then(|| provider[0].as_str());
        Some(express::json(h, 200, json::stringify(&self.quota_state_json(&st, filter))))
    }
}

impl App {
    fn text_report(&self, st: &Value, url: &str, h: &HeaderMap) -> Resp {
        let color = matches!(query_values(url, "color").join(",").to_lowercase().as_str(), "1" | "true" | "yes");
        let body = llmquota_core::text::render(st, &self.registry(), color, clock::now_ms());
        express::send(h, 200, "text/plain; charset=utf-8", body.into_bytes())
    }

    /// `textHandler` for `/api/summary`.
    pub(crate) fn summary(&self, url: &str, h: &HeaderMap) -> Resp {
        match self.read_state() {
            None => express::send(h, 503, "text/plain; charset=utf-8", "state.json not found or invalid — is the scraper running?\n".as_bytes().to_vec()),
            Some(st) => self.text_report(&st, url, h),
        }
    }

    pub(crate) fn quota_state_text(&self, st: &Value, url: &str, h: &HeaderMap) -> Resp {
        self.text_report(st, url, h)
    }
}
