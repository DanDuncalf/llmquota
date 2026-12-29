//! Read-only local provider discovery.
//!
//! Inspects credential file existence, env var presence (including numbered
//! multi-account keys `_1..=_9`), local CLI/IDE config directories, recent
//! snapshot log activity, and optional loopback ports. Never reads or returns
//! secret values, account emails, or full filesystem paths.

use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetectedProvider {
    pub id: String,
    pub confidence: &'static str, // "high" | "medium"
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscoverReport {
    pub needs_onboarding: bool,
    pub detected: Vec<DetectedProvider>,
}

fn env_nonempty(env: &HashMap<String, String>, key: &str) -> bool {
    env.get(key).is_some_and(|v| !v.trim().is_empty())
}

/// Checks `base` and numbered multi-account variants `base_1..=base_9`.
fn has_env(env: &HashMap<String, String>, base: &str) -> bool {
    if env_nonempty(env, base) {
        return true;
    }
    (1..=9).any(|n| env_nonempty(env, &format!("{base}_{n}")))
}

fn path_env_or(env: &HashMap<String, String>, key: &str, default: PathBuf) -> PathBuf {
    env.get(key)
        .map(|v| v.trim())
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or(default)
}

fn nonempty_file(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() > 0)
}

fn is_dir(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.is_dir())
}

fn loopback_open(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&addr, Duration::from_millis(50)).is_ok()
}

fn has_user_card_overrides(data: &Path) -> bool {
    let Ok(rd) = std::fs::read_dir(data.join("cards")) else {
        return false;
    };
    rd.flatten().any(|entry| {
        let p = entry.path();
        p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("json"))
    })
}

fn gemini_profiles_have_creds(root: &Path) -> bool {
    let Ok(rd) = std::fs::read_dir(root) else {
        return false;
    };
    rd.flatten().any(|entry| {
        let p = entry.path();
        p.is_dir() && nonempty_file(&p.join(".gemini").join("oauth_creds.json"))
    })
}

fn app_config_dirs(env: &HashMap<String, String>, home: &Path, app: &str) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(appdata) = env.get("APPDATA").map(|s| s.trim()).filter(|s| !s.is_empty()) {
        dirs.push(PathBuf::from(appdata).join(app));
    }
    dirs.push(home.join("Library").join("Application Support").join(app));
    dirs.push(home.join(".config").join(app));
    dirs
}

/// Detect which providers appear to be installed, configured, or recently used
/// on this machine. Deduplicates by provider `id`, keeping the first
/// (highest-confidence) signal.
pub fn discover(
    env: &HashMap<String, String>,
    home: &Path,
    data: &Path,
    state: Option<&Value>,
    probe_loopback: bool,
) -> DiscoverReport {
    let needs_onboarding = !data.join("onboarding-done").exists() && !has_user_card_overrides(data);

    let mut seen: HashSet<String> = HashSet::new();
    let mut detected: Vec<DetectedProvider> = Vec::new();
    let mut add = |id: &str, confidence: &'static str, reason: String| {
        if seen.insert(id.to_string()) {
            detected.push(DetectedProvider {
                id: id.to_string(),
                confidence,
                reason,
            });
        }
    };

    // 1. CLI / IDE sign-ins & tokens.
    let claude_creds = path_env_or(env, "CLAUDE_CREDENTIALS_PATH", home.join(".claude").join(".credentials.json"));
    if nonempty_file(&claude_creds) {
        add("anthropic", "high", "Claude Code sign-in".into());
    } else if env_nonempty(env, "CLAUDE_CODE_OAUTH_TOKEN") || env_nonempty(env, "CLAUDE_SESSION_KEY") {
        add("anthropic", "high", "Claude token set".into());
    }

    let codex_auth = path_env_or(env, "CODEX_AUTH_PATH", home.join(".codex").join("auth.json"));
    if nonempty_file(&codex_auth) {
        add("openai", "high", "Codex sign-in".into());
    } else if env_nonempty(env, "OPENAI_SESSION_TOKEN") {
        add("openai", "high", "OPENAI_SESSION_TOKEN set".into());
    }

    let gemini_root = path_env_or(env, "GEMINI_PROFILE_ROOT", home.join(".gemini-profiles"));
    if env_nonempty(env, "GEMINI_CLI_HOMES")
        || gemini_profiles_have_creds(&gemini_root)
        || nonempty_file(&home.join(".gemini").join("oauth_creds.json"))
        || is_dir(&home.join(".gemini").join("antigravity-cli"))
    {
        add("gemini", "high", "Antigravity / Gemini sign-in".into());
    }

    if nonempty_file(&home.join(".kimi").join("credentials").join("kimi-code.json"))
        || nonempty_file(&home.join(".kimi-code").join("credentials").join("kimi-code.json"))
        || nonempty_file(&home.join(".kimi").join("credentials").join("kimi-web.json"))
    {
        add("moonshot", "high", "Kimi sign-in".into());
    } else if has_env(env, "KIMI_API_KEY")
        || has_env(env, "MOONSHOT_API_KEY")
        || env_nonempty(env, "KIMI_WEB_TOKEN")
        || env_nonempty(env, "KIMI_WEB_REFRESH_TOKEN")
    {
        add("moonshot", "high", "Kimi key set".into());
    }

    let gh_linux = home.join(".config").join("gh").join("hosts.yml");
    let gh_win = env
        .get("APPDATA")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|a| PathBuf::from(a).join("GitHub CLI").join("hosts.yml"));
    if nonempty_file(&gh_linux) || gh_win.as_deref().is_some_and(nonempty_file) {
        add("github-copilot", "high", "GitHub CLI sign-in".into());
    }

    if nonempty_file(&home.join(".qwen").join("settings.json")) {
        add("qwen", "high", "Qwen CLI config".into());
    }

    let grok_auth = path_env_or(env, "GROK_AUTH_PATH", home.join(".grok").join("auth.json"));
    if env_nonempty(env, "GROK_OAUTH_TOKEN") || nonempty_file(&grok_auth) {
        add("xai", "high", "Grok CLI sign-in".into());
    }

    if env_nonempty(env, "CURSOR_API_KEY") || env_nonempty(env, "CURSOR_COOKIE") {
        add("cursor", "high", "Cursor credential set".into());
    } else if app_config_dirs(env, home, "Cursor").iter().any(|d| is_dir(d)) {
        add("cursor", "medium", "Cursor installed — add CURSOR_API_KEY".into());
    }

    let mut windsurf_dirs = vec![home.join(".codeium").join("windsurf")];
    windsurf_dirs.extend(app_config_dirs(env, home, "Windsurf"));
    if env_nonempty(env, "WINDSURF_API_KEY") {
        add("windsurf", "high", "WINDSURF_API_KEY set".into());
    } else if windsurf_dirs.iter().any(|d| is_dir(d)) {
        add("windsurf", "medium", "Windsurf installed — add WINDSURF_API_KEY".into());
    }

    if env_nonempty(env, "KIRO_API_KEY") {
        add("kiro", "high", "KIRO_API_KEY set".into());
    } else if is_dir(&home.join(".kiro")) {
        add("kiro", "medium", "Kiro installed — add KIRO_API_KEY".into());
    }

    if env_nonempty(env, "TRAE_ACCESS_TOKEN") || env_nonempty(env, "TRAE_COOKIE") {
        add("trae", "high", "Trae credential set".into());
    } else if app_config_dirs(env, home, "Trae").iter().any(|d| is_dir(d)) {
        add("trae", "medium", "Trae installed — add TRAE_ACCESS_TOKEN".into());
    }

    if env_nonempty(env, "GEMINI_WEB_COOKIE") {
        add("gemini-app", "high", "GEMINI_WEB_COOKIE set".into());
    }
    if env_nonempty(env, "PERPLEXITY_SESSION_TOKEN") || env_nonempty(env, "PERPLEXITY_COOKIE") {
        add("perplexity", "high", "Perplexity cookie set".into());
    }
    if env_nonempty(env, "GROQ_SESSION_TOKEN") || env_nonempty(env, "GROQ_COOKIE") || env_nonempty(env, "GROQ_SESSION_JWT") {
        add("groq", "high", "Groq console session set".into());
    }
    if env_nonempty(env, "MISTRAL_COOKIE") || env_nonempty(env, "MISTRAL_API_KEY") {
        add("mistral", "high", "Mistral credential set".into());
    }
    if env_nonempty(env, "REPLICATE_COOKIE") {
        add("replicate", "high", "Replicate cookie set".into());
    }
    if env_nonempty(env, "SILICONFLOW_COOKIE") {
        add("siliconflow", "high", "SiliconFlow cookie set".into());
    }

    // 2. API-key providers (scraper-backed, high confidence).
    const SCRAPER_KEYS: &[(&str, &str)] = &[
        ("deepinfra", "DEEPINFRA_API_KEY"),
        ("deepseek", "DEEPSEEK_API_KEY"),
        ("minimax", "MINIMAX_API_KEY"),
        ("openrouter", "OPENROUTER_API_KEY"),
        ("zai", "ZAI_API_KEY"),
        ("novita", "NOVITA_API_KEY"),
        ("hyperbolic", "HYPERBOLIC_API_KEY"),
        ("together", "TOGETHER_API_KEY"),
        ("fireworks", "FIREWORKS_API_KEY"),
        ("huggingface", "HF_TOKEN"),
        ("opencode-zen", "OPENCODE_API_KEY"),
        ("vercel-ai", "AI_GATEWAY_API_KEY"),
        ("ollama-cloud", "OLLAMA_API_KEY"),
        ("chutes", "CHUTES_API_KEY"),
        ("requesty", "REQUESTY_API_KEY"),
    ];
    for (id, var) in SCRAPER_KEYS {
        if has_env(env, var) {
            add(id, "high", format!("{var} set"));
        }
    }

    // Scraperless / incomplete-auth env keys (medium confidence).
    const TEMPLATE_KEYS: &[(&str, &str, &str)] = &[
        ("groq", "GROQ_API_KEY", "GROQ_API_KEY set — add GROQ_SESSION_TOKEN for console spend"),
        ("cerebras", "CEREBRAS_API_KEY", "CEREBRAS_API_KEY set"),
        ("cohere", "COHERE_API_KEY", "COHERE_API_KEY set"),
        ("replicate", "REPLICATE_API_TOKEN", "REPLICATE_API_TOKEN set — add REPLICATE_COOKIE for billing"),
        ("google", "GOOGLE_API_KEY", "GOOGLE_API_KEY set"),
        ("google", "GEMINI_API_KEY", "GEMINI_API_KEY set"),
        ("sambanova", "SAMBANOVA_API_KEY", "SAMBANOVA_API_KEY set"),
        ("nebius", "NEBIUS_API_KEY", "NEBIUS_API_KEY set"),
        ("lambda", "LAMBDA_API_KEY", "LAMBDA_API_KEY set"),
        ("siliconflow", "SILICONFLOW_API_KEY", "SILICONFLOW_API_KEY set — use SILICONFLOW_COOKIE for wallet"),
    ];
    for (id, var, reason) in TEMPLATE_KEYS {
        if has_env(env, var) {
            add(id, "medium", (*reason).into());
        }
    }

    // Cloud credentials & CLI configs.
    let adc_unix = home.join(".config").join("gcloud").join("application_default_credentials.json");
    let adc_win = env
        .get("APPDATA")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|a| PathBuf::from(a).join("gcloud").join("application_default_credentials.json"));
    if env_nonempty(env, "GOOGLE_APPLICATION_CREDENTIALS")
        || nonempty_file(&adc_unix)
        || adc_win.as_deref().is_some_and(nonempty_file)
    {
        add("vertex", "high", "gcloud ADC found".into());
    }
    if env_nonempty(env, "AZURE_CLIENT_ID") && env_nonempty(env, "AZURE_TENANT_ID") && env_nonempty(env, "AZURE_CLIENT_SECRET") {
        add("azure-openai", "high", "Azure service principal set".into());
    } else if is_dir(&home.join(".azure")) {
        add("azure-openai", "medium", "Azure CLI config found".into());
    }
    if env_nonempty(env, "AWS_ACCESS_KEY_ID") || nonempty_file(&home.join(".aws").join("credentials")) {
        add("bedrock", "high", "AWS credentials found".into());
    }
    if env_nonempty(env, "VOLCENGINE_ACCESS_KEY_ID") || env_nonempty(env, "VOLC_ACCESSKEY") {
        add("volcengine", "high", "Volcengine AK/SK set".into());
    }
    if env_nonempty(env, "TENCENTCLOUD_SECRET_ID") || env_nonempty(env, "TENCENT_SECRET_ID") {
        add("hunyuan", "high", "Tencent Cloud AK/SK set".into());
    }
    if env_nonempty(env, "BAIDU_ACCESS_KEY") || env_nonempty(env, "BCE_ACCESS_KEY") || env_nonempty(env, "QIANFAN_ACCESS_KEY") {
        add("baidu", "high", "Baidu BCE AK/SK set".into());
    }

    // 3. Local runtimes (high confidence).
    if env_nonempty(env, "LLAMA_CPP_BASE_URL") {
        add("llama-cpp", "high", "LLAMA_CPP_BASE_URL set".into());
    } else if probe_loopback && loopback_open(8080) {
        add("llama-cpp", "high", "Local server on :8080".into());
    }

    if env_nonempty(env, "OLLAMA_HOST") {
        add("ollama", "high", "OLLAMA_HOST set".into());
    } else if probe_loopback && loopback_open(11434) {
        add("ollama", "high", "Ollama running on :11434".into());
    }

    if env_nonempty(env, "LMSTUDIO_BASE_URL") || env_nonempty(env, "LM_STUDIO_BASE_URL") {
        add("lmstudio", "high", "LMSTUDIO_BASE_URL set".into());
    } else if probe_loopback && loopback_open(1234) {
        add("lmstudio", "high", "LM Studio running on :1234".into());
    }

    // 4. Recent local log activity (medium confidence).
    if let Some(st) = state {
        for pm in st["provider_models"].as_array().into_iter().flatten() {
            let has_usage = pm["usage"].as_array().is_some_and(|u| !u.is_empty());
            if has_usage {
                if let Some(p) = pm["provider"].as_str().filter(|s| !s.is_empty()) {
                    add(p, "medium", "Observed in local logs".into());
                }
            }
        }
        for pp in st["usage_pulse"]["providers"].as_array().into_iter().flatten() {
            let active = pp["last_activity_ms"].as_f64().is_some();
            if active {
                if let Some(p) = pp["provider"].as_str().filter(|s| !s.is_empty()) {
                    add(p, "medium", "Observed in local logs".into());
                }
            }
        }
    }

    DiscoverReport { needs_onboarding, detected }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(name: &str) -> PathBuf {
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("llmq-discover-{}-{}-{id}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, text: &str) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn empty_home_and_data_requests_onboarding() {
        let root = temp_dir("empty");
        let (home, data) = (root.join("home"), root.join("data"));
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        let report = discover(&HashMap::new(), &home, &data, None, false);
        assert!(report.needs_onboarding);
        assert!(report.detected.is_empty());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn onboarding_flag_or_user_card_disables_onboarding() {
        let root = temp_dir("done");
        let (home, data1, data2) = (root.join("home"), root.join("data1"), root.join("data2"));
        std::fs::create_dir_all(&home).unwrap();
        write(&data1.join("onboarding-done"), "");
        assert!(!discover(&HashMap::new(), &home, &data1, None, false).needs_onboarding);

        write(&data2.join("cards").join("openai.json"), "{}");
        assert!(!discover(&HashMap::new(), &home, &data2, None, false).needs_onboarding);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn detects_numbered_env_keys_without_leaking_values() {
        let root = temp_dir("env");
        let (home, data) = (root.join("home"), root.join("data"));
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        let secret = "sk-or-v1-super-secret-value-12345";
        let mut env = HashMap::new();
        env.insert("OPENROUTER_API_KEY_2".into(), secret.into());
        let report = discover(&env, &home, &data, None, false);
        assert_eq!(report.detected.len(), 1);
        assert_eq!(report.detected[0].id, "openrouter");
        assert_eq!(report.detected[0].confidence, "high");
        assert_eq!(report.detected[0].reason, "OPENROUTER_API_KEY set");
        assert!(!report.detected[0].reason.contains(secret));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn detects_local_sign_ins_and_log_activity() {
        let root = temp_dir("local");
        let (home, data) = (root.join("home"), root.join("data"));
        write(&home.join(".codex").join("auth.json"), r#"{"tokens":{}}"#);
        write(&home.join(".claude").join(".credentials.json"), r#"{"oauth":{}}"#);
        write(&home.join(".config").join("gh").join("hosts.yml"), "github.com: {}");
        let state = json!({
            "provider_models": [{ "provider": "deepseek", "usage": [{ "model": "deepseek-chat" }] }],
            "usage_pulse": { "providers": [{ "provider": "moonshot", "last_activity_ms": 123456 }] }
        });
        let report = discover(&HashMap::new(), &home, &data, Some(&state), false);
        let ids: Vec<&str> = report.detected.iter().map(|d| d.id.as_str()).collect();
        assert!(ids.contains(&"openai"));
        assert!(ids.contains(&"anthropic"));
        assert!(ids.contains(&"github-copilot"));
        assert!(ids.contains(&"deepseek"));
        assert!(ids.contains(&"moonshot"));
        let ds = report.detected.iter().find(|d| d.id == "deepseek").unwrap();
        assert_eq!(ds.confidence, "medium");
        assert_eq!(ds.reason, "Observed in local logs");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn detects_cloud_cookie_and_local_vars_without_leaking_values() {
        let root = temp_dir("new-providers");
        let (home, data) = (root.join("home"), root.join("data"));
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        let mut env = HashMap::new();
        env.insert("CHUTES_API_KEY".into(), "cpk_secret_value".into());
        env.insert("REQUESTY_API_KEY".into(), "rq_secret_value".into());
        env.insert("GROQ_SESSION_TOKEN".into(), "stytch_secret".into());
        env.insert("MISTRAL_COOKIE".into(), "ory_session_secret=1".into());
        env.insert("REPLICATE_COOKIE".into(), "sessionid=rep_secret".into());
        env.insert("SILICONFLOW_COOKIE".into(), "__SF_auth.session-token=sf_secret".into());
        env.insert("AWS_ACCESS_KEY_ID".into(), "AKIASECRET".into());
        env.insert("GOOGLE_APPLICATION_CREDENTIALS".into(), "/secret/adc.json".into());
        env.insert("AZURE_TENANT_ID".into(), "t".into());
        env.insert("AZURE_CLIENT_ID".into(), "c".into());
        env.insert("AZURE_CLIENT_SECRET".into(), "az_secret".into());
        env.insert("VOLCENGINE_ACCESS_KEY_ID".into(), "volc_secret".into());
        env.insert("TENCENTCLOUD_SECRET_ID".into(), "tc_secret".into());
        env.insert("BAIDU_ACCESS_KEY".into(), "bce_secret".into());
        env.insert("LMSTUDIO_BASE_URL".into(), "http://127.0.0.1:1234".into());
        let report = discover(&env, &home, &data, None, false);
        for id in [
            "chutes",
            "requesty",
            "groq",
            "mistral",
            "replicate",
            "siliconflow",
            "bedrock",
            "vertex",
            "azure-openai",
            "volcengine",
            "hunyuan",
            "baidu",
            "lmstudio",
        ] {
            let item = report.detected.iter().find(|d| d.id == id).unwrap_or_else(|| panic!("missing {id}"));
            assert_eq!(item.confidence, "high", "{id} should be high confidence");
            assert!(!item.reason.contains("secret") && !item.reason.contains("AKIASECRET") && !item.reason.contains("adc.json"));
        }
        let _ = std::fs::remove_dir_all(root);
    }
}
