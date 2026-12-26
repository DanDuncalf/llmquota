//! DeepSeek platform usage (today, per model). Port of
//! src/scraper/usage/deepseek-platform.ts.

use super::local::{ModelRollup, Tally};
use crate::base::strict_number;
use crate::ctx::Ctx;
use crate::http::Request;
use serde_json::Value;

pub struct PlatformUsage {
    pub rollups: Vec<ModelRollup>,
    pub today: String,
    pub error: Option<String>,
}

fn tally_for(items: &[Value]) -> Tally {
    let (mut hit, mut miss, mut prompt, mut output, mut requests) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for it in items {
        let amount = strict_number(it.get("amount").unwrap_or(&Value::Null)).unwrap_or(0.0);
        match it.get("type").and_then(Value::as_str) {
            Some("PROMPT_CACHE_HIT_TOKEN") => hit += amount,
            Some("PROMPT_CACHE_MISS_TOKEN") => miss += amount,
            Some("PROMPT_TOKEN") => prompt += amount,
            Some("RESPONSE_TOKEN") => output += amount,
            Some("REQUEST") => requests += amount,
            _ => {}
        }
    }
    let input = if miss > 0.0 || hit > 0.0 { miss } else { prompt };
    Tally { input, output, cache_read: hit, cache_write: 0.0, total: input + hit + output, requests }
}

/// `fetchDeepSeekPlatformUsage`. None when DEEPSEEK_PLATFORM_TOKEN is unset.
pub async fn fetch(ctx: &Ctx) -> Option<PlatformUsage> {
    let token = ctx.var("DEEPSEEK_PLATFORM_TOKEN").map(str::trim).filter(|t| !t.is_empty())?.to_string();
    let now = ctx.now_ms();
    let local = jiff::Timestamp::from_millisecond(now).ok()?.to_zoned(jiff::tz::TimeZone::system());
    let today = local.strftime("%Y-%m-%d").to_string();
    let url = format!("https://platform.deepseek.com/api/v0/usage/amount?month={}&year={}", local.month(), local.year());
    let req = Request::get(&url).header("Authorization", format!("Bearer {token}")).header("Accept", "application/json").header("x-client-platform", "web");
    let payload = match ctx.http.json(req).await {
        Ok(p) => p,
        Err(e) => return Some(PlatformUsage { rollups: vec![], today, error: Some(format!("DeepSeek platform usage unavailable — {}", e.message)) }),
    };
    let nn = |v: &Value| v.as_f64().filter(|_| !v.is_null());
    let code = payload.get("code").and_then(nn).unwrap_or(0.0);
    let biz = payload["data"].get("biz_code").and_then(nn).unwrap_or(0.0);
    let fmt = |f: f64| crate::base::num(f).to_string();
    if code != 0.0 {
        let msg = payload.get("msg").and_then(Value::as_str).filter(|m| !m.is_empty()).map(str::to_string).unwrap_or_else(|| format!("platform code {}", fmt(code)));
        return Some(PlatformUsage { rollups: vec![], today, error: Some(format!("DeepSeek platform usage: {msg}")) });
    }
    if biz != 0.0 {
        let msg = payload["data"].get("biz_msg").and_then(Value::as_str).filter(|m| !m.is_empty()).map(str::to_string).unwrap_or_else(|| format!("biz_code {}", fmt(biz)));
        let err = if biz == 40002.0 || biz == 40003.0 { "DeepSeek platform token expired — re-import it from platform.deepseek.com".to_string() } else { format!("DeepSeek platform usage: {msg}") };
        return Some(PlatformUsage { rollups: vec![], today, error: Some(err) });
    }
    let days = payload["data"]["biz_data"]["days"].as_array().cloned().unwrap_or_default();
    let Some(day) = days.iter().find(|d| d.get("date").and_then(Value::as_str) == Some(today.as_str())) else {
        return Some(PlatformUsage { rollups: vec![], today, error: None });
    };
    let mut rollups = Vec::new();
    for entry in day["data"].as_array().into_iter().flatten() {
        let Some(model) = entry.get("model").and_then(Value::as_str).filter(|m| !m.is_empty()) else { continue };
        let t = tally_for(entry["usage"].as_array().map(Vec::as_slice).unwrap_or(&[]));
        if t.total <= 0.0 {
            continue;
        }
        rollups.push(ModelRollup { provider: "deepseek".into(), model: model.into(), h24: t, last_seen: now, ..Default::default() });
    }
    rollups.sort_by(|a, b| b.h24.total.partial_cmp(&a.h24.total).unwrap_or(std::cmp::Ordering::Equal));
    Some(PlatformUsage { rollups, today, error: None })
}
