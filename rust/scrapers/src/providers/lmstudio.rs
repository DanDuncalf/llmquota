//! LM Studio local server runtime status.

use crate::base::{info_bucket, strict_number, Bucket, Row, Spec};
use crate::ctx::Ctx;
use crate::http::{Error, Request};
use llmquota_core::json::number;
use llmquota_core::text::to_fixed;
use serde_json::Value;

const DEFAULT_BASE: &str = "http://127.0.0.1:1234";
const BAD_BASE: &str = "LMSTUDIO_BASE_URL must be a valid http(s) URL without embedded credentials, query, or fragment";
const GIB: f64 = 1024.0 * 1024.0 * 1024.0;

fn unavailable(ctx: &Ctx, reason: &str) -> Vec<Bucket> {
    vec![Spec::new("lmstudio-runtime", "lmstudio", "LM Studio", Some("Runtime status"), "metered").unavailable(ctx, reason)]
}

#[derive(Debug, Default, PartialEq)]
pub struct ParsedModels {
    pub installed: usize,
    pub loaded: usize,
    pub loaded_names: Vec<String>,
    pub single_ctx: Option<f64>,
    pub loaded_bytes: f64,
    /// True for OpenAI-compat `/v1/models` which does not distinguish loaded vs installed.
    pub available_only: bool,
}

fn validate_base(raw: &str) -> Option<String> {
    let base = if raw.trim().is_empty() { DEFAULT_BASE } else { raw.trim() }.trim_end_matches('/');
    let u = reqwest::Url::parse(base).ok()?;
    if !matches!(u.scheme(), "http" | "https") {
        return None;
    }
    if !u.username().is_empty() || u.password().is_some() || u.query().is_some() || u.fragment().is_some() {
        return None;
    }
    Some(base.to_string())
}

/// Extract optional quantization label whether represented as a string or object.
#[allow(dead_code)]
fn quant_name(v: Option<&Value>) -> Option<&str> {
    match v {
        Some(Value::String(s)) => Some(s.trim()).filter(|t| !t.is_empty()),
        Some(Value::Object(o)) => o.get("name").and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty()),
        _ => None,
    }
}

/// Parse LM Studio `/api/v1/models` (`{"models":[...]}`).
pub fn parse_v1(data: &Value) -> Option<ParsedModels> {
    let models = data.get("models")?.as_array()?;
    let mut out = ParsedModels { installed: models.len(), ..Default::default() };
    for m in models {
        let _ = quant_name(m.get("quantization"));
        let name = m
            .get("display_name")
            .or_else(|| m.get("key"))
            .or_else(|| m.get("id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("model");
        let instances = m.get("loaded_instances").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
        if !instances.is_empty() {
            if let Some(sz) = m.get("size_bytes").and_then(|v| strict_number(v)).filter(|n| *n > 0.0) {
                out.loaded_bytes += sz;
            }
            for inst in instances {
                out.loaded += 1;
                out.loaded_names.push(name.to_string());
                if out.loaded == 1 {
                    out.single_ctx = inst
                        .get("config")
                        .and_then(|c| c.get("context_length"))
                        .and_then(|v| strict_number(v))
                        .filter(|n| *n > 0.0);
                } else {
                    out.single_ctx = None;
                }
            }
        }
    }
    Some(out)
}

/// Parse LM Studio `/api/v0/models` (`{"data":[...]}`).
pub fn parse_v0(data: &Value) -> Option<ParsedModels> {
    let items = data.get("data")?.as_array()?;
    let mut out = ParsedModels { installed: items.len(), ..Default::default() };
    for m in items {
        let _ = quant_name(m.get("quantization"));
        if m.get("state").and_then(Value::as_str) != Some("loaded") {
            continue;
        }
        let name = m
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("model");
        out.loaded += 1;
        out.loaded_names.push(name.to_string());
        if let Some(sz) = m.get("size_bytes").and_then(|v| strict_number(v)).filter(|n| *n > 0.0) {
            out.loaded_bytes += sz;
        }
        if out.loaded == 1 {
            out.single_ctx = m
                .get("loaded_context_length")
                .and_then(|v| strict_number(v))
                .filter(|n| *n > 0.0);
        } else {
            out.single_ctx = None;
        }
    }
    Some(out)
}

/// Parse OpenAI-compatible `/v1/models` (`{"data":[{id}]}`).
pub fn parse_openai(data: &Value) -> Option<ParsedModels> {
    let items = data.get("data")?.as_array()?;
    Some(ParsedModels { installed: items.len(), available_only: true, ..Default::default() })
}

pub fn runtime_info(ctx: &Ctx, parsed: &ParsedModels) -> Bucket {
    let mut notes: Vec<String> = vec!["ready".to_string()];
    if parsed.available_only {
        notes.push(format!("{} available", parsed.installed));
    } else {
        if parsed.loaded == 0 {
            notes.push("0 loaded".to_string());
        } else {
            let shown: Vec<String> = parsed.loaded_names.iter().take(3).cloned().collect();
            let extra = parsed.loaded_names.len().saturating_sub(3);
            let mut detail = shown.join(", ");
            if extra > 0 {
                detail.push_str(&format!(", +{extra} more"));
            }
            if parsed.loaded == 1 {
                if let Some(ctx_len) = parsed.single_ctx {
                    detail.push_str(&format!(", ctx {}", number(ctx_len)));
                }
            }
            notes.push(format!("{} loaded ({detail})", parsed.loaded));
        }
        if parsed.loaded_bytes > 0.0 {
            notes.push(format!("{} GB", to_fixed(parsed.loaded_bytes / GIB, 1)));
        }
        notes.push(format!("{} installed", parsed.installed));
    }
    info_bucket(
        ctx,
        &Row {
            provider: "lmstudio".into(),
            model_id: "lmstudio-runtime".into(),
            display_name: "LM Studio".into(),
            window_label: "Runtime status".into(),
            notes: Some(notes.join(" · ")),
            ..Default::default()
        },
    )
}

pub async fn scrape(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let raw_base = [ctx.var("LMSTUDIO_BASE_URL"), ctx.var("LM_STUDIO_BASE_URL")]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|s| !s.is_empty())
        .unwrap_or("");
    let Some(base) = validate_base(raw_base) else {
        return Ok(unavailable(ctx, BAD_BASE));
    };
    let token = [ctx.var("LMSTUDIO_API_KEY"), ctx.var("LM_API_TOKEN")]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|k| !k.is_empty())
        .map(str::to_string);

    let fetch = |path: &'static str| {
        let mut req = Request::get(format!("{base}{path}")).header("Accept", "application/json").manual();
        if let Some(tok) = &token {
            req = req.header("Authorization", format!("Bearer {tok}"));
        }
        req.timeout_ms = ctx.http.timeout_ms();
        async move { ctx.http.fetch(&req).await }
    };

    let endpoints: [(&'static str, fn(&Value) -> Option<ParsedModels>); 3] = [
        ("/api/v1/models", parse_v1),
        ("/api/v0/models", parse_v0),
        ("/v1/models", parse_openai),
    ];

    for (path, parser) in endpoints {
        let res = match fetch(path).await {
            Ok(r) => r,
            Err(_) => return Ok(unavailable(ctx, &format!("LM Studio unreachable at {base}"))),
        };
        if res.status == 404 {
            continue;
        }
        if matches!(res.status, 401 | 403) {
            return Ok(unavailable(
                ctx,
                &format!("LM Studio authentication failed (HTTP {}) — set LMSTUDIO_API_KEY (or LM_API_TOKEN)", res.status),
            ));
        }
        if !res.ok() {
            return Ok(unavailable(ctx, &format!("LM Studio request failed (HTTP {})", res.status)));
        }
        let Some(data) = llmquota_core::jsparse::parse(&res.text).ok().filter(Value::is_object) else {
            return Ok(unavailable(ctx, "LM Studio returned an unexpected response"));
        };
        let Some(parsed) = parser(&data) else {
            return Ok(unavailable(ctx, "LM Studio returned an unexpected response"));
        };
        return Ok(vec![runtime_info(ctx, &parsed)]);
    }
    Ok(unavailable(ctx, "LM Studio models endpoint not found (HTTP 404)"))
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
    fn parse_v1_object_quant_and_multi_instance() {
        let ctx = test_ctx();
        let data = json!({
            "models": [
                {
                    "key": "qwen2.5-7b",
                    "display_name": "Qwen 2.5 7B",
                    "quantization": {"name": "Q4_K_M", "bits": 4},
                    "size_bytes": 4_294_967_296_i64,
                    "loaded_instances": [
                        {"id": "inst-1", "config": {"context_length": 8192}},
                        {"id": "inst-2", "config": {"context_length": 4096}}
                    ]
                },
                {
                    "key": "llama-3.2-3b",
                    "quantization": null,
                    "size_bytes": 2_000_000_000_i64,
                    "loaded_instances": []
                }
            ]
        });
        let p = parse_v1(&data).unwrap();
        assert_eq!(p.installed, 2);
        assert_eq!(p.loaded, 2);
        assert_eq!(p.single_ctx, None);
        assert_eq!(p.loaded_bytes, 4_294_967_296.0);
        let b = runtime_info(&ctx, &p);
        assert_eq!(b["notes"], json!("ready · 2 loaded (Qwen 2.5 7B, Qwen 2.5 7B) · 4.0 GB · 2 installed"));
    }

    #[test]
    fn parse_v0_string_quant_and_single_loaded() {
        let ctx = test_ctx();
        let data = json!({
            "data": [
                {
                    "id": "mistral-7b-instruct",
                    "quantization": "Q4_K_M",
                    "state": "loaded",
                    "loaded_context_length": 8192,
                    "max_context_length": 32768
                },
                {
                    "id": "phi-4",
                    "quantization": "Q8_0",
                    "state": "not-loaded",
                    "max_context_length": 16384
                }
            ]
        });
        let p = parse_v0(&data).unwrap();
        assert_eq!(p.installed, 2);
        assert_eq!(p.loaded, 1);
        assert_eq!(p.single_ctx, Some(8192.0));
        let b = runtime_info(&ctx, &p);
        assert_eq!(b["notes"], json!("ready · 1 loaded (mistral-7b-instruct, ctx 8192) · 2 installed"));
    }

    #[test]
    fn parse_v1_zero_loaded_and_openai_fallback() {
        let ctx = test_ctx();
        let idle = parse_v1(&json!({"models": [{"key": "a", "loaded_instances": []}]})).unwrap();
        assert_eq!(idle.loaded, 0);
        assert_eq!(idle.installed, 1);
        assert_eq!(runtime_info(&ctx, &idle)["notes"], json!("ready · 0 loaded · 1 installed"));

        let oai = parse_openai(&json!({"data": [{"id": "a"}, {"id": "b"}, {"id": "c"}]})).unwrap();
        assert!(oai.available_only);
        assert_eq!(oai.installed, 3);
        assert_eq!(runtime_info(&ctx, &oai)["notes"], json!("ready · 3 available"));
    }
}
