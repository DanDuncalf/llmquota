//! llama.cpp llama-server runtime status. Port of src/scraper/providers/llama-cpp.ts.

use crate::base::{info_bucket, strict_number, Bucket, Row, Spec};
use crate::ctx::Ctx;
use crate::http::{Error, Request};
use llmquota_core::json::number;
use serde_json::{Map, Value};

const BAD_BASE: &str = "LLAMA_CPP_BASE_URL must be a valid http(s) URL without embedded credentials";
const PROPS_BAD: &str = "llama-server /props returned an unexpected response";
const LOADING: &str = "llama-server loading model";

fn unavailable(ctx: &Ctx, reason: &str) -> Vec<Bucket> {
    vec![Spec::new("llama-cpp-runtime", "llama-cpp", "llama.cpp", Some("Runtime status"), "metered").unavailable(ctx, reason)]
}

/// `parseLlamaPromMetrics`.
pub fn parse_metrics(text: &str) -> Map<String, Value> {
    let mut out = Map::new();
    for raw in text.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw).trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.len() < 2 || !tokens[0].starts_with("llamacpp:") || tokens[0].contains('{') || tokens[0].contains('}') {
            continue;
        }
        if let Some(v) = strict_number(&Value::String(tokens[1].into())) {
            out.insert(tokens[0].into(), serde_json::json!(v));
        }
    }
    out
}

/// `buildLlamaRuntimeInfo`.
pub fn runtime_info(ctx: &Ctx, props: &Value, slots: Option<&Vec<Value>>, metrics: Option<&Map<String, Value>>) -> Bucket {
    let empty = Value::Object(Map::new());
    let props = if props.is_object() { props } else { &empty };
    let alias = props.get("model_alias").and_then(Value::as_str).map(str::trim).filter(|a| !a.is_empty()).unwrap_or("model loaded");
    let slot = match slots {
        Some(s) => Some(format!("{}/{} slots busy", s.iter().filter(|x| x.is_object() && x.get("is_processing") == Some(&Value::Bool(true))).count(), s.len())),
        None => strict_number(props.get("total_slots").unwrap_or(&Value::Null)).filter(|t| *t >= 0.0).map(|t| format!("{} total slots", number(t))),
    };
    let gen = props.get("default_generation_settings").filter(|g| g.is_object()).unwrap_or(&empty);
    let ctx_seg = strict_number(gen.get("n_ctx").unwrap_or(&Value::Null)).filter(|n| *n > 0.0).map(|n| format!("n_ctx {}/slot", number(n)));
    let sleep = (props.get("is_sleeping") == Some(&Value::Bool(true))).then(|| "sleeping".to_string());
    let deferred = metrics.and_then(|m| strict_number(m.get("llamacpp:requests_deferred").unwrap_or(&Value::Null))).filter(|d| *d >= 0.0).map(|d| format!("requests_deferred {}", number(d)));
    let notes: Vec<String> = [Some("ready".to_string()), Some(format!("model {alias}")), slot, ctx_seg, sleep, deferred].into_iter().flatten().filter(|s| !s.is_empty()).collect();
    info_bucket(
        ctx,
        &Row {
            provider: "llama-cpp".into(),
            model_id: "llama-cpp-runtime".into(),
            display_name: "llama.cpp".into(),
            window_label: "Runtime status".into(),
            notes: Some(notes.join(" · ")),
            ..Default::default()
        },
    )
}

pub async fn scrape(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let env_base = ctx.var("LLAMA_CPP_BASE_URL").map(str::trim).unwrap_or("");
    let base = if env_base.is_empty() { "http://127.0.0.1:9931" } else { env_base }.trim_end_matches('/').to_string();
    let Ok(u) = reqwest::Url::parse(&base) else { return Ok(unavailable(ctx, BAD_BASE)) };
    if !matches!(u.scheme(), "http" | "https") || !u.username().is_empty() || u.password().is_some_and(|p| !p.is_empty()) || u.query().is_some_and(|q| !q.is_empty()) || u.fragment().is_some_and(|f| !f.is_empty()) {
        return Ok(unavailable(ctx, BAD_BASE));
    }
    let key = [ctx.var("LLAMA_CPP_API_KEY"), ctx.var("LLAMA_API_KEY")].into_iter().flatten().map(str::trim).find(|k| !k.is_empty()).map(str::to_string);
    let fetch = |path: &'static str| {
        let mut req = Request::get(format!("{base}{path}")).manual();
        if path == "/health" {
            req = req.header("Accept", "application/json");
        } else {
            req = req.header("Accept", if path == "/metrics" { "text/plain" } else { "application/json" });
            if let Some(k) = &key {
                req = req.header("Authorization", format!("Bearer {k}"));
            }
        }
        req.timeout_ms = ctx.http.timeout_ms();
        async move { ctx.http.fetch(&req).await }
    };
    let health = match fetch("/health").await {
        Ok(r) => r,
        Err(_) => return Ok(unavailable(ctx, &format!("llama-server unreachable at {base}"))),
    };
    if health.status == 503 {
        return Ok(unavailable(ctx, LOADING));
    }
    if !health.ok() {
        return Ok(unavailable(ctx, &format!("llama-server health check failed (HTTP {})", health.status)));
    }
    let props = match fetch("/props").await {
        Ok(r) => r,
        Err(_) => return Ok(unavailable(ctx, &format!("llama-server unreachable or timed out reading /props at {base}"))),
    };
    match props.status {
        401 | 403 => return Ok(unavailable(ctx, "invalid API key — set LLAMA_CPP_API_KEY")),
        503 => return Ok(unavailable(ctx, LOADING)),
        _ if !props.ok() => return Ok(unavailable(ctx, PROPS_BAD)),
        _ => {}
    }
    let Some(parsed) = llmquota_core::jsparse::parse(&props.text).ok().filter(Value::is_object) else { return Ok(unavailable(ctx, PROPS_BAD)) };
    let mut slots = None;
    if parsed.get("endpoint_slots") != Some(&Value::Bool(false)) {
        if let Ok(r) = fetch("/slots").await {
            if r.status == 200 {
                if let Ok(Value::Array(a)) = llmquota_core::jsparse::parse(&r.text) {
                    slots = Some(a);
                }
            }
        }
    }
    let mut metrics = None;
    if parsed.get("endpoint_metrics") == Some(&Value::Bool(true)) {
        if let Ok(r) = fetch("/metrics").await {
            if r.status == 200 {
                metrics = Some(parse_metrics(&r.text));
            }
        }
    }
    Ok(vec![runtime_info(ctx, &parsed, slots.as_ref(), metrics.as_ref())])
}
