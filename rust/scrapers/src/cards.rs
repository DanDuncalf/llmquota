//! Card → bucket reconciliation and the shared finalize pipeline.
//! Port of src/scraper/cards.ts, collect.ts `finalizeBuckets` and
//! lib/availability.ts `gateBlockedPlanWindows`.

use crate::base::{unavailable_bucket, Bucket, Spec};
use crate::calculator::{enrich, mark_cooled_down};
use crate::ctx::Ctx;
use llmquota_core::cards::LoadedCard;
use llmquota_core::rules::{account_has_headroom, is_metered, is_plan_row, sort_by_routing_priority};
use serde_json::Value;
use std::collections::HashSet;

fn windows(card: &LoadedCard) -> Vec<Value> {
    card.value["windows"].as_array().cloned().unwrap_or_default()
}

fn s(v: &Value, k: &str) -> Option<String> {
    v.get(k).and_then(Value::as_str).map(str::to_string)
}

/// `bucketForWindow`.
pub fn bucket_for_window(ctx: &Ctx, card: &LoadedCard, w: &Value, reason: &str) -> Bucket {
    let label = s(w, "label").unwrap_or_default();
    unavailable_bucket(
        ctx,
        &Spec {
            model_id: s(w, "id").unwrap_or_default(),
            provider: card.id.clone(),
            display_name: format!("{} · {label}", card.label),
            window_label: Some(label),
            tier_type: s(w, "tier").unwrap_or_default(),
            limit_label: s(w, "limit_label"),
            account: None,
        },
        reason,
    )
}

/// `synthesizeUnavailable`.
pub fn synthesize_unavailable(ctx: &Ctx, card: &LoadedCard, reason: &str) -> Vec<Bucket> {
    let ws = windows(card);
    if ws.is_empty() {
        return vec![unavailable_bucket(
            ctx,
            &Spec {
                model_id: format!("{}-plan", card.id),
                provider: card.id.clone(),
                display_name: card.label.clone(),
                window_label: Some(card.label.clone()),
                tier_type: "rolling_window".into(),
                limit_label: s(&card.value, "notes"),
                account: None,
            },
            reason,
        )];
    }
    ws.iter().map(|w| bucket_for_window(ctx, card, w, reason)).collect()
}

/// `reconcileCardWindows`.
pub fn reconcile(ctx: &Ctx, card: &LoadedCard, delivered: Vec<Bucket>) -> Vec<Bucket> {
    let ws = windows(card);
    if ws.is_empty() {
        return delivered;
    }
    let declared: HashSet<String> = ws.iter().filter_map(|w| s(w, "id")).collect();
    let flag = |b: &Value, k: &str| b.get(k) == Some(&Value::Bool(true));
    let id = |b: &Value| s(b, "model_id").unwrap_or_default();
    if delivered.iter().any(|b| flag(b, "unavailable") && !declared.contains(&id(b))) {
        return delivered;
    }
    let seen: HashSet<String> = delivered.iter().map(id).collect();
    let mut out = delivered;
    for w in &ws {
        let wid = s(w, "id").unwrap_or_default();
        if !flag(w, "optional") && !seen.contains(&wid) {
            out.push(bucket_for_window(ctx, card, w, "not reported by provider"));
        }
    }
    out
}

fn account_key(b: &Value) -> String {
    format!("{}\u{0}{}", b["provider"].as_str().unwrap_or(""), b.get("account").and_then(Value::as_str).unwrap_or(""))
}

/// `gateBlockedPlanWindows`.
pub fn gate_blocked_plan_windows<'a>(buckets: Vec<Value>, spec_for: impl Fn(&str) -> Option<&'a Value>) -> Vec<Value> {
    let mut groups: Vec<(String, Vec<&Value>)> = Vec::new();
    for b in &buckets {
        let k = account_key(b);
        match groups.iter_mut().find(|(g, _)| *g == k) {
            Some((_, l)) => l.push(b),
            None => groups.push((k, vec![b])),
        }
    }
    let mut blocked = HashSet::new();
    for (k, rows) in &groups {
        if !rows.iter().any(|b| is_plan_row(b)) {
            continue;
        }
        if !account_has_headroom(spec_for(rows[0]["provider"].as_str().unwrap_or("")), rows) {
            blocked.insert(k.clone());
        }
    }
    if blocked.is_empty() {
        return buckets;
    }
    buckets
        .into_iter()
        .map(|b| {
            let flag = |k: &str| b.get(k) == Some(&Value::Bool(true));
            if flag("unavailable") || flag("info_only") || is_metered(&b) || !blocked.contains(&account_key(&b)) {
                b
            } else {
                mark_cooled_down(b)
            }
        })
        .collect()
}

/// `finalizeBuckets`: enrich → account-headroom gate → routing order.
pub fn finalize<'a>(raw: Vec<Bucket>, spec_for: impl Fn(&str) -> Option<&'a Value>) -> Vec<Value> {
    sort_by_routing_priority(&gate_blocked_plan_windows(raw.into_iter().map(enrich).collect(), spec_for))
}
