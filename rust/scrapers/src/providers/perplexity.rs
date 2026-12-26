//! Perplexity remaining query counts. Port of src/scraper/providers/perplexity.ts.

use crate::base::{info_bucket, strict_number, Bucket, Row, Spec};
use crate::ctx::Ctx;
use crate::http::{parse_retry_after, Error, Request};
use serde_json::Value;

const URL: &str = "https://www.perplexity.ai/rest/rate-limit/all";
const DEFAULT_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const CF: &str = "Perplexity Cloudflare challenge — paste a fresh session cookie or retry later";
const FIELDS: &[(&str, &str, &str)] = &[
    ("remaining_pro", "perplexity-pro", "Pro Search"),
    ("remaining_research", "perplexity-research", "Deep Research"),
    ("remaining_labs", "perplexity-labs", "Labs"),
    ("remaining_agentic_research", "perplexity-agentic", "Agentic Research"),
];

fn placeholder(ctx: &Ctx, reason: &str) -> Vec<Bucket> {
    vec![Spec::new("perplexity-usage", "perplexity", "Perplexity", Some("Query limits"), "metered").unavailable(ctx, reason)]
}

/// `parsePerplexityRateLimits`.
pub fn parse(ctx: &Ctx, payload: &Value) -> Vec<Bucket> {
    if !payload.is_object() {
        return vec![];
    }
    FIELDS
        .iter()
        .filter_map(|(key, id, label)| {
            let n = strict_number(payload.get(*key).unwrap_or(&Value::Null)).filter(|n| *n >= 0.0)?;
            Some(info_bucket(
                ctx,
                &Row {
                    provider: "perplexity".into(),
                    model_id: (*id).into(),
                    display_name: "Perplexity".into(),
                    window_label: (*label).into(),
                    balance_count: Some(n),
                    balance_unit_label: Some("queries".into()),
                    ..Default::default()
                },
            ))
        })
        .collect()
}

pub async fn scrape(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let tok = ctx.var("PERPLEXITY_SESSION_TOKEN").map(str::trim).unwrap_or("").to_string();
    let ck = ctx.var("PERPLEXITY_COOKIE").map(str::trim).unwrap_or("").to_string();
    if tok.is_empty() && ck.is_empty() {
        return Ok(placeholder(ctx, "set PERPLEXITY_SESSION_TOKEN or PERPLEXITY_COOKIE from www.perplexity.ai DevTools"));
    }
    let at = ctx.now_ms();
    let ua = ctx.var("PERPLEXITY_USER_AGENT").map(str::trim).filter(|u| !u.is_empty()).unwrap_or(DEFAULT_UA).to_string();
    let mut req = Request::get(URL).manual();
    req = if !tok.is_empty() { req.header("Authorization", format!("Bearer {tok}")) } else { req.header("Cookie", ck) };
    req = req
        .header("Accept", "application/json")
        .header("Origin", "https://www.perplexity.ai")
        .header("Referer", "https://www.perplexity.ai/")
        .header("X-App-ApiVersion", "2.18")
        .header("X-App-ApiClient", "default")
        .header("User-Agent", ua);
    req.timeout_ms = ctx.http.timeout_ms();
    let res = match ctx.http.fetch(&req).await {
        Ok(r) => r,
        Err(_) => return Ok(placeholder(ctx, "Perplexity rate-limit request failed or timed out")),
    };
    if (300..400).contains(&res.status) {
        return Ok(placeholder(ctx, &format!("Perplexity redirect not followed (HTTP {})", res.status)));
    }
    if res.status == 403 || res.header("cf-mitigated") == Some("challenge") {
        return Ok(placeholder(ctx, CF));
    }
    if res.status == 429 {
        return Ok(placeholder(
            ctx,
            &match parse_retry_after(res.header("retry-after"), at).filter(|s| *s > 0) {
                Some(s) => format!("Perplexity rate limited (HTTP 429) — retry in {s}s"),
                None => "Perplexity rate limited (HTTP 429)".into(),
            },
        ));
    }
    let lower = res.text.to_lowercase();
    if lower.contains("<html") || lower.contains("just a moment") {
        return Ok(placeholder(ctx, CF));
    }
    if res.status == 401 {
        return Ok(placeholder(ctx, "Perplexity session token or cookie rejected (HTTP 401) — re-paste PERPLEXITY_SESSION_TOKEN or PERPLEXITY_COOKIE"));
    }
    if !res.ok() {
        return Ok(placeholder(ctx, &format!("Perplexity rate-limit request failed (HTTP {})", res.status)));
    }
    let Ok(parsed) = llmquota_core::jsparse::parse(&res.text) else {
        return Ok(placeholder(ctx, "Perplexity response was not valid JSON (shape changed)"));
    };
    let rows = parse(ctx, &parsed);
    Ok(if rows.is_empty() { placeholder(ctx, "Perplexity response reported no remaining query counts (all remaining_* fields missing)") } else { rows })
}
