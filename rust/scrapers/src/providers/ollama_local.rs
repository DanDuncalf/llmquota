//! Local Ollama daemon runtime status. Never sends OLLAMA_API_KEY or Authorization.

use crate::base::{info_bucket, strict_number, Bucket, Row, Spec};
use crate::ctx::Ctx;
use crate::http::{Error, Request};
use llmquota_core::json::number;
use llmquota_core::text::to_fixed;
use serde_json::Value;

const DEFAULT_HOST: &str = "http://127.0.0.1:11434";
const DEFAULT_PORT: u16 = 11434;
const BAD_HOST: &str = "OLLAMA_HOST must be a valid http(s) host or URL without embedded credentials, query, or fragment";
const BUSY: &str = "Ollama daemon busy (HTTP 503)";
const GIB: f64 = 1024.0 * 1024.0 * 1024.0;

fn unavailable(ctx: &Ctx, reason: &str) -> Vec<Bucket> {
    vec![Spec::new("ollama-runtime", "ollama", "Ollama", Some("Runtime status"), "metered").unavailable(ctx, reason)]
}

/// Normalize `OLLAMA_HOST` into a base URL without trailing `/`.
/// Bare hosts default to `http://<host>:11434`, bare `host:port` defaults to
/// `http://<host>:<port>`, and wildcard bind hosts (`0.0.0.0`, `[::]`, `::`)
/// are rewritten to `127.0.0.1`.
pub fn normalize_host(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Some(DEFAULT_HOST.to_string());
    }
    let has_scheme = trimmed.contains("://");
    let candidate = if has_scheme {
        trimmed.to_string()
    } else if trimmed == "::" {
        "http://[::]".to_string()
    } else {
        format!("http://{trimmed}")
    };
    let mut u = reqwest::Url::parse(&candidate).ok()?;
    if !matches!(u.scheme(), "http" | "https") {
        return None;
    }
    if !u.username().is_empty() || u.password().is_some() || u.query().is_some() || u.fragment().is_some() {
        return None;
    }
    if u.host_str().is_none() {
        return None;
    }
    if matches!(u.host_str(), Some("0.0.0.0" | "[::]" | "::")) {
        u.set_host(Some("127.0.0.1")).ok()?;
    }
    if !has_scheme && u.port().is_none() {
        u.set_port(Some(DEFAULT_PORT)).ok()?;
    }
    Some(u.as_str().trim_end_matches('/').to_string())
}

fn format_loaded(models: &[Value]) -> (String, f64) {
    let count = models.len();
    if count == 0 {
        return ("0 loaded".to_string(), 0.0);
    }
    let mut names: Vec<String> = Vec::new();
    let mut vram_bytes = 0.0;
    let mut single_ctx: Option<f64> = None;
    for m in models {
        if let Some(name) = m
            .get("name")
            .or_else(|| m.get("model"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            names.push(name.to_string());
        }
        if let Some(v) = m.get("size_vram").and_then(|v| strict_number(v)).filter(|n| *n > 0.0) {
            vram_bytes += v;
        }
        if count == 1 {
            single_ctx = m.get("context_length").and_then(|v| strict_number(v)).filter(|n| *n > 0.0);
        }
    }
    let shown: Vec<String> = names.iter().take(3).cloned().collect();
    let extra = names.len().saturating_sub(3);
    let mut detail = shown.join(", ");
    if extra > 0 {
        if !detail.is_empty() {
            detail.push_str(", ");
        }
        detail.push_str(&format!("+{extra} more"));
    }
    if count == 1 {
        if let Some(ctx_len) = single_ctx {
            if !detail.is_empty() {
                detail.push_str(", ");
            }
            detail.push_str(&format!("ctx {}", number(ctx_len)));
        }
    }
    let summary = if detail.is_empty() {
        format!("{count} loaded")
    } else {
        format!("{count} loaded ({detail})")
    };
    (summary, vram_bytes)
}

/// Build the runtime status `info_bucket` from parsed Ollama endpoints.
pub fn runtime_info(
    ctx: &Ctx,
    version: Option<&Value>,
    ps: &Value,
    tags: Option<&Value>,
    status: Option<&Value>,
) -> Bucket {
    let mut notes: Vec<String> = vec!["ready".to_string()];
    if let Some(ver) = version
        .and_then(|v| v.get("version"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        notes.push(format!("v{ver}"));
    }
    let loaded_models = ps.get("models").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    let (loaded_seg, vram_bytes) = format_loaded(loaded_models);
    notes.push(loaded_seg);
    if vram_bytes > 0.0 {
        notes.push(format!("{} GB VRAM", to_fixed(vram_bytes / GIB, 1)));
    }
    if let Some(installed) = tags.and_then(|t| t.get("models")).and_then(Value::as_array).map(Vec::len) {
        notes.push(format!("{installed} installed"));
    }
    if status
        .and_then(|s| s.get("cloud"))
        .and_then(|c| c.get("disabled"))
        .and_then(Value::as_bool)
        == Some(true)
    {
        notes.push("cloud disabled".to_string());
    }
    info_bucket(
        ctx,
        &Row {
            provider: "ollama".into(),
            model_id: "ollama-runtime".into(),
            display_name: "Ollama".into(),
            window_label: "Runtime status".into(),
            notes: Some(notes.join(" · ")),
            ..Default::default()
        },
    )
}

pub async fn scrape(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let raw_host = ctx.var("OLLAMA_HOST").unwrap_or("");
    let Some(base) = normalize_host(raw_host) else {
        return Ok(unavailable(ctx, BAD_HOST));
    };
    let fetch = |path: &'static str| {
        let mut req = Request::get(format!("{base}{path}")).header("Accept", "application/json").manual();
        req.timeout_ms = ctx.http.timeout_ms();
        async move { ctx.http.fetch(&req).await }
    };
    let ver_res = match fetch("/api/version").await {
        Ok(r) => r,
        Err(_) => return Ok(unavailable(ctx, &format!("Ollama daemon unreachable at {base}"))),
    };
    if ver_res.status == 503 {
        return Ok(unavailable(ctx, BUSY));
    }
    if !ver_res.ok() {
        return Ok(unavailable(ctx, &format!("Ollama version check failed (HTTP {})", ver_res.status)));
    }
    let Some(version) = llmquota_core::jsparse::parse(&ver_res.text).ok().filter(Value::is_object) else {
        return Ok(unavailable(ctx, "Ollama /api/version returned an unexpected response"));
    };
    let ps_res = match fetch("/api/ps").await {
        Ok(r) => r,
        Err(_) => return Ok(unavailable(ctx, &format!("Ollama daemon unreachable or timed out reading /api/ps at {base}"))),
    };
    if ps_res.status == 503 {
        return Ok(unavailable(ctx, BUSY));
    }
    if !ps_res.ok() {
        return Ok(unavailable(ctx, &format!("Ollama /api/ps failed (HTTP {})", ps_res.status)));
    }
    let Some(ps) = llmquota_core::jsparse::parse(&ps_res.text).ok().filter(Value::is_object) else {
        return Ok(unavailable(ctx, "Ollama /api/ps returned an unexpected response"));
    };
    let mut tags = None;
    if let Ok(r) = fetch("/api/tags").await {
        if r.ok() {
            tags = llmquota_core::jsparse::parse(&r.text).ok().filter(Value::is_object);
        }
    }
    let mut status = None;
    if let Ok(r) = fetch("/api/status").await {
        if r.ok() {
            status = llmquota_core::jsparse::parse(&r.text).ok().filter(Value::is_object);
        }
    }
    Ok(vec![runtime_info(ctx, Some(&version), &ps, tags.as_ref(), status.as_ref())])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashMap;
    use std::path::PathBuf;

    fn test_ctx() -> Ctx {
        Ctx::new(HashMap::new(), PathBuf::from("."), PathBuf::from("."))
    }

    #[test]
    fn host_normalization() {
        assert_eq!(normalize_host("").as_deref(), Some("http://127.0.0.1:11434"));
        assert_eq!(normalize_host("   ").as_deref(), Some("http://127.0.0.1:11434"));
        assert_eq!(normalize_host("myhost").as_deref(), Some("http://myhost:11434"));
        assert_eq!(normalize_host("myhost:12345").as_deref(), Some("http://myhost:12345"));
        assert_eq!(normalize_host("0.0.0.0").as_deref(), Some("http://127.0.0.1:11434"));
        assert_eq!(normalize_host("0.0.0.0:11435").as_deref(), Some("http://127.0.0.1:11435"));
        assert_eq!(normalize_host("[::]").as_deref(), Some("http://127.0.0.1:11434"));
        assert_eq!(normalize_host("[::]:11436").as_deref(), Some("http://127.0.0.1:11436"));
        assert_eq!(normalize_host("::").as_deref(), Some("http://127.0.0.1:11434"));
        assert_eq!(normalize_host("http://127.0.0.1:11434/").as_deref(), Some("http://127.0.0.1:11434"));
        assert_eq!(normalize_host("https://ollama.local/").as_deref(), Some("https://ollama.local"));
        assert_eq!(normalize_host("ftp://127.0.0.1:11434"), None);
        assert_eq!(normalize_host("http://user:pass@127.0.0.1:11434"), None);
        assert_eq!(normalize_host("http://127.0.0.1:11434?x=1"), None);
        assert_eq!(normalize_host("http://127.0.0.1:11434#frag"), None);
        assert_eq!(normalize_host("user:pass@localhost:11434"), None);
    }

    #[test]
    fn runtime_info_idle_and_loaded() {
        let ctx = test_ctx();
        let ver = json!({"version": "0.11.4"});
        let idle = runtime_info(&ctx, Some(&ver), &json!({"models": []}), Some(&json!({"models": [{"name": "a"}, {"name": "b"}]})), None);
        assert_eq!(idle["info_only"], json!(true));
        assert!(idle["capacity"].get("balance_count").is_none());
        assert_eq!(idle["notes"], json!("ready · v0.11.4 · 0 loaded · 2 installed"));

        let one = runtime_info(
            &ctx,
            Some(&ver),
            &json!({"models": [{"name": "qwen3:8b", "size_vram": 5_368_709_120_i64, "context_length": 8192}]}),
            None,
            Some(&json!({"cloud": {"disabled": true}})),
        );
        assert_eq!(one["notes"], json!("ready · v0.11.4 · 1 loaded (qwen3:8b, ctx 8192) · 5.0 GB VRAM · cloud disabled"));

        let many = runtime_info(
            &ctx,
            Some(&ver),
            &json!({"models": [
                {"name": "m1", "size_vram": 2_147_483_648_i64},
                {"name": "m2", "size_vram": 2_147_483_648_i64},
                {"name": "m3"},
                {"name": "m4"},
                {"name": "m5"}
            ]}),
            Some(&json!({"models": [1, 2, 3, 4, 5, 6]})),
            None,
        );
        assert_eq!(many["notes"], json!("ready · v0.11.4 · 5 loaded (m1, m2, m3, +2 more) · 4.0 GB VRAM · 6 installed"));
    }
}
