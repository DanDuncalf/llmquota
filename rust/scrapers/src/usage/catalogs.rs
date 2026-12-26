//! Provider model catalogs and DeepInfra monthly token usage.
//! Port of src/scraper/usage/catalogs.ts.

use crate::credentials::read_json;
use crate::ctx::Ctx;
use crate::http::Request;
use crate::providers::claude;
use llmquota_core::cards::Registry;
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct Catalog {
    pub models: Vec<String>,
    /// provider_api | local_config | observed | unavailable
    pub source: &'static str,
    /// id → label, in insertion order.
    pub labels: Option<Vec<(String, String)>>,
    pub error: Option<String>,
}

impl Catalog {
    pub fn empty(source: &'static str) -> Catalog {
        Catalog { models: vec![], source, labels: None, error: None }
    }
    fn unavailable(err: impl Into<String>) -> Catalog {
        Catalog { error: Some(err.into()), ..Catalog::empty("unavailable") }
    }
}

/// Card id → catalog, in insertion order (JS object key order).
pub type Catalogs = Vec<(String, Catalog)>;

fn by_id(row: &Value) -> Option<String> {
    row.get("id").and_then(Value::as_str).map(str::to_string)
}
fn by_display_name(row: &Value) -> Option<String> {
    row.get("display_name").and_then(Value::as_str).map(str::to_string)
}

fn sorted_unique(mut v: Vec<String>) -> Vec<String> {
    // [...new Set(x)].sort(): UTF-16 code unit order.
    v.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    v.dedup();
    v
}

async fn list_models(ctx: &Ctx, url: &str, headers: &[(&str, String)], label: bool) -> Catalog {
    let mut req = Request::get(url);
    for (k, v) in headers {
        req = req.header(k, v.clone());
    }
    match ctx.http.json(req).await {
        Ok(data) => {
            let rows = data.get("data").and_then(Value::as_array).cloned().unwrap_or_default();
            let models: Vec<String> = rows.iter().filter_map(by_id).filter(|m| !m.is_empty()).collect();
            let mut labels: Vec<(String, String)> = Vec::new();
            if label {
                for row in &rows {
                    if let (Some(id), Some(l)) = (by_id(&row).filter(|s| !s.is_empty()), by_display_name(&row).filter(|s| !s.is_empty())) {
                        if l != id {
                            match labels.iter_mut().find(|(k, _)| *k == id) {
                                Some(e) => e.1 = l,
                                None => labels.push((id, l)),
                            }
                        }
                    }
                }
            }
            Catalog { models: sorted_unique(models), source: "provider_api", labels: (!labels.is_empty()).then_some(labels), error: None }
        }
        Err(e) => Catalog::unavailable(e.message),
    }
}

async fn keyed(ctx: &Ctx, var: &str, url: &str, label: bool) -> Catalog {
    match ctx.var_set(var) {
        Some(k) => list_models(ctx, url, &[("Authorization", format!("Bearer {k}"))], label).await,
        None => Catalog::unavailable(format!("no {var}")),
    }
}

async fn anthropic(ctx: &Ctx) -> Catalog {
    let token = match claude::get_oauth_token(ctx, false).await {
        Ok(Some(t)) if !t.is_empty() => t,
        _ => return Catalog::empty("observed"),
    };
    let r = list_models(
        ctx,
        "https://api.anthropic.com/v1/models?limit=100",
        &[("Authorization", format!("Bearer {token}")), ("anthropic-beta", "oauth-2025-04-20".into()), ("anthropic-version", "2023-06-01".into())],
        true,
    )
    .await;
    if r.source == "provider_api" { r } else { Catalog::empty("observed") }
}

fn codex(ctx: &Ctx) -> Catalog {
    let path = ctx.path_env("CODEX_MODELS_CACHE_PATH", ctx.home.join(".codex").join("models_cache.json"));
    let Some(raw) = read_json(&path) else { return Catalog::empty("observed") };
    let rows: Vec<&Value> = raw
        .get("models")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|m| m.get("slug").is_some_and(Value::is_string) && matches!(m.get("visibility"), None | Some(Value::String(_))) && m.get("visibility").is_none_or(|v| v == "list"))
        .collect();
    let models = sorted_unique(rows.iter().filter_map(|m| m["slug"].as_str().map(str::to_string)).collect());
    if models.is_empty() {
        return Catalog::empty("observed");
    }
    let mut labels: Vec<(String, String)> = Vec::new();
    for m in rows {
        let slug = m["slug"].as_str().unwrap_or("").to_string();
        if let Some(d) = m.get("display_name").and_then(Value::as_str).filter(|d| !d.is_empty() && *d != slug) {
            match labels.iter_mut().find(|(k, _)| *k == slug) {
                Some(e) => e.1 = d.to_string(),
                None => labels.push((slug, d.to_string())),
            }
        }
    }
    Catalog { models, source: "local_config", labels: (!labels.is_empty()).then_some(labels), error: None }
}

fn qwen(ctx: &Ctx) -> Catalog {
    let path = ctx.path_env("QWEN_SETTINGS_PATH", ctx.home.join(".qwen").join("settings.json"));
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) => return Catalog::unavailable(node_read_error(&e, &path)),
    };
    let raw = match llmquota_core::jsparse::parse(&text) {
        Ok(v) => v,
        Err(e) => return Catalog::unavailable(e),
    };
    let mut ids = Vec::new();
    if let Some(Value::Object(providers)) = raw.get("modelProviders") {
        for list in providers.values() {
            for m in list.as_array().into_iter().flatten() {
                if let Some(id) = m.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                    ids.push(id.to_string());
                }
            }
        }
    }
    if ids.is_empty() {
        return Catalog::unavailable("no models in qwen settings");
    }
    Catalog { models: sorted_unique(ids), source: "local_config", labels: None, error: None }
}

/// Node's `fs.readFileSync` error message.
pub fn node_read_error(e: &std::io::Error, path: &std::path::Path) -> String {
    let p = path.display();
    match e.kind() {
        std::io::ErrorKind::NotFound => format!("ENOENT: no such file or directory, open '{p}'"),
        std::io::ErrorKind::PermissionDenied => format!("EACCES: permission denied, open '{p}'"),
        _ if path.is_dir() => format!("EISDIR: illegal operation on a directory, read"),
        _ => format!("{e}, open '{p}'"),
    }
}

/// `fetchCatalogsUncached`.
pub async fn fetch(ctx: &Ctx, reg: &Registry) -> Catalogs {
    let (kimi, deepseek, minimax, deepinfra, anth) = tokio::join!(
        keyed(ctx, "KIMI_API_KEY", "https://api.kimi.com/coding/v1/models", true),
        keyed(ctx, "DEEPSEEK_API_KEY", "https://api.deepseek.com/models", false),
        keyed(ctx, "MINIMAX_API_KEY", "https://api.minimax.io/v1/models", false),
        list_models(ctx, "https://api.deepinfra.com/v1/openai/models", &[], false),
        anthropic(ctx),
    );
    let mut out: Catalogs = Vec::new();
    for c in reg.cards.iter().filter(|c| c.shown) {
        let declared = c.value["usage"].get("catalog").is_some_and(claude::truthy);
        out.push((c.id.clone(), Catalog::empty(if declared { "unavailable" } else { "observed" })));
    }
    let mut put = |id: &str, r: Catalog| match out.iter_mut().find(|(k, _)| k == id) {
        Some(e) => e.1 = r,
        None => out.push((id.to_string(), r)),
    };
    put("moonshot", kimi);
    put("deepseek", deepseek);
    put("minimax", minimax);
    put("deepinfra", deepinfra);
    put("anthropic", anth);
    put("openai", codex(ctx));
    put("qwen", qwen(ctx));
    out
}

pub struct MonthlyUsage {
    pub period: String,
    pub total_tokens: f64,
    /// (model, tokens, cost_usd), busiest first.
    pub models: Vec<(String, f64, f64)>,
}

impl MonthlyUsage {
    pub fn to_json(&self) -> Value {
        use crate::base::num;
        serde_json::json!({
            "period": self.period,
            "total_tokens": num(self.total_tokens),
            "models": self.models.iter().map(|(m, t, c)| serde_json::json!({ "model": m, "tokens": num(*t), "cost_usd": num(*c) })).collect::<Vec<_>>(),
        })
    }
}

/// `fetchDeepInfraMonthlyUncached`.
pub async fn deepinfra_monthly(ctx: &Ctx) -> Option<MonthlyUsage> {
    let key = ctx.var_set("DEEPINFRA_API_KEY")?.to_string();
    let now = jiff::Timestamp::from_millisecond(ctx.now_ms()).ok()?.to_zoned(jiff::tz::TimeZone::UTC);
    let current = format!("{}.{:02}", now.year(), now.month());
    let (py, pm) = if now.month() == 1 { (now.year() - 1, 12) } else { (now.year(), now.month() - 1) };
    let prev = format!("{py}.{pm:02}");
    let url = format!("https://api.deepinfra.com/payment/usage/tokens?from={prev}&to={current}");
    let data = ctx.http.json(Request::get(&url).header("Authorization", format!("Bearer {key}"))).await.ok()?;
    let units = |it: &Value| it.get("units").and_then(Value::as_f64).unwrap_or(0.0);
    let mut months: Vec<(String, Vec<Value>, f64)> = data
        .get("months")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|m| {
            let items = m.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
            let tokens = items.iter().map(units).sum();
            (crate::providers::claude::js_string(m.get("period").unwrap_or(&Value::Null)), items, tokens)
        })
        .collect();
    months.sort_by(|a, b| llmquota_core::cards::locale_compare(&a.0, &b.0));
    let chosen = months.iter().find(|m| m.0 == current && m.2 > 0.0).or_else(|| months.iter().rev().find(|m| m.2 > 0.0))?;
    let mut by_model: Vec<(String, f64, f64)> = Vec::new();
    for it in &chosen.1 {
        let name = it.get("model").and_then(|m| m.get("model_name")).and_then(Value::as_str).unwrap_or("unknown").to_string();
        let cost = it.get("cost").and_then(Value::as_f64).unwrap_or(0.0) / 100.0;
        match by_model.iter_mut().find(|e| e.0 == name) {
            Some(e) => {
                e.1 += units(it);
                e.2 += cost;
            }
            None => by_model.push((name, units(it), cost)),
        }
    }
    by_model.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    Some(MonthlyUsage { period: chosen.0.clone(), total_tokens: chosen.2, models: by_model })
}

/// Catalog lists change slowly: a 15-minute (CATALOG_TTL_MS) cache per daemon.
#[derive(Default)]
pub struct Cache {
    catalogs: Option<(i64, Catalogs)>,
    monthly: Option<(i64, Option<std::sync::Arc<MonthlyUsage>>)>,
}

impl Cache {
    pub async fn catalogs(&mut self, ctx: &Ctx, reg: &Registry) -> Catalogs {
        let ttl = ctx.num_env("CATALOG_TTL_MS", 15.0 * 60_000.0);
        let now = ctx.now_ms();
        if let Some((at, c)) = &self.catalogs {
            if ((now - at) as f64) < ttl {
                return c.clone();
            }
        }
        let c = fetch(ctx, reg).await;
        self.catalogs = Some((now, c.clone()));
        c
    }
    pub async fn monthly(&mut self, ctx: &Ctx) -> Option<std::sync::Arc<MonthlyUsage>> {
        let ttl = ctx.num_env("CATALOG_TTL_MS", 15.0 * 60_000.0);
        let now = ctx.now_ms();
        if let Some((at, m)) = &self.monthly {
            if ((now - at) as f64) < ttl {
                return m.clone();
            }
        }
        let m = deepinfra_monthly(ctx).await.map(std::sync::Arc::new);
        self.monthly = Some((now, m.clone()));
        m
    }
}

pub fn labels_json(l: &Option<Vec<(String, String)>>) -> Option<Value> {
    l.as_ref().map(|v| Value::Object(v.iter().map(|(k, s)| (k.clone(), Value::String(s.clone()))).collect()))
}

