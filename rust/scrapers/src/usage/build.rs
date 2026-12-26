//! Per-provider model catalogs + usage rollups for the state file.
//! Port of src/scraper/usage/build.ts.

use super::catalogs::{labels_json, Catalog, Catalogs, MonthlyUsage};
use super::deepseek_platform::PlatformUsage;
use super::local::{model_key, rollup, LocalUsage, ModelRollup, LOG_SOURCE_LABEL};
use crate::providers::claude::truthy;
use llmquota_core::cards::Registry;
use llmquota_core::text::iso;
use serde_json::{json, Map, Value};
use std::collections::HashSet;

pub struct AccountCatalog {
    pub provider: String,
    pub account: String,
    pub catalog: Catalog,
}

pub struct Input<'a> {
    pub catalogs: &'a Catalogs,
    pub rollups: &'a [ModelRollup],
    pub monthly: Option<&'a MonthlyUsage>,
    pub local: &'a LocalUsage,
    pub platform: Option<&'a PlatformUsage>,
    pub account_catalogs: &'a [AccountCatalog],
    pub now: i64,
}

fn usage_source(provider: &str, has_local: bool, has_monthly: bool) -> String {
    if has_monthly {
        format!("{provider} billing API (monthly)")
    } else if has_local {
        format!("local CLI logs ({LOG_SOURCE_LABEL})")
    } else {
        "none".into()
    }
}

fn usage_rows(rolls: &[ModelRollup], keys: &HashSet<String>) -> Value {
    Value::Array(
        rolls
            .iter()
            .map(|r| {
                let mut m = Map::new();
                m.insert("model".into(), json!(r.model));
                m.insert("windows".into(), json!({ "h1": r.h1.to_json(), "h5": r.h5.to_json(), "h24": r.h24.to_json() }));
                if r.last_seen != 0 {
                    m.insert("last_seen".into(), json!(iso(r.last_seen)));
                }
                m.insert("in_catalog".into(), json!(keys.contains(&model_key(&r.model))));
                Value::Object(m)
            })
            .collect(),
    )
}

fn sorted_unique(mut v: Vec<String>) -> Vec<String> {
    v.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    v.dedup();
    v
}

/// `buildProviderModels`.
pub fn build(reg: &Registry, input: &Input) -> Vec<Value> {
    let cards: Vec<_> = reg.cards.iter().filter(|c| c.shown).collect();
    let usage = |c: &llmquota_core::cards::LoadedCard, k: &str| c.value["usage"].get(k).cloned().unwrap_or(Value::Null);
    let mut source_map: Vec<(String, String)> = Vec::new();
    for c in &cards {
        if let Some(l) = usage(c, "logs").as_str().filter(|s| !s.is_empty()) {
            match source_map.iter_mut().find(|(k, _)| k == l) {
                Some(e) => e.1 = c.id.clone(),
                None => source_map.push((l.to_string(), c.id.clone())),
            }
        }
    }
    let platform_card = cards.iter().find(|c| truthy(&usage(c, "platform"))).map(|c| c.id.clone());
    let monthly_cards: HashSet<String> = cards.iter().filter(|c| truthy(&usage(c, "monthly"))).map(|c| c.id.clone()).collect();
    let providers: Vec<String> = cards
        .iter()
        .filter(|c| ["catalog", "logs", "monthly", "platform"].iter().any(|k| truthy(&usage(c, k))))
        .map(|c| c.id.clone())
        .collect();
    let empty = Catalog::empty("unavailable");

    let mut out = Vec::new();
    for provider in &providers {
        let cat = input.catalogs.iter().find(|(k, _)| k == provider).map(|(_, c)| c).unwrap_or(&empty);
        let local_rolls: Vec<ModelRollup> = input.rollups.iter().filter(|r| &r.provider == provider).cloned().collect();
        let has_monthly = monthly_cards.contains(provider);
        let platform_rolls: Vec<ModelRollup> = if platform_card.as_ref() == Some(provider) { input.platform.map(|p| p.rollups.clone()).unwrap_or_default() } else { vec![] };
        let platform_used = !platform_rolls.is_empty();
        let observed = if platform_used { &platform_rolls } else { &local_rolls };
        let keys: HashSet<String> = cat.models.iter().map(|m| model_key(m)).collect();
        let observed_only: Vec<String> = observed.iter().map(|r| r.model.clone()).filter(|m| !keys.contains(&model_key(m))).collect();
        let catalog = sorted_unique(cat.models.iter().cloned().chain(observed_only.iter().cloned()).collect());
        let mut catalog_source = cat.source;
        if (cat.source == "provider_api" || cat.source == "local_config") && !observed_only.is_empty() {
            catalog_source = "mixed";
        }
        let mut notes: Vec<String> = Vec::new();
        if cat.source == "unavailable" {
            if let Some(e) = cat.error.as_ref().filter(|e| !e.is_empty()) {
                notes.push(format!("catalog unavailable ({e})"));
            }
        }
        if cat.source == "observed" {
            notes.push("catalog inferred from local usage (no public model list for this provider)".into());
        }
        if has_monthly && input.monthly.is_none() {
            notes.push("no token data returned by billing API".into());
        }
        if platform_used {
            notes.push("platform usage is a calendar-day bucket (today), not a rolling 24h; 1h/5h unavailable".into());
        }
        if platform_card.as_ref() == Some(provider) {
            if let Some(e) = input.platform.and_then(|p| p.error.as_ref()).filter(|e| !e.is_empty()) {
                notes.push(e.clone());
            }
        }
        let last_activity = if platform_used {
            Some(iso(input.now))
        } else {
            let best = source_map.iter().filter(|(_, p)| p == provider).filter_map(|(s, _)| input.local.source_latest.get(s).copied()).filter(|t| *t > 0).max().unwrap_or(0);
            (best > 0).then(|| iso(best))
        };
        let usage_rows = usage_rows(observed, &keys);
        let monthly = if has_monthly { input.monthly.map(|m| m.to_json()) } else { None };
        let mut note = (!notes.is_empty()).then(|| notes.join(" · "));
        if catalog.is_empty() && observed.is_empty() && note.is_none() && monthly.is_none() {
            note = Some(if input.local.sources_missing.is_empty() {
                "no catalog and no local usage in the last 24h".into()
            } else {
                format!("no catalog and no local usage logs (missing: {})", input.local.sources_missing.join(", "))
            });
        }
        let mut m = Map::new();
        m.insert("provider".into(), json!(provider));
        m.insert("catalog".into(), json!(catalog));
        if let Some(l) = labels_json(&cat.labels) {
            m.insert("catalog_labels".into(), l);
        }
        m.insert("catalog_source".into(), json!(catalog_source));
        m.insert("usage".into(), usage_rows);
        m.insert(
            "usage_source".into(),
            json!(if platform_used { "platform usage API (today)".to_string() } else { usage_source(provider, !local_rolls.is_empty(), has_monthly) }),
        );
        if let Some(l) = last_activity {
            m.insert("last_activity".into(), json!(l));
        }
        if let Some(mo) = monthly {
            m.insert("monthly".into(), mo);
        }
        if let Some(n) = note {
            m.insert("note".into(), json!(n));
        }
        out.push(Value::Object(m));
    }

    for ac in input.account_catalogs {
        let events: Vec<_> = input.local.events.iter().filter(|e| e.provider == ac.provider && e.account.as_deref() == Some(ac.account.as_str())).cloned().collect();
        let rolls = rollup(&events, input.now);
        let keys: HashSet<String> = ac.catalog.models.iter().map(|m| model_key(m)).collect();
        let last = events.iter().map(|e| e.ts).fold(0, i64::max);
        let mut m = Map::new();
        m.insert("provider".into(), json!(ac.provider));
        m.insert("account".into(), json!(ac.account));
        m.insert("catalog".into(), json!(ac.catalog.models));
        if let Some(l) = labels_json(&ac.catalog.labels) {
            m.insert("catalog_labels".into(), l);
        }
        m.insert("catalog_source".into(), json!(ac.catalog.source));
        m.insert("usage".into(), usage_rows(&rolls, &keys));
        m.insert("usage_source".into(), json!(usage_source(&ac.provider, !events.is_empty(), false)));
        if last > 0 {
            m.insert("last_activity".into(), json!(iso(last)));
        }
        out.push(Value::Object(m));
    }
    out
}
