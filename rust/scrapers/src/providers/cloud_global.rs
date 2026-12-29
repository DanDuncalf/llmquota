//! Global cloud LLM quota scrapers: Google Vertex AI, Azure OpenAI, AWS Bedrock.
//! All three use free control-plane quota endpoints (never Cost Explorer).

use crate::base::{info_bucket, locale_num, round_money, strict_number, Bucket, Row, Spec};
use crate::ctx::Ctx;
use crate::http::{Body, Error, Request};
use crate::providers::sign::{aws_sigv4, uri_encode, utc_parts, utc_rfc3339_sec};
use crate::providers::util::{describe_http_failure, failure_ttl_ms, hash_key, TtlCache, FAILURE_CACHE_TTL_MS, SPEND_CACHE_TTL_MS};
use reqwest::Url;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::OnceLock;
use std::time::Duration;

const MAX_STDOUT_BYTES: usize = 1024 * 1024;
const CMD_TIMEOUT_MS: u64 = 15_000;
const MAX_PAGES: usize = 5;

fn cache(c: &'static OnceLock<TtlCache<Vec<Bucket>>>) -> &'static TtlCache<Vec<Bucket>> {
    c.get_or_init(TtlCache::default)
}

fn fail(ctx: &Ctx, id: &str, provider: &str, display: &str, label: &str, reason: &str) -> Vec<Bucket> {
    vec![Spec::new(id, provider, display, Some(label), "metered").unavailable(ctx, reason)]
}

fn info(ctx: &Ctx, provider: &str, id: &str, display: &str, label: &str, count: f64, unit: &str, notes: String) -> Bucket {
    info_bucket(
        ctx,
        &Row {
            provider: provider.into(),
            model_id: id.into(),
            display_name: display.into(),
            window_label: label.into(),
            balance_count: Some(count.max(0.0)),
            balance_unit_label: Some(unit.into()),
            notes: Some(notes),
            ..Default::default()
        },
    )
}

fn env_any(ctx: &Ctx, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(v) = ctx.var(k).map(str::trim).filter(|s| !s.is_empty()) {
            return Some(v.to_string());
        }
    }
    None
}

fn is_safe_segment(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && !s.contains("..")
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':'))
}

fn is_flag_on(ctx: &Ctx, key: &str) -> bool {
    ctx.var(key)
        .map(|s| s.trim().to_ascii_lowercase())
        .is_some_and(|s| s == "1" || s == "true")
}

// ---------------------------------------------------------------- Subprocess

#[derive(Debug)]
enum CmdErr {
    NotFound,
    Timeout,
    TooLarge,
    Failed,
    Io,
}

async fn run_cmd_once(program: &str, args: &[&str]) -> Result<String, CmdErr> {
    let mut cmd = tokio::process::Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let out = match tokio::time::timeout(Duration::from_millis(CMD_TIMEOUT_MS), cmd.output()).await {
        Err(_) => return Err(CmdErr::Timeout),
        Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => return Err(CmdErr::NotFound),
        Ok(Err(_)) => return Err(CmdErr::Io),
        Ok(Ok(o)) => o,
    };
    if out.stdout.len() > MAX_STDOUT_BYTES {
        return Err(CmdErr::TooLarge);
    }
    if !out.status.success() {
        return Err(CmdErr::Failed);
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

async fn run_cmd(program: &str, args: &[&str]) -> Result<String, CmdErr> {
    match run_cmd_once(program, args).await {
        Err(CmdErr::NotFound) if cfg!(windows) => {
            let lower = program.to_ascii_lowercase();
            if lower.ends_with(".cmd") || lower.ends_with(".exe") || lower.ends_with(".bat") {
                Err(CmdErr::NotFound)
            } else {
                let with_cmd = format!("{program}.cmd");
                run_cmd_once(&with_cmd, args).await
            }
        }
        other => other,
    }
}

// ---------------------------------------------------------------- Vertex AI

static VERTEX: OnceLock<TtlCache<Vec<Bucket>>> = OnceLock::new();

#[derive(Debug, PartialEq)]
struct VertexParsed {
    count: f64,
    unit: &'static str,
    top: Vec<String>,
}

fn default_adc_path(ctx: &Ctx) -> Option<PathBuf> {
    if let Some(p) = env_any(ctx, &["GOOGLE_APPLICATION_CREDENTIALS"]) {
        return Some(PathBuf::from(p));
    }
    #[cfg(windows)]
    {
        ctx.var("APPDATA")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|d| PathBuf::from(d).join("gcloud").join("application_default_credentials.json"))
    }
    #[cfg(not(windows))]
    {
        Some(ctx.home.join(".config").join("gcloud").join("application_default_credentials.json"))
    }
}

struct AdcUser {
    client_id: String,
    client_secret: String,
    refresh_token: String,
    quota_project_id: Option<String>,
}

fn read_adc_authorized_user(path: &Path) -> Option<AdcUser> {
    let raw = std::fs::read_to_string(path).ok()?;
    let val = llmquota_core::jsparse::parse(&raw).ok()?;
    if val.get("type").and_then(Value::as_str) != Some("authorized_user") {
        return None;
    }
    let client_id = val.get("client_id").and_then(Value::as_str)?.trim();
    let client_secret = val.get("client_secret").and_then(Value::as_str)?.trim();
    let refresh_token = val.get("refresh_token").and_then(Value::as_str)?.trim();
    if client_id.is_empty() || client_secret.is_empty() || refresh_token.is_empty() {
        return None;
    }
    let quota_project_id = val
        .get("quota_project_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    Some(AdcUser {
        client_id: client_id.to_string(),
        client_secret: client_secret.to_string(),
        refresh_token: refresh_token.to_string(),
        quota_project_id,
    })
}

async fn refresh_google_adc(ctx: &Ctx, adc: &AdcUser) -> Result<String, Error> {
    let form = format!(
        "grant_type=refresh_token&client_id={}&client_secret={}&refresh_token={}",
        uri_encode(&adc.client_id),
        uri_encode(&adc.client_secret),
        uri_encode(&adc.refresh_token),
    );
    let req = Request::post("https://oauth2.googleapis.com/token", Body::Form(form))
        .header("Accept", "application/json")
        .manual();
    let (data, _) = ctx.http.json_meta_as_is(req, ctx.now_ms()).await?;
    data.get("access_token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or_else(|| Error::msg("OAuth response missing access_token"))
}

fn short_vertex_label(metric: &str, display: &str) -> String {
    let d = display.trim();
    if !d.is_empty() {
        return d.chars().take(48).collect();
    }
    metric
        .strip_prefix("aiplatform.googleapis.com/")
        .unwrap_or(metric)
        .chars()
        .take(48)
        .collect()
}

fn parse_vertex_quotas(data: &Value, region: &str) -> Result<VertexParsed, &'static str> {
    let Some(metrics) = data.get("metrics").and_then(Value::as_array) else {
        return Err("Vertex quota response missing metrics array (shape changed)");
    };
    let region_l = region.to_ascii_lowercase();
    let mut matched: Vec<(String, f64, bool, bool)> = Vec::new(); // (label, limit, is_rpm, is_genai)

    for m in metrics {
        let metric_name = m
            .get("metric")
            .or_else(|| m.get("name"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let display_name = m.get("displayName").and_then(Value::as_str).unwrap_or("");
        let ml = format!("{} {}", metric_name.to_ascii_lowercase(), display_name.to_ascii_lowercase());
        if !metric_name.is_empty() && !ml.contains("aiplatform") && !ml.contains("predict") && !ml.contains("generate") && !ml.contains("token") && !ml.contains("gemini") {
            continue;
        }
        let is_genai = ml.contains("generate")
            || ml.contains("prediction")
            || ml.contains("gemini")
            || ml.contains("online_prediction")
            || ml.contains("content");
        let label = short_vertex_label(metric_name, display_name);
        let Some(limits) = m.get("consumerQuotaLimits").and_then(Value::as_array) else {
            continue;
        };
        for lim in limits {
            let unit_s = lim.get("unit").and_then(Value::as_str).unwrap_or("").to_ascii_lowercase();
            let is_rpm = unit_s.contains("/min") || unit_s.contains("minute") || ml.contains("per_minute");
            let Some(buckets) = lim.get("quotaBuckets").and_then(Value::as_array) else {
                continue;
            };
            let mut best_for_limit: Option<f64> = None;
            for b in buckets {
                let dims = b.get("dimensions").and_then(Value::as_object);
                let dim_region = dims
                    .and_then(|d| d.get("region").or_else(|| d.get("location")))
                    .and_then(Value::as_str);
                if let Some(r) = dim_region {
                    if r.to_ascii_lowercase() != region_l {
                        continue;
                    }
                }
                let Some(eff) = b.get("effectiveLimit").and_then(strict_number) else {
                    continue;
                };
                if eff <= 0.0 {
                    continue;
                }
                best_for_limit = Some(best_for_limit.map_or(eff, |cur| cur.max(eff)));
            }
            if let Some(eff) = best_for_limit {
                matched.push((label.clone(), eff, is_rpm, is_genai));
            }
        }
    }

    if matched.is_empty() {
        return Err("no active Vertex AI quotas found for this region");
    }

    let active_count = matched.len();
    let genai_any = matched.iter().any(|(_, _, _, g)| *g);
    let mut preferred: Vec<(String, f64, bool)> = matched
        .into_iter()
        .filter(|(_, _, _, g)| !genai_any || *g)
        .map(|(l, v, rpm, _)| (l, v, rpm))
        .collect();
    preferred.sort_by(|a, b| {
        b.2.cmp(&a.2)
            .then_with(|| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal))
    });

    let top_rpm = preferred.iter().find(|(_, _, rpm)| *rpm).map(|(_, v, _)| *v);
    let (count, unit) = match top_rpm {
        Some(v) if v > 0.0 => (v, "RPM limit"),
        _ => (active_count as f64, "active quotas"),
    };
    let top = preferred
        .iter()
        .take(3)
        .map(|(l, v, rpm)| {
            if *rpm {
                format!("{l}: {} RPM", locale_num(*v))
            } else {
                format!("{l}: {}", locale_num(*v))
            }
        })
        .collect();

    Ok(VertexParsed { count, unit, top })
}

pub async fn vertex(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let f = |r: &str| fail(ctx, "vertex-quota", "vertex", "Vertex AI", "Vertex AI quota", r);
    let gcloud = env_any(ctx, &["GCLOUD_PATH"]).unwrap_or_else(|| "gcloud".into());
    let region = env_any(ctx, &["VERTEX_REGION", "GOOGLE_CLOUD_LOCATION"]).unwrap_or_else(|| "us-central1".into());
    if !is_safe_segment(&region) {
        return Ok(f("invalid VERTEX_REGION"));
    }

    let adc = default_adc_path(ctx).and_then(|p| read_adc_authorized_user(&p));
    let mut project = env_any(ctx, &["GOOGLE_CLOUD_PROJECT", "GCP_PROJECT", "VERTEX_PROJECT_ID"])
        .or_else(|| adc.as_ref().and_then(|a| a.quota_project_id.clone()));

    let auth_key = match &adc {
        Some(a) => format!("adc:{}", hash_key(&format!("{}:{}", a.client_id, a.refresh_token))),
        None => "cli".to_string(),
    };
    let env_qp = env_any(ctx, &["GOOGLE_CLOUD_QUOTA_PROJECT"]);
    let now = ctx.now_ms();

    // Fast cache check when project is already known from env or ADC.
    if let Some(ref proj) = project {
        let qp = env_qp.as_deref().unwrap_or(proj.as_str());
        let ckey = format!("vertex:{auth_key}:{proj}:{region}:{qp}");
        if let Some(v) = cache(&VERTEX).get(&ckey, now) {
            return Ok(v);
        }
    }

    let token = if let Some(ref a) = adc {
        match refresh_google_adc(ctx, a).await {
            Ok(t) => t,
            Err(e) => match run_cmd(&gcloud, &["auth", "application-default", "print-access-token"]).await {
                Ok(t) if !t.is_empty() => t,
                _ => match run_cmd(&gcloud, &["auth", "print-access-token"]).await {
                    Ok(t) if !t.is_empty() => t,
                    _ => return Ok(f(&describe_http_failure("Vertex OAuth", &e))),
                },
            },
        }
    } else {
        match run_cmd(&gcloud, &["auth", "application-default", "print-access-token"]).await {
            Ok(t) if !t.is_empty() => t,
            _ => match run_cmd(&gcloud, &["auth", "print-access-token"]).await {
                Ok(t) if !t.is_empty() => t,
                Ok(_) => return Ok(f("gcloud returned an empty access token")),
                Err(CmdErr::NotFound) => {
                    return Ok(f("set GOOGLE_APPLICATION_CREDENTIALS or install gcloud CLI and run gcloud auth application-default login"));
                }
                Err(CmdErr::Timeout) => return Ok(f("gcloud auth timed out")),
                Err(_) => return Ok(f("gcloud not logged in — run gcloud auth application-default login")),
            },
        }
    };

    if project.is_none() {
        if let Ok(p) = run_cmd(&gcloud, &["config", "get-value", "core/project"]).await {
            let trimmed = p.trim();
            if !trimmed.is_empty() && trimmed != "(unset)" {
                project = Some(trimmed.to_string());
            }
        }
    }

    let Some(project) = project else {
        return Ok(f("set GOOGLE_CLOUD_PROJECT (or run gcloud config set project <id>)"));
    };
    if !is_safe_segment(&project) {
        return Ok(f("invalid GOOGLE_CLOUD_PROJECT"));
    }
    let qp = env_qp.unwrap_or_else(|| project.clone());
    if !is_safe_segment(&qp) {
        return Ok(f("invalid GOOGLE_CLOUD_QUOTA_PROJECT"));
    }

    let ckey = format!("vertex:{auth_key}:{project}:{region}:{qp}");
    if let Some(v) = cache(&VERTEX).get(&ckey, now) {
        return Ok(v);
    }

    let url = format!(
        "https://serviceusage.googleapis.com/v1beta1/projects/{}/services/aiplatform.googleapis.com/consumerQuotaMetrics?pageSize=200",
        uri_encode(&project),
    );
    let req = Request::get(url)
        .header("Authorization", format!("Bearer {token}"))
        .header("x-goog-user-project", qp.as_str())
        .header("Accept", "application/json")
        .manual();

    let (value, ttl) = match ctx.http.json_meta_as_is(req, now).await {
        Ok((data, _)) => match parse_vertex_quotas(&data, &region) {
            Ok(parsed) => {
                let mut notes = format!("{project} ({region})");
                if !parsed.top.is_empty() {
                    notes.push_str(" · ");
                    notes.push_str(&parsed.top.join(" · "));
                }
                (
                    vec![info(ctx, "vertex", "vertex-quota", "Vertex AI", "Vertex AI quota", parsed.count, parsed.unit, notes)],
                    SPEND_CACHE_TTL_MS,
                )
            }
            Err(r) => (f(r), FAILURE_CACHE_TTL_MS),
        },
        Err(e) => (f(&describe_http_failure("Vertex AI", &e)), failure_ttl_ms(&e)),
    };
    cache(&VERTEX).set(&ckey, value.clone(), now + ttl);
    Ok(value)
}

// ---------------------------------------------------------------- Azure OpenAI

static AZURE: OnceLock<TtlCache<Vec<Bucket>>> = OnceLock::new();

fn valid_https_endpoint(raw: &str) -> Option<String> {
    let u = Url::parse(raw.trim()).ok()?;
    if u.scheme() != "https"
        || u.host_str().is_none()
        || !u.username().is_empty()
        || u.password().is_some()
        || u.query().is_some()
        || u.fragment().is_some()
    {
        return None;
    }
    Some(u.as_str().trim_end_matches('/').to_string())
}

fn same_origin(candidate: &str, base: &str) -> bool {
    let (Ok(c), Ok(b)) = (Url::parse(candidate), Url::parse(base)) else {
        return false;
    };
    c.scheme() == "https"
        && b.scheme() == "https"
        && c.username().is_empty()
        && c.password().is_none()
        && c.host_str().is_some()
        && c.host_str().map(|h| h.to_ascii_lowercase()) == b.host_str().map(|h| h.to_ascii_lowercase())
        && c.port_or_known_default() == b.port_or_known_default()
}

#[derive(Debug, PartialEq)]
struct AzureParsed {
    allocated_ktpm: f64,
    total_limit_ktpm: f64,
    model_count: usize,
    top: Vec<String>,
}

fn parse_azure_usages(pages: &[Value], model_filter: Option<&str>) -> Result<AzureParsed, &'static str> {
    let filter_l = model_filter
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase());
    let mut saw_value = false;
    let mut items: Vec<(String, f64, f64)> = Vec::new(); // (label, current, limit)

    for page in pages {
        let Some(vals) = page.get("value").and_then(Value::as_array) else {
            continue;
        };
        saw_value = true;
        for entry in vals {
            let name_val = entry
                .get("name")
                .and_then(|n| n.get("value"))
                .and_then(Value::as_str)
                .unwrap_or("");
            if !name_val.starts_with("OpenAI.") {
                continue;
            }
            let localized = entry
                .get("name")
                .and_then(|n| n.get("localizedValue"))
                .and_then(Value::as_str)
                .unwrap_or("");
            if let Some(ref f) = filter_l {
                if !name_val.to_ascii_lowercase().contains(f) && !localized.to_ascii_lowercase().contains(f) {
                    continue;
                }
            }
            let limit = entry.get("limit").and_then(strict_number).unwrap_or(0.0);
            if limit <= 0.0 {
                continue;
            }
            let cur = entry.get("currentValue").and_then(strict_number).unwrap_or(0.0).max(0.0);
            let short = name_val.strip_prefix("OpenAI.").unwrap_or(name_val).to_string();
            items.push((short, cur, limit));
        }
    }

    if !saw_value {
        return Err("Azure usages response missing value array (shape changed)");
    }
    if items.is_empty() {
        return Err("no OpenAI TPM quotas matched in this region");
    }

    let allocated: f64 = items.iter().map(|(_, c, _)| *c).sum();
    let total_limit: f64 = items.iter().map(|(_, _, l)| *l).sum();
    items.sort_by(|a, b| {
        let a_used = a.1 > 0.0;
        let b_used = b.1 > 0.0;
        b_used
            .cmp(&a_used)
            .then_with(|| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal))
            .then_with(|| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal))
    });
    let top = items
        .iter()
        .take(5)
        .map(|(m, c, l)| format!("{m}: {}/{} kTPM", locale_num(*c), locale_num(*l)))
        .collect();

    Ok(AzureParsed {
        allocated_ktpm: round_money(allocated, 1),
        total_limit_ktpm: round_money(total_limit, 1),
        model_count: items.len(),
        top,
    })
}

async fn azure_sp_token(ctx: &Ctx, tenant: &str, client_id: &str, client_secret: &str, mgmt: &str) -> Result<String, Error> {
    let scope = format!("{mgmt}/.default");
    let form = format!(
        "grant_type=client_credentials&client_id={}&client_secret={}&scope={}",
        uri_encode(client_id),
        uri_encode(client_secret),
        uri_encode(&scope),
    );
    let url = format!("https://login.microsoftonline.com/{}/oauth2/v2.0/token", uri_encode(tenant));
    let req = Request::post(url, Body::Form(form))
        .header("Accept", "application/json")
        .manual();
    let (data, _) = ctx.http.json_meta_as_is(req, ctx.now_ms()).await?;
    data.get("access_token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or_else(|| Error::msg("Azure OAuth response missing access_token"))
}

pub async fn azure_openai(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let f = |r: &str| fail(ctx, "azure-openai-quota", "azure-openai", "Azure OpenAI", "Regional TPM quota", r);
    let mgmt_raw = env_any(ctx, &["AZURE_MANAGEMENT_ENDPOINT"]).unwrap_or_else(|| "https://management.azure.com".into());
    let Some(mgmt) = valid_https_endpoint(&mgmt_raw) else {
        return Ok(f("invalid AZURE_MANAGEMENT_ENDPOINT (must be https without credentials/query)"));
    };
    let location = env_any(ctx, &["AZURE_OPENAI_LOCATION", "AZURE_LOCATION"]).unwrap_or_else(|| "eastus".into());
    if !is_safe_segment(&location) {
        return Ok(f("invalid AZURE_OPENAI_LOCATION"));
    }
    let model_filter = env_any(ctx, &["AZURE_OPENAI_MODEL"]);
    let env_sub = env_any(ctx, &["AZURE_SUBSCRIPTION_ID"]);

    let tenant = env_any(ctx, &["AZURE_TENANT_ID"]);
    let client_id = env_any(ctx, &["AZURE_CLIENT_ID"]);
    let client_secret = env_any(ctx, &["AZURE_CLIENT_SECRET"]);
    let has_sp = tenant.is_some() && client_id.is_some() && client_secret.is_some();

    let auth_key = if has_sp {
        format!(
            "sp:{}",
            hash_key(&format!(
                "{}:{}:{}",
                tenant.as_deref().unwrap_or(""),
                client_id.as_deref().unwrap_or(""),
                client_secret.as_deref().unwrap_or("")
            ))
        )
    } else {
        "cli".to_string()
    };
    let now = ctx.now_ms();
    if let Some(ref sub) = env_sub {
        let ckey = format!("azure:{auth_key}:{mgmt}:{sub}:{location}:{}", model_filter.as_deref().unwrap_or(""));
        if let Some(v) = cache(&AZURE).get(&ckey, now) {
            return Ok(v);
        }
    }

    let (token, az_sub) = if has_sp {
        let t = tenant.unwrap();
        if !is_safe_segment(&t) {
            return Ok(f("invalid AZURE_TENANT_ID"));
        }
        match azure_sp_token(ctx, &t, &client_id.unwrap(), &client_secret.unwrap(), &mgmt).await {
            Ok(tok) => (tok, None),
            Err(e) => return Ok(f(&describe_http_failure("Azure OAuth", &e))),
        }
    } else {
        let az = env_any(ctx, &["AZ_PATH"]).unwrap_or_else(|| "az".into());
        let resource = format!("{mgmt}/");
        match run_cmd(&az, &["account", "get-access-token", "--resource", &resource, "-o", "json"]).await {
            Ok(out) => {
                let Ok(v) = llmquota_core::jsparse::parse(&out) else {
                    return Ok(f("az CLI returned invalid JSON"));
                };
                let Some(tok) = v.get("accessToken").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) else {
                    return Ok(f("az CLI response missing accessToken"));
                };
                let sub = v.get("subscription").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
                (tok.to_string(), sub)
            }
            Err(CmdErr::NotFound) => {
                return Ok(f("set AZURE_TENANT_ID/AZURE_CLIENT_ID/AZURE_CLIENT_SECRET or install az CLI and run az login"));
            }
            Err(CmdErr::Timeout) => return Ok(f("az CLI timed out")),
            Err(_) => return Ok(f("az CLI not logged in — run az login")),
        }
    };

    let Some(sub) = env_sub.or(az_sub) else {
        return Ok(f("set AZURE_SUBSCRIPTION_ID"));
    };
    if !is_safe_segment(&sub) {
        return Ok(f("invalid AZURE_SUBSCRIPTION_ID"));
    }

    let ckey = format!("azure:{auth_key}:{mgmt}:{sub}:{location}:{}", model_filter.as_deref().unwrap_or(""));
    if let Some(v) = cache(&AZURE).get(&ckey, now) {
        return Ok(v);
    }

    let mut next_url = format!(
        "{mgmt}/subscriptions/{}/providers/Microsoft.CognitiveServices/locations/{}/usages?api-version=2024-10-01",
        uri_encode(&sub),
        uri_encode(&location),
    );
    let mut pages = Vec::new();
    for _ in 0..MAX_PAGES {
        let req = Request::get(next_url.as_str())
            .header("Authorization", format!("Bearer {token}"))
            .header("Accept", "application/json")
            .manual();
        match ctx.http.json_meta_as_is(req, now).await {
            Ok((data, _)) => {
                let nl = data
                    .get("nextLink")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
                pages.push(data);
                match nl {
                    Some(u) if same_origin(&u, &mgmt) => next_url = u,
                    _ => break,
                }
            }
            Err(e) => {
                let value = f(&describe_http_failure("Azure OpenAI", &e));
                cache(&AZURE).set(&ckey, value.clone(), now + failure_ttl_ms(&e));
                return Ok(value);
            }
        }
    }

    let (value, ttl) = match parse_azure_usages(&pages, model_filter.as_deref()) {
        Ok(parsed) => {
            let notes = format!(
                "{location} · {} models · {} kTPM limit · {}",
                parsed.model_count,
                locale_num(parsed.total_limit_ktpm),
                parsed.top.join(" · ")
            );
            (
                vec![info(
                    ctx,
                    "azure-openai",
                    "azure-openai-quota",
                    "Azure OpenAI",
                    "Regional TPM quota",
                    parsed.allocated_ktpm,
                    "kTPM allocated",
                    notes,
                )],
                SPEND_CACHE_TTL_MS,
            )
        }
        Err(r) => (f(r), FAILURE_CACHE_TTL_MS),
    };
    cache(&AZURE).set(&ckey, value.clone(), now + ttl);
    Ok(value)
}

// ---------------------------------------------------------------- AWS Bedrock

static BEDROCK: OnceLock<TtlCache<Vec<Bucket>>> = OnceLock::new();

#[derive(Clone, Debug, PartialEq)]
struct AwsCreds {
    access_key: String,
    secret_key: String,
    session_token: Option<String>,
}

fn parse_aws_ini(content: &str, profile: &str) -> Option<AwsCreds> {
    let target = profile.trim();
    let mut in_section = false;
    let mut ak: Option<String> = None;
    let mut sk: Option<String> = None;
    let mut tok: Option<String> = None;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let name = line[1..line.len() - 1].trim();
            let normalized = name.strip_prefix("profile ").map(str::trim).unwrap_or(name);
            in_section = name == target || normalized == target;
            continue;
        }
        if !in_section {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        let val = v.trim();
        if val.is_empty() {
            continue;
        }
        match key.as_str() {
            "aws_access_key_id" => ak = Some(val.to_string()),
            "aws_secret_access_key" => sk = Some(val.to_string()),
            "aws_session_token" => tok = Some(val.to_string()),
            _ => {}
        }
    }

    Some(AwsCreds {
        access_key: ak?,
        secret_key: sk?,
        session_token: tok,
    })
}

fn load_aws_creds(ctx: &Ctx) -> Option<AwsCreds> {
    if let (Some(ak), Some(sk)) = (env_any(ctx, &["AWS_ACCESS_KEY_ID"]), env_any(ctx, &["AWS_SECRET_ACCESS_KEY"])) {
        return Some(AwsCreds {
            access_key: ak,
            secret_key: sk,
            session_token: env_any(ctx, &["AWS_SESSION_TOKEN"]),
        });
    }
    let path = env_any(ctx, &["AWS_SHARED_CREDENTIALS_FILE"])
        .map(PathBuf::from)
        .unwrap_or_else(|| ctx.home.join(".aws").join("credentials"));
    let profile = env_any(ctx, &["AWS_PROFILE"]).unwrap_or_else(|| "default".into());
    let content = std::fs::read_to_string(path).ok()?;
    parse_aws_ini(&content, &profile)
}

#[derive(Debug, PartialEq)]
struct BedrockParsed {
    count: f64,
    unit: &'static str,
    top: Vec<String>,
}

fn parse_bedrock_quotas(pages: &[Value]) -> Result<BedrockParsed, &'static str> {
    let mut saw_array = false;
    let mut items: Vec<(String, f64, bool)> = Vec::new(); // (name, value, is_tpm)

    for page in pages {
        let Some(quotas) = page.get("Quotas").and_then(Value::as_array) else {
            continue;
        };
        saw_array = true;
        for q in quotas {
            let name = q.get("QuotaName").and_then(Value::as_str).unwrap_or("").trim();
            let Some(val) = q.get("Value").and_then(strict_number) else {
                continue;
            };
            if name.is_empty() || val <= 0.0 {
                continue;
            }
            let lower = name.to_ascii_lowercase();
            let is_tpm = lower.contains("tokens per minute") || lower.contains("tpm");
            let short: String = name.chars().take(52).collect();
            items.push((short, val, is_tpm));
        }
    }

    if !saw_array {
        return Err("AWS Service Quotas response missing Quotas array (shape changed)");
    }
    if items.is_empty() {
        return Err("no active AWS Bedrock quotas found in this region");
    }

    let active_count = items.len();
    items.sort_by(|a, b| {
        b.2.cmp(&a.2)
            .then_with(|| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal))
    });
    let top_tpm = items.iter().find(|(_, _, tpm)| *tpm).map(|(_, v, _)| *v);
    let (count, unit) = match top_tpm {
        Some(v) if v > 0.0 => (v, "TPM limit"),
        _ => (active_count as f64, "active quotas"),
    };
    let top = items
        .iter()
        .take(3)
        .map(|(n, v, _)| format!("{n}: {}", locale_num(*v)))
        .collect();

    Ok(BedrockParsed { count, unit, top })
}

fn parse_cloudwatch_invocations(data: &Value) -> Option<f64> {
    let datapoints = data
        .get("GetMetricStatisticsResponse")
        .and_then(|r| r.get("GetMetricStatisticsResult"))
        .and_then(|r| r.get("Datapoints"))
        .or_else(|| data.get("Datapoints"))
        .and_then(Value::as_array)?;
    let mut sum = 0.0;
    let mut any = false;
    for dp in datapoints {
        if let Some(s) = dp.get("Sum").and_then(strict_number).filter(|n| *n >= 0.0) {
            sum += s;
            any = true;
        }
    }
    any.then_some(sum)
}

async fn fetch_bedrock_cloudwatch(
    ctx: &Ctx,
    creds: &AwsCreds,
    region: &str,
    domain: &str,
    now: i64,
    ymd: &str,
    amz_date: &str,
) -> Option<f64> {
    let cw_host = format!("monitoring.{region}.{domain}");
    let content_type = "application/x-www-form-urlencoded;charset=UTF-8";
    let start = utc_rfc3339_sec(now - 86_400_000);
    let end = utc_rfc3339_sec(now);
    let form = format!(
        "Action=GetMetricStatistics&Version=2010-08-01&Namespace=AWS%2FBedrock&MetricName=Invocations&Statistics.member.1=Sum&Period=86400&StartTime={}&EndTime={}",
        uri_encode(&start),
        uri_encode(&end),
    );
    let mut sign_headers: Vec<(&str, &str)> = vec![
        ("content-type", content_type),
        ("host", &cw_host),
        ("x-amz-date", amz_date),
    ];
    if let Some(tok) = creds.session_token.as_deref() {
        sign_headers.push(("x-amz-security-token", tok));
    }
    let auth = aws_sigv4(
        "POST",
        "/",
        "",
        &sign_headers,
        form.as_bytes(),
        amz_date,
        ymd,
        region,
        "monitoring",
        &creds.access_key,
        &creds.secret_key,
    );
    let mut req = Request::post(format!("https://{cw_host}/"), Body::Form(form))
        .header("Host", cw_host.as_str())
        .header("Content-Type", content_type)
        .header("X-Amz-Date", amz_date)
        .header("Authorization", auth)
        .header("Accept", "application/json")
        .manual();
    if let Some(tok) = creds.session_token.as_deref() {
        req = req.header("X-Amz-Security-Token", tok);
    }
    let (data, _) = ctx.http.json_meta_as_is(req, now).await.ok()?;
    parse_cloudwatch_invocations(&data)
}

pub async fn bedrock(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let f = |r: &str| fail(ctx, "bedrock-quota", "bedrock", "AWS Bedrock", "Bedrock quotas", r);
    let Some(creds) = load_aws_creds(ctx) else {
        return Ok(f("set AWS_ACCESS_KEY_ID and AWS_SECRET_ACCESS_KEY (or configure ~/.aws/credentials)"));
    };
    let region = env_any(ctx, &["AWS_REGION", "AWS_DEFAULT_REGION"]).unwrap_or_else(|| "us-east-1".into());
    if !is_safe_segment(&region) {
        return Ok(f("invalid AWS_REGION"));
    }
    let cw_enabled = is_flag_on(ctx, "BEDROCK_CLOUDWATCH");
    let now = ctx.now_ms();
    let ckey = format!(
        "bedrock:{}:{region}:{cw_enabled}",
        hash_key(&format!(
            "{}:{}:{}",
            creds.access_key,
            creds.secret_key,
            creds.session_token.as_deref().unwrap_or("")
        ))
    );
    if let Some(v) = cache(&BEDROCK).get(&ckey, now) {
        return Ok(v);
    }

    let domain = if region.starts_with("cn-") { "amazonaws.com.cn" } else { "amazonaws.com" };
    let host = format!("servicequotas.{region}.{domain}");
    let content_type = "application/x-amz-json-1.1";
    let target = "AWSServiceQuotasV20190624.ListServiceQuotas";
    let (ymd, amz_date, _, _) = utc_parts(now);

    let mut pages = Vec::new();
    let mut next_token: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let body_str = match &next_token {
            Some(tok) => json!({ "ServiceCode": "bedrock", "MaxResults": 100, "NextToken": tok }).to_string(),
            None => r#"{"ServiceCode":"bedrock","MaxResults":100}"#.to_string(),
        };
        let mut sign_headers: Vec<(&str, &str)> = vec![
            ("content-type", content_type),
            ("host", &host),
            ("x-amz-date", &amz_date),
            ("x-amz-target", target),
        ];
        if let Some(tok) = creds.session_token.as_deref() {
            sign_headers.push(("x-amz-security-token", tok));
        }
        let auth = aws_sigv4(
            "POST",
            "/",
            "",
            &sign_headers,
            body_str.as_bytes(),
            &amz_date,
            &ymd,
            &region,
            "servicequotas",
            &creds.access_key,
            &creds.secret_key,
        );
        let mut req = Request::post(format!("https://{host}/"), Body::Text(body_str))
            .header("Host", host.as_str())
            .header("Content-Type", content_type)
            .header("X-Amz-Date", amz_date.as_str())
            .header("X-Amz-Target", target)
            .header("Authorization", auth)
            .header("Accept", "application/json")
            .manual();
        if let Some(tok) = creds.session_token.as_deref() {
            req = req.header("X-Amz-Security-Token", tok);
        }
        match ctx.http.json_meta_as_is(req, now).await {
            Ok((data, _)) => {
                next_token = data
                    .get("NextToken")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
                pages.push(data);
                if next_token.is_none() {
                    break;
                }
            }
            Err(e) => {
                let value = f(&describe_http_failure("AWS Bedrock", &e));
                cache(&BEDROCK).set(&ckey, value.clone(), now + failure_ttl_ms(&e));
                return Ok(value);
            }
        }
    }

    let invocations = if cw_enabled {
        fetch_bedrock_cloudwatch(ctx, &creds, &region, domain, now, &ymd, &amz_date).await
    } else {
        None
    };

    let (value, ttl) = match parse_bedrock_quotas(&pages) {
        Ok(parsed) => {
            let mut notes = format!("{region} · {}", parsed.top.join(" · "));
            if let Some(inv) = invocations {
                notes.push_str(&format!(" · {} invocations (24h)", locale_num(inv)));
            }
            (
                vec![info(ctx, "bedrock", "bedrock-quota", "AWS Bedrock", "Bedrock quotas", parsed.count, parsed.unit, notes)],
                SPEND_CACHE_TTL_MS,
            )
        }
        Err(r) => (f(r), FAILURE_CACHE_TTL_MS),
    };
    cache(&BEDROCK).set(&ckey, value.clone(), now + ttl);
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vertex_quota_parser_prefers_matching_region_rpm() {
        let data = json!({
            "metrics": [
                {
                    "metric": "aiplatform.googleapis.com/generate_content_requests_per_minute_per_project_per_base_model",
                    "displayName": "Generate content RPM",
                    "consumerQuotaLimits": [{
                        "unit": "1/min/{project}/{region}/{base_model}",
                        "quotaBuckets": [
                            { "dimensions": { "region": "europe-west1" }, "effectiveLimit": "999" },
                            { "dimensions": { "region": "us-central1" }, "effectiveLimit": "60" },
                            { "dimensions": { "region": "us-central1" }, "effectiveLimit": "120" },
                            { "dimensions": { "region": "us-central1" }, "effectiveLimit": "-1" }
                        ]
                    }]
                }
            ]
        });
        let p = parse_vertex_quotas(&data, "us-central1").unwrap();
        assert_eq!(p.count, 120.0);
        assert_eq!(p.unit, "RPM limit");
        assert!(p.top[0].contains("120 RPM"));
        assert!(parse_vertex_quotas(&json!({}), "us-central1").is_err());
    }

    #[test]
    fn azure_usages_parser_filters_openai_and_model() {
        let pages = vec![json!({
            "value": [
                { "name": { "value": "OpenAI.Standard.gpt-4o", "localizedValue": "GPT-4o" }, "currentValue": 50, "limit": 100 },
                { "name": { "value": "OpenAI.GlobalStandard.gpt-4o-mini", "localizedValue": "GPT-4o Mini" }, "currentValue": 0, "limit": 200 },
                { "name": { "value": "FormRecognizer.Accounts", "localizedValue": "FR" }, "currentValue": 1, "limit": 20 }
            ]
        })];
        let all = parse_azure_usages(&pages, None).unwrap();
        assert_eq!(all.allocated_ktpm, 50.0);
        assert_eq!(all.total_limit_ktpm, 300.0);
        assert_eq!(all.model_count, 2);
        assert!(all.top[0].starts_with("Standard.gpt-4o: 50/100 kTPM"));

        let filtered = parse_azure_usages(&pages, Some("mini")).unwrap();
        assert_eq!(filtered.model_count, 1);
        assert_eq!(filtered.total_limit_ktpm, 200.0);
    }

    #[test]
    fn azure_origin_and_endpoint_validation() {
        assert!(valid_https_endpoint("https://management.azure.com/").is_some());
        assert!(valid_https_endpoint("http://management.azure.com").is_none());
        assert!(valid_https_endpoint("https://user:pass@management.azure.com").is_none());
        assert!(valid_https_endpoint("https://management.azure.com?x=1").is_none());
        assert!(same_origin("https://management.azure.com/next?sk=1", "https://management.azure.com"));
        assert!(!same_origin("https://evil.example/next", "https://management.azure.com"));
    }

    #[test]
    fn aws_ini_parser_reads_profile_and_token() {
        let ini = "
# comment
[default]
aws_access_key_id = AKDEFAULT
aws_secret_access_key = SKDEFAULT

[work]
aws_access_key_id = AKWORK
aws_secret_access_key = SKWORK
aws_session_token = TOKWORK
";
        let d = parse_aws_ini(ini, "default").unwrap();
        assert_eq!(d.access_key, "AKDEFAULT");
        assert_eq!(d.session_token, None);

        let w = parse_aws_ini(ini, "work").unwrap();
        assert_eq!(w.access_key, "AKWORK");
        assert_eq!(w.secret_key, "SKWORK");
        assert_eq!(w.session_token.as_deref(), Some("TOKWORK"));
    }

    #[test]
    fn bedrock_quotas_and_cloudwatch_parsers() {
        let pages = vec![json!({
            "Quotas": [
                { "QuotaName": "Cross-region model inference requests per minute for Claude", "Value": 100 },
                { "QuotaName": "Cross-region model inference tokens per minute for Claude", "Value": 400000 },
                { "QuotaName": "Zero quota", "Value": 0 }
            ]
        })];
        let p = parse_bedrock_quotas(&pages).unwrap();
        assert_eq!(p.count, 400_000.0);
        assert_eq!(p.unit, "TPM limit");

        let wrapped = json!({
            "GetMetricStatisticsResponse": {
                "GetMetricStatisticsResult": {
                    "Datapoints": [{ "Sum": 12.0 }, { "Sum": 30.0 }]
                }
            }
        });
        let unwrapped = json!({ "Datapoints": [{ "Sum": 7 }] });
        assert_eq!(parse_cloudwatch_invocations(&wrapped), Some(42.0));
        assert_eq!(parse_cloudwatch_invocations(&unwrapped), Some(7.0));
        assert_eq!(parse_cloudwatch_invocations(&json!({ "Datapoints": [] })), None);
    }
}
