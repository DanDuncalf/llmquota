//! GitHub Copilot premium requests via the `gh` CLI login.
//! Port of src/scraper/providers/copilot.ts.

use crate::base::{js_round, locale_num, plan_window_bucket, reset_seconds_from, round_pct, Bucket, ResetInput, Row, Spec};
use crate::ctx::Ctx;
use crate::http::Error;
use crate::providers::claude::{js_string, truthy};
use llmquota_core::json::number;
use serde_json::Value;
use std::time::Duration;

fn fail(ctx: &Ctx, reason: &str) -> Vec<Bucket> {
    vec![Spec::new("copilot-monthly", "github-copilot", "GitHub Copilot", Some("monthly premium requests"), "periodic_fixed").unavailable(ctx, reason)]
}

fn pick(snaps: &Value) -> Option<Value> {
    match snaps {
        Value::Array(a) => a.iter().find(|s| s.get("quota_id").and_then(Value::as_str) == Some("premium_interactions")).or(a.first()).cloned(),
        Value::Object(m) => m.get("premium_interactions").filter(|v| !v.is_null()).or_else(|| m.get("chat").filter(|v| !v.is_null())).or_else(|| m.values().next()).cloned(),
        _ => None,
    }
    .filter(truthy)
}

pub async fn scrape(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let gh = ctx.var("GH_PATH").unwrap_or("gh").to_string();
    let mut cmd = tokio::process::Command::new(&gh);
    cmd.args(["api", "--hostname", "github.com", "/copilot_internal/user"]).stdin(std::process::Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let out = match tokio::time::timeout(Duration::from_millis(15_000), cmd.output()).await {
        Err(_) => return Ok(fail(ctx, "gh api timed out")),
        Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => return Ok(fail(ctx, "gh CLI not found — install GitHub CLI and run gh auth login")),
        Ok(Err(e)) => return Ok(fail(ctx, &format!("gh api failed — {e}"))),
        Ok(Ok(o)) => o,
    };
    if !out.status.success() || out.stdout.len() > 1024 * 1024 {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let lower = stderr.to_lowercase();
        let reason = if lower.contains("not logged in") || lower.contains("authentication") || lower.contains("oauth") {
            "gh not logged in — run gh auth login".to_string()
        } else if lower.contains("404") || lower.contains("resource not accessible") {
            "no Copilot subscription on this GitHub account".to_string()
        } else {
            format!("gh api failed — {}", stderr.split('\n').last().unwrap_or("unknown error"))
        };
        eprintln!("[copilot] {reason}");
        return Ok(fail(ctx, &reason));
    }
    let Ok(data) = llmquota_core::jsparse::parse(&String::from_utf8_lossy(&out.stdout)) else {
        return Ok(fail(ctx, "gh returned non-JSON (endpoint shape changed?)"));
    };
    let Some(snap) = data.get("quota_snapshots").and_then(pick) else {
        return Ok(fail(ctx, "GitHub returned no Copilot quota snapshot"));
    };
    let unlimited = snap.get("unlimited") == Some(&Value::Bool(true));
    let capped = snap.get("has_quota") != Some(&Value::Bool(false)) && !unlimited;
    let remaining = if capped { snap.get("percent_remaining").and_then(Value::as_f64) } else { None };
    let used = remaining.map(|r| round_pct((100.0 - r).clamp(0.0, 100.0))).unwrap_or(0.0);
    let epoch = snap.get("quota_reset_at").and_then(Value::as_f64).filter(|s| *s > 0.0 && *s < 1e12);
    let iso_reset = data.get("quota_reset_date_utc").and_then(Value::as_str);
    let (secs, at) = reset_seconds_from(ctx.now_ms(), ResetInput { iso: iso_reset, epoch_sec: epoch, default: Some(0.0), ..Default::default() });
    let ent = snap.get("entitlement").and_then(Value::as_f64).filter(|e| *e > 0.0);
    let mut notes = String::new();
    if let Some(p) = data.get("copilot_plan").filter(|p| truthy(p)) {
        notes.push_str(&format!("plan: {} · ", js_string(p)));
    }
    notes.push_str(&if !capped {
        "no monthly premium cap (token-based billing)".to_string()
    } else if let Some(r) = remaining {
        format!("{}% of the monthly allowance left", number(round_pct(r)))
    } else {
        "remaining percentage not reported".into()
    });
    if let Some(c) = snap.get("credits_used").and_then(Value::as_f64).filter(|c| *c > 0.0) {
        notes.push_str(&format!(" · {} premium requests used", number(js_round(c))));
    }
    if let Some(o) = snap.get("overage_count").filter(|o| truthy(o)) {
        notes.push_str(&format!(" · {} overage requests", js_string(o)));
    }
    Ok(vec![plan_window_bucket(
        ctx,
        &Row {
            provider: "github-copilot".into(),
            model_id: "copilot-monthly".into(),
            display_name: "GitHub Copilot · Premium requests".into(),
            window_label: "monthly premium requests".into(),
            tier_type: "periodic_fixed".into(),
            used_pct: used,
            limit_window_hours: Some(24.0 * 30.0),
            reset_in_seconds: secs,
            resets_at: at.filter(|a| !a.is_empty()),
            limit_label: Some(match ent {
                Some(e) => format!("{} premium requests / month", locale_num(e)),
                None => "premium requests / month".into(),
            }),
            notes: Some(notes),
            ..Default::default()
        },
    )])
}
