//! Antigravity / Gemini Code Assist quota, one row group per Google account.
//! Port of src/scraper/providers/gemini.ts.

use crate::base::{decode_jwt, plan_window_bucket, round_pct, Bucket, Row, Spec};
use crate::credentials::{read_json, write_json_atomic};
use crate::ctx::Ctx;
use crate::http::{Body, Error, Request};
use crate::providers::claude::{form, js_string, truthy};
use crate::tick::futures_join_all;
use llmquota_core::cards::locale_compare;
use llmquota_core::text::{iso, parse_ms, APP_VERSION};
use serde_json::{json, Map, Value};
use std::path::PathBuf;
use std::sync::Mutex;

const DEFAULT_CODE_ASSIST: &str = "https://cloudcode-pa.googleapis.com/v1internal";
const DAILY_CODE_ASSIST: &str = "https://daily-cloudcode-pa.googleapis.com/v1internal";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const DEFAULT_RESET_SECONDS: f64 = 24.0 * 3600.0;
const FIVE_HOUR_MAX_RESET_SECONDS: f64 = 6.0 * 3600.0;
const ANTIGRAVITY_USER_AGENT: &str = "antigravity/cli/1.6.4 (aidev_client; os_type=windows; arch=amd64; auth_method=consumer)";

#[derive(Clone, Debug)]
pub struct Account {
    pub id: String,
    pub email: String,
    pub home: PathBuf,
    pub creds_path: PathBuf,
    /// "gemini" | "antigravity"
    pub client: String,
    pub project: Option<String>,
}

fn email_from_creds(creds: Option<&Value>) -> Option<String> {
    let tok = creds?.get("id_token").filter(|t| truthy(t))?.as_str()?;
    let e = decode_jwt(tok)?.get("email")?.as_str()?.to_string();
    e.contains('@').then_some(e)
}

/// `slugFromEmail`.
pub fn slug_from_email(email: &str) -> String {
    let local = email.split('@').next().unwrap_or(email).to_lowercase();
    let mut out = String::new();
    let mut in_run = false;
    for c in local.chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_' || c == '-' {
            out.push(c);
            in_run = false;
        } else if !in_run {
            out.push('-');
            in_run = true;
        }
    }
    let t = out.trim_matches('-').to_string();
    if t.is_empty() { "account".into() } else { t }
}

fn account_from_home(home: PathBuf, meta: Option<&Value>) -> Option<Account> {
    let creds_path = home.join(".gemini").join("oauth_creds.json");
    let creds = read_json(&creds_path);
    let s = |k: &str| meta.and_then(|m| m.get(k)).filter(|v| !v.is_null()).map(js_string);
    let email = s("email").or_else(|| email_from_creds(creds.as_ref())).filter(|e| !e.is_empty())?;
    Some(Account { id: slug_from_email(&email), email, home, creds_path, client: s("client").unwrap_or_else(|| "gemini".into()), project: s("project") })
}

/// `discoverGeminiAccounts`.
pub fn discover(ctx: &Ctx) -> Vec<Account> {
    let mut homes: Vec<PathBuf> = Vec::new();
    if let Some(explicit) = ctx.var("GEMINI_CLI_HOMES").map(str::trim).filter(|s| !s.is_empty()) {
        for h in explicit.split(',').map(str::trim).filter(|h| !h.is_empty()) {
            homes.push(std::path::absolute(h).unwrap_or_else(|_| PathBuf::from(h)));
        }
    }
    let root = ctx.path_env("GEMINI_PROFILE_ROOT", ctx.home.join(".gemini-profiles"));
    if let Ok(rd) = std::fs::read_dir(&root) {
        let mut names: Vec<_> = rd.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.file_name()).collect();
        names.sort();
        homes.extend(names.into_iter().map(|n| root.join(n)));
    }
    homes.push(ctx.home.clone());
    let mut by_email: Vec<Account> = Vec::new();
    for home in homes {
        let meta = read_json(&home.join("profile.json")).filter(truthy);
        let Some(acct) = account_from_home(home, meta.as_ref()) else { continue };
        match by_email.iter_mut().find(|a| a.email == acct.email) {
            None => by_email.push(acct),
            Some(existing) => {
                if !existing.creds_path.exists() && acct.creds_path.exists() {
                    *existing = acct;
                }
            }
        }
    }
    by_email.sort_by(|a, b| locale_compare(&a.email, &b.email));
    by_email
}

fn project_override(ctx: &Ctx, acct: &Account) -> Option<String> {
    if let Some(map) = ctx.var_set("GEMINI_ACCOUNT_PROJECTS") {
        for pair in map.split(',') {
            let parts: Vec<&str> = pair.split('=').map(str::trim).collect();
            if let (Some(e), Some(p)) = (parts.first(), parts.get(1)) {
                if !e.is_empty() && !p.is_empty() && e.to_lowercase() == acct.email.to_lowercase() {
                    return Some(p.to_string());
                }
            }
        }
    }
    let key: String = format!("GEMINI_PROJECT_{}", acct.id.to_uppercase().chars().map(|c| if c.is_ascii_uppercase() || c.is_ascii_digit() { c } else { '_' }).collect::<String>());
    acct.project.clone().or_else(|| ctx.var(&key).map(str::to_string)).or_else(|| ctx.var("GOOGLE_CLOUD_PROJECT").map(str::to_string))
}

fn client(ctx: &Ctx, kind: &str) -> (String, Option<String>, &'static str) {
    if kind == "antigravity" {
        (
            ctx.var("ANTIGRAVITY_OAUTH_CLIENT_ID").unwrap_or("1071006060591-tmhssin2h21lcre235vtolojh4g403ep.apps.googleusercontent.com").into(),
            ctx.var("ANTIGRAVITY_OAUTH_CLIENT_SECRET").map(str::to_string),
            "ANTIGRAVITY_OAUTH_CLIENT_SECRET",
        )
    } else {
        (
            ctx.var("GEMINI_OAUTH_CLIENT_ID").unwrap_or("681255809395-oo8ft2oprdrnp9e3aqf6av3hmdib135j.apps.googleusercontent.com").into(),
            ctx.var("GEMINI_OAUTH_CLIENT_SECRET").map(str::to_string),
            "GEMINI_OAUTH_CLIENT_SECRET",
        )
    }
}

async fn refresh_access_token(ctx: &Ctx, acct: &Account, creds: &Value) -> Result<Value, Error> {
    let refresh = creds.get("refresh_token").filter(|r| truthy(r)).map(js_string).ok_or_else(|| Error::msg(format!("no refresh token — run `npm run gemini-login -- {}`", acct.email)))?;
    let (id, secret, var) = client(ctx, &acct.client);
    let Some(secret) = secret.filter(|s| !s.is_empty()) else {
        return Err(Error::msg(format!("{var} is not set — cannot refresh the {} token", acct.client)));
    };
    let body = form(&[("client_id", &id), ("client_secret", &secret), ("refresh_token", &refresh), ("grant_type", "refresh_token")]);
    let res = match ctx.http.json(Request::post(TOKEN_URL, Body::Text(body)).header("Content-Type", "application/x-www-form-urlencoded")).await {
        Ok(r) => r,
        Err(e) if e.http && matches!(e.status, Some(400) | Some(401)) => {
            return Err(Error::msg(format!("refresh token rejected — sign in again with `npm run gemini-login -- {}`", acct.email)));
        }
        Err(e) => return Err(e),
    };
    let mut next = creds.as_object().cloned().unwrap_or_default();
    let nn = |v: &Value, k: &str| v.get(k).filter(|x| !x.is_null()).cloned();
    let set = |m: &mut Map<String, Value>, k: &str, v: Option<Value>| match v {
        Some(v) => {
            m.insert(k.into(), v);
        }
        None => {
            m.remove(k);
        }
    };
    set(&mut next, "access_token", res.get("access_token").cloned());
    let exp_in = res.get("expires_in").and_then(Value::as_f64).unwrap_or(f64::NAN);
    set(&mut next, "expiry_date", Some(crate::base::num(ctx.now_ms() as f64 + exp_in * 1000.0)));
    set(&mut next, "refresh_token", nn(&res, "refresh_token").or_else(|| creds.get("refresh_token").cloned()));
    set(&mut next, "id_token", nn(&res, "id_token").or_else(|| creds.get("id_token").cloned()));
    set(&mut next, "scope", nn(&res, "scope").or_else(|| creds.get("scope").cloned()));
    set(&mut next, "token_type", Some(nn(&res, "token_type").or_else(|| nn(creds, "token_type")).unwrap_or_else(|| json!("Bearer"))));
    let next = Value::Object(next);
    if let Err(e) = write_json_atomic(&acct.creds_path, &next, true, Some(0o600), Some(".bak-quota-dashboard")) {
        eprintln!("[gemini] could not persist refreshed credentials for {}: {e}", acct.email);
    }
    Ok(next)
}

async fn access_token(ctx: &Ctx, acct: &Account, force: bool) -> Result<String, Error> {
    let creds = read_json(&acct.creds_path).unwrap_or(Value::Null);
    let has = |k: &str| creds.get(k).is_some_and(truthy);
    if !has("access_token") && !has("refresh_token") {
        return Err(Error::msg(format!("not signed in — run `npm run gemini-login -- {}`", acct.email)));
    }
    let expired = !has("access_token") || creds.get("expiry_date").and_then(Value::as_f64).is_some_and(|e| e - 60_000.0 < ctx.now_ms() as f64);
    let creds = if force || expired { refresh_access_token(ctx, acct, &creds).await? } else { creds };
    Ok(js_string(creds.get("access_token").unwrap_or(&Value::Null)))
}

fn headers(acct: &Account, token: &str) -> Vec<(String, String)> {
    vec![
        ("Authorization".into(), format!("Bearer {token}")),
        ("Content-Type".into(), "application/json".into()),
        ("User-Agent".into(), if acct.client == "antigravity" { ANTIGRAVITY_USER_AGENT.into() } else { format!("llmquota/{APP_VERSION}") }),
    ]
}

async fn post(ctx: &Ctx, acct: &Account, token: &str, base: &str, method: &str, body: &Value) -> Result<Value, Error> {
    let mut req = Request::post(format!("{base}:{method}"), Body::Text(llmquota_core::json::stringify(body)));
    for (k, v) in headers(acct, token) {
        req = req.header(&k, v);
    }
    ctx.http.json(req).await
}

async fn with_auth_retry(ctx: &Ctx, acct: &Account, base: &str, method: &str, body: &Value) -> Result<Value, Error> {
    let token = access_token(ctx, acct, false).await?;
    match post(ctx, acct, &token, base, method, body).await {
        Err(e) if e.http && e.status == Some(401) => {
            let t = access_token(ctx, acct, true).await?;
            post(ctx, acct, &t, base, method, body).await
        }
        r => r,
    }
}

fn load_metadata(acct: &Account, project: Option<&str>) -> Value {
    let mut m = Map::new();
    if acct.client == "antigravity" {
        m.insert("ideType".into(), json!("ANTIGRAVITY"));
        m.insert("ideName".into(), json!("antigravity"));
        m.insert("platform".into(), json!("WINDOWS_AMD64"));
    } else {
        m.insert("ideType".into(), json!("IDE_UNSPECIFIED"));
        m.insert("platform".into(), json!("PLATFORM_UNSPECIFIED"));
    }
    m.insert("pluginType".into(), json!("GEMINI"));
    if let Some(p) = project.filter(|p| !p.is_empty()) {
        m.insert("duetProject".into(), json!(p));
    }
    Value::Object(m)
}

struct Plan {
    project: Option<String>,
    tier: String,
    tier_id: Option<String>,
}

async fn load_plan(ctx: &Ctx, acct: &Account) -> Result<Plan, Error> {
    let hint = project_override(ctx, acct).filter(|p| !p.is_empty());
    let mut body = Map::new();
    if let Some(h) = &hint {
        body.insert("cloudaicompanionProject".into(), json!(h));
    }
    body.insert("metadata".into(), load_metadata(acct, hint.as_deref()));
    let res = with_auth_retry(ctx, acct, DEFAULT_CODE_ASSIST, "loadCodeAssist", &Value::Object(body)).await?;
    let nn = |v: Option<&Value>| v.filter(|x| !x.is_null()).map(js_string);
    let tier_id = nn(res.get("paidTier").and_then(|t| t.get("id"))).or_else(|| nn(res.get("currentTier").and_then(|t| t.get("id"))));
    let tier = nn(res.get("paidTier").and_then(|t| t.get("name")))
        .or_else(|| nn(res.get("currentTier").and_then(|t| t.get("name"))))
        .or_else(|| tier_id.clone())
        .unwrap_or_else(|| "Gemini Code Assist".into());
    let project = hint.or_else(|| nn(res.get("cloudaicompanionProject")));
    Ok(Plan { project, tier, tier_id })
}

async fn fallback(ctx: &Ctx, acct: &Account, method: &str, hosts: &[&str], body: &Value, has_data: fn(&Value) -> bool) -> Result<Value, Error> {
    let mut last: Option<Error> = None;
    for base in hosts {
        match with_auth_retry(ctx, acct, base, method, body).await {
            Ok(r) if has_data(&r) => return Ok(r),
            Ok(_) => {}
            Err(e) => last = Some(e),
        }
    }
    match last {
        Some(e) => Err(e),
        None => Ok(json!({})),
    }
}

fn project_body(project: Option<&str>) -> Value {
    match project.filter(|p| !p.is_empty()) {
        Some(p) => json!({ "project": p }),
        None => json!({}),
    }
}

fn arr<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v.get(k).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

fn cap(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => format!("{}{}", f.to_uppercase(), c.as_str()),
        None => String::new(),
    }
}

/// `poolOf`.
pub fn pool_of(model: &str) -> String {
    let m = model.to_lowercase();
    if m.starts_with("gemini") {
        return "Gemini".into();
    }
    if m.starts_with("claude") || m.starts_with("gpt") {
        return "Claude".into();
    }
    let head = m.split('-').next().unwrap_or("");
    cap(if head.is_empty() { "quota" } else { head })
}

fn s<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k).and_then(Value::as_str)
}

fn window_label(b: &Value) -> String {
    let raw = format!("{} {} {}", s(b, "window").unwrap_or(""), s(b, "bucketId").unwrap_or(""), s(b, "displayName").unwrap_or("")).to_lowercase();
    if raw.contains("week") {
        "Weekly".into()
    } else if raw.contains("5h") || raw.contains("five") || raw.contains("session") {
        "5h session".into()
    } else if raw.contains("day") || raw.contains("daily") {
        "Daily".into()
    } else {
        s(b, "displayName").or(s(b, "window")).unwrap_or("quota").into()
    }
}

fn is_starter(tier: &str, tier_id: Option<&str>) -> bool {
    if tier_id == Some("free-tier") {
        return true;
    }
    let t = tier.to_lowercase();
    t.match_indices("starter").any(|(i, _)| {
        let before = t[..i].chars().last();
        let after = t[i + 7..].chars().next();
        let word = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
        !word(before) && !word(after)
    })
}

fn reset_at(iso_s: Option<&str>, now: i64) -> (f64, bool) {
    if let Some(ts) = iso_s.and_then(parse_ms) {
        return ((((ts - now) as f64) / 1000.0 + 0.5).floor().max(0.0), true);
    }
    (DEFAULT_RESET_SECONDS, false)
}

fn used_pct(b: &Value) -> f64 {
    let f = b.get("remainingFraction").and_then(Value::as_f64).map(|f| f.clamp(0.0, 1.0)).unwrap_or(1.0);
    round_pct((1.0 - f) * 100.0)
}

fn slug(s: &str) -> String {
    let mut out = String::new();
    let mut run = false;
    for c in s.chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
            run = false;
        } else if !run {
            out.push('-');
            run = true;
        }
    }
    out
}

fn pool_label(g: &Value) -> String {
    let text = format!("{} {}", s(g, "displayName").unwrap_or(""), s(g, "description").unwrap_or("")).to_lowercase();
    if text.contains("gemini") {
        return "Gemini".into();
    }
    if text.contains("claude") || text.contains("gpt") || text.contains("3p") {
        return "Claude".into();
    }
    match s(g, "displayName") {
        Some(d) => {
            let lower = d.to_lowercase();
            let cut = if lower.ends_with("models") { d.len() - 6 } else if lower.ends_with("model") { d.len() - 5 } else { d.len() };
            if cut == d.len() { d.to_string() } else { d[..cut].trim_end().to_string() }
        }
        None => "Quota".into(),
    }
}

/// `summaryBuckets`.
pub fn summary_buckets(ctx: &Ctx, acct: &Account, summary: &Value, tier: &str) -> Vec<Bucket> {
    let now = ctx.now_ms();
    let now_iso = iso(now);
    let mut out = Vec::new();
    for g in arr(summary, "groups") {
        let pool = pool_label(g);
        for b in arr(g, "buckets") {
            if !b.get("remainingFraction").is_some_and(Value::is_number) {
                continue;
            }
            let label = window_label(b);
            let wslug = if label == "5h session" { "5h".to_string() } else { slug(&label.to_lowercase()) };
            let hours = match label.as_str() {
                "5h session" => Some(5.0),
                "Weekly" => Some(168.0),
                "Daily" => Some(24.0),
                _ => None,
            };
            let (secs, has) = reset_at(s(b, "resetTime"), now);
            out.push(plan_window_bucket(
                ctx,
                &Row {
                    model_id: format!("gemini-{}-{}-{wslug}", acct.id, slug(&pool.to_lowercase())),
                    provider: "gemini".into(),
                    account: Some(acct.email.clone()),
                    display_name: format!("Antigravity · {pool} · {label}"),
                    window_label: format!("{pool} · {label}"),
                    tier_type: "rolling_window".into(),
                    used_pct: used_pct(b),
                    reset_in_seconds: if has { secs } else { 0.0 },
                    limit_window_hours: hours,
                    resets_at: if has { s(b, "resetTime").map(str::to_string) } else { None },
                    reset_unknown: !has,
                    limit_label: Some(tier.into()),
                    last_updated: Some(now_iso.clone()),
                    notes: Some(format!("{} · {tier}", acct.email)),
                    ..Default::default()
                },
            ));
        }
    }
    out
}

/// `mergeAccountRows`.
pub fn merge_rows(primary: Vec<Bucket>, extra: Vec<Bucket>) -> Vec<Bucket> {
    let key = |r: &Value, k: &str| r.get(k).cloned().unwrap_or(Value::Null);
    let mut labels: Vec<Value> = primary.iter().map(|r| key(r, "window_label")).collect();
    let mut ids: Vec<Value> = primary.iter().map(|r| key(r, "model_id")).collect();
    let mut out = primary;
    for row in extra {
        let (l, i) = (key(&row, "window_label"), key(&row, "model_id"));
        if labels.contains(&l) || ids.contains(&i) {
            continue;
        }
        labels.push(l);
        ids.push(i);
        out.push(row);
    }
    out
}

/// `poolBuckets`.
pub fn pool_buckets(ctx: &Ctx, acct: &Account, quota: &Value, tier: &str, tier_id: Option<&str>) -> Vec<Bucket> {
    let frac = |b: &Value| b.get("remainingFraction").filter(|v| !v.is_null()).and_then(Value::as_f64).unwrap_or(1.0);
    let mut by_pool: Vec<(String, Value)> = Vec::new();
    for b in arr(quota, "buckets") {
        let Some(model) = s(b, "modelId").filter(|m| !m.is_empty()) else { continue };
        if !b.get("resetTime").is_some_and(truthy) && frac(b) >= 1.0 {
            continue;
        }
        let pool = pool_of(model);
        match by_pool.iter_mut().find(|(p, _)| *p == pool) {
            None => by_pool.push((pool, b.clone())),
            Some(e) => {
                if frac(b) < frac(&e.1) {
                    e.1 = b.clone();
                }
            }
        }
    }
    let now = ctx.now_ms();
    let now_iso = iso(now);
    let starter = is_starter(tier, tier_id);
    by_pool.sort_by(|(_, a), (_, b)| used_pct(b).partial_cmp(&used_pct(a)).unwrap_or(std::cmp::Ordering::Equal));
    by_pool
        .into_iter()
        .map(|(pool, b)| {
            let reset = s(&b, "resetTime").filter(|r| !r.is_empty());
            let (secs, has) = reset_at(reset, now);
            let five = has && secs <= FIVE_HOUR_MAX_RESET_SECONDS && !starter;
            let (wslug, wname, whours) = if five { ("5h", "5h session", 5.0) } else { ("weekly", "Weekly", 168.0) };
            let remaining = b.get("remainingAmount").filter(|v| truthy(v)).map(|r| format!("{} left", js_string(r)));
            let label: Vec<String> = [Some(tier.to_string()).filter(|t| !t.is_empty()), remaining].into_iter().flatten().collect();
            plan_window_bucket(
                ctx,
                &Row {
                    model_id: format!("gemini-{}-{}-{wslug}", acct.id, slug(&pool.to_lowercase())),
                    provider: "gemini".into(),
                    account: Some(acct.email.clone()),
                    display_name: format!("Antigravity · {pool} · {wname}"),
                    window_label: format!("{pool} · {wname}"),
                    tier_type: "rolling_window".into(),
                    used_pct: used_pct(&b),
                    reset_in_seconds: secs,
                    limit_window_hours: Some(whours),
                    resets_at: Some(b.get("resetTime").filter(|v| !v.is_null()).map(js_string).unwrap_or_else(|| iso(now + (secs * 1000.0) as i64))),
                    limit_label: Some(label.join(" · ")),
                    last_updated: Some(now_iso.clone()),
                    notes: Some(format!("{} · {tier} · {pool} pool", acct.email)),
                    ..Default::default()
                },
            )
        })
        .collect()
}

/// (model ids in plan order, id → label).
pub type ModelCatalog = (Vec<String>, Vec<(String, String)>);

/// `parseAntigravityAvailableModels`.
pub fn parse_available_models(payload: &Value) -> ModelCatalog {
    let Value::Object(_) = payload else { return (vec![], vec![]) };
    let models_map = payload.get("models").and_then(Value::as_object).cloned().unwrap_or_default();
    let enabled = |id: &str| -> bool {
        models_map.get(id).is_some_and(truthy) && models_map[id].get("disabled") != Some(&Value::Bool(true)) && !id.ends_with("-disabled") && !id.starts_with("tab_")
    };
    let mut ordered: Vec<String> = Vec::new();
    for sort in arr(payload, "agentModelSorts") {
        for g in arr(sort, "groups") {
            for id in arr(g, "modelIds") {
                if let Some(id) = id.as_str() {
                    if enabled(id) && !ordered.iter().any(|o| o == id) {
                        ordered.push(id.to_string());
                    }
                }
            }
        }
    }
    let candidates: Vec<String> = if !ordered.is_empty() {
        ordered
    } else {
        models_map.keys().filter(|id| enabled(id) && models_map[id.as_str()].get("displayName").is_some_and(Value::is_string)).cloned().collect()
    };
    let models: Vec<String> = candidates.iter().filter(|id| pool_of(id) != "Claude").chain(candidates.iter().filter(|id| pool_of(id) == "Claude")).cloned().collect();
    let labels = models
        .iter()
        .filter_map(|id| models_map.get(id).and_then(|m| m.get("displayName")).and_then(Value::as_str).filter(|l| !l.is_empty()).map(|l| (id.clone(), l.to_string())))
        .collect();
    (models, labels)
}

static CATALOG_CACHE: Mutex<Option<(i64, Vec<(String, ModelCatalog)>)>> = Mutex::new(None);

/// `fetchAntigravityModelCatalogs`.
pub async fn fetch_model_catalogs(ctx: &Ctx) -> Vec<(String, ModelCatalog)> {
    let ttl = ctx.num_env("CATALOG_TTL_MS", 15.0 * 60_000.0);
    if let Some((at, data)) = CATALOG_CACHE.lock().unwrap().clone() {
        if ((ctx.now_ms() - at) as f64) < ttl {
            return data;
        }
    }
    let accounts = discover(ctx);
    let results = futures_join_all(accounts.iter().map(|acct| async move {
        if acct.client != "antigravity" || !acct.creds_path.exists() {
            return None;
        }
        let project = project_override(ctx, acct);
        match fallback(ctx, acct, "fetchAvailableModels", &[DAILY_CODE_ASSIST, DEFAULT_CODE_ASSIST], &project_body(project.as_deref()), |r| {
            r.get("models").and_then(Value::as_object).is_some_and(|m| !m.is_empty())
        })
        .await
        {
            Ok(res) => {
                let cat = parse_available_models(&res);
                (!cat.0.is_empty()).then(|| (acct.email.clone(), cat))
            }
            Err(e) => {
                eprintln!("[gemini] {} model catalog fetch failed: {}", acct.email, e.message);
                None
            }
        }
    }))
    .await;
    let mut out: Vec<(String, ModelCatalog)> = results.into_iter().flatten().collect();
    out.sort_by(|a, b| locale_compare(&a.0, &b.0));
    if !out.is_empty() {
        *CATALOG_CACHE.lock().unwrap() = Some((ctx.now_ms(), out.clone()));
    }
    out
}

fn account_failure(ctx: &Ctx, acct: &Account, reason: &str) -> Bucket {
    Spec { account: Some(acct.email.clone()), ..Spec::new(&format!("gemini-{}-quota", acct.id), "gemini", "Antigravity", Some("quota"), "rolling_window") }
        .unavailable(ctx, &format!("{}: {reason}", acct.email))
}

async fn scrape_account(ctx: &Ctx, acct: &Account) -> Vec<Bucket> {
    if !acct.creds_path.exists() {
        return vec![account_failure(ctx, acct, &format!("not signed in — run `npm run gemini-login -- {}`", acct.email))];
    }
    let r: Result<Vec<Bucket>, Error> = async {
        let plan = load_plan(ctx, acct).await?;
        let body = project_body(plan.project.as_deref());
        let per_model = fallback(ctx, acct, "retrieveUserQuota", &[DAILY_CODE_ASSIST, DEFAULT_CODE_ASSIST], &body, |r| !arr(r, "buckets").is_empty()).await?;
        let rows = pool_buckets(ctx, acct, &per_model, &plan.tier, plan.tier_id.as_deref());
        let summary_rows = match fallback(ctx, acct, "retrieveUserQuotaSummary", &[DEFAULT_CODE_ASSIST, DAILY_CODE_ASSIST], &body, |r| arr(r, "groups").iter().any(|g| !arr(g, "buckets").is_empty())).await {
            Ok(s) => summary_buckets(ctx, acct, &s, &plan.tier),
            Err(e) => {
                if rows.is_empty() {
                    return Err(e);
                }
                eprintln!("[gemini] {} summary merge failed: {}", acct.email, e.message);
                vec![]
            }
        };
        Ok(merge_rows(rows, summary_rows))
    }
    .await;
    match r {
        Ok(m) if !m.is_empty() => m,
        Ok(_) => vec![account_failure(ctx, acct, "Code Assist returned no quota buckets")],
        Err(e) => {
            let msg = if e.message.is_empty() { "Error".to_string() } else { e.message };
            eprintln!("[gemini] {} failed: {msg}", acct.email);
            vec![account_failure(ctx, acct, &format!("quota fetch failed — {msg}"))]
        }
    }
}

pub async fn scrape(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let accounts = discover(ctx);
    if accounts.is_empty() {
        return Ok(vec![Spec::new("gemini-quota", "gemini", "Antigravity", Some("quota"), "rolling_window").unavailable(ctx, "no Gemini accounts — run `npm run gemini-login -- <email>` to link one")]);
    }
    Ok(futures_join_all(accounts.iter().map(|a| scrape_account(ctx, a))).await.into_iter().flatten().collect())
}
