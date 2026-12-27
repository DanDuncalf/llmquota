//! The request corpus, generated from tables (spec, parity layer 4).
//!
//! Header values may contain `{port}`, replaced with the server's port at send
//! time, so `Host: 127.0.0.1:{port}` is the ordinary loopback host.

use crate::http::Request;

pub const HOST: &str = "127.0.0.1:{port}";

#[derive(Clone, Debug)]
pub enum Step {
    /// Send one request and record its response.
    Send { id: String, req: Request },
    /// Send, then re-send with `If-None-Match: <ETag of the first reply>`.
    Revalidate { id: String, req: Request },
    /// Move the fake clock forward by this many milliseconds.
    Advance(i64),
}

#[derive(Clone, Debug)]
pub struct Scenario {
    pub name: String,
    pub fixture: String,
    /// Restore the fixture data dir before every request (server keeps running).
    pub fresh_each: bool,
    pub env: Vec<(String, String)>,
    pub steps: Vec<Step>,
}

fn req(method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> Request {
    Request {
        method: method.into(),
        path: path.into(),
        headers: headers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
        body: body.as_bytes().to_vec(),
    }
}

fn get(path: &str) -> Request {
    req("GET", path, &[("Host", HOST)], "")
}

fn send(id: impl Into<String>, req: Request) -> Step {
    Step::Send { id: id.into(), req }
}

const BEARER: &str = "Bearer parity-token-0123456789abcdef";

/// A write with the token and JSON content type, Origin absent (curl-style).
fn write(method: &str, path: &str, body: &str) -> Request {
    req(method, path, &[("Host", HOST), ("Authorization", BEARER), ("Content-Type", "application/json")], body)
}

const FIXTURES: &[&str] = &["empty", "invalid-state", "extra-keys", "mock", "full", "cards", "settings"];

const READ_PATHS: &[&str] = &[
    "/api/session",
    "/api/health",
    "/api/settings",
    "/api/cards",
    "/api/summary",
    "/api/summary?color=1",
    "/api/quota-state",
    "/api/quota-state?provider=anthropic",
    "/api/quota-state?provider=",
    "/api/quota-state?provider=nope",
    "/api/quota-state?provider=openai&provider=gemini",
    "/api/quota-state?format=text",
    "/api/quota-state?format=TXT",
    "/api/quota-state?format=plain&color=true",
    "/api/quota-state?format=text&color=yes",
    "/api/quota-state?format=text&color=0",
    "/api/quota-state?format=json",
    "/api/quota-state?provider=gemini&format=text",
];

fn reads(fixture: &str) -> Scenario {
    let mut steps: Vec<Step> = READ_PATHS.iter().map(|p| send(format!("GET {p}"), get(p))).collect();
    for accept in ["text/plain", "text/plain, application/json", "*/*", "text/html"] {
        steps.push(send(
            format!("GET /api/quota-state Accept: {accept}"),
            req("GET", "/api/quota-state", &[("Host", HOST), ("Accept", accept)], ""),
        ));
    }
    Scenario { name: format!("reads-{fixture}"), fixture: fixture.into(), fresh_each: false, env: vec![], steps }
}

/// Express defaults, static files, SPA fallback and the Host guard.
/// `/assets/<name>` of the built CSS and JS bundles in `dist-ui/assets`.
fn built_assets() -> (String, String) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist-ui/assets");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .map(|rd| rd.filter_map(|e| e.ok()?.file_name().into_string().ok()).collect())
        .unwrap_or_default();
    names.sort();
    let pick = |ext: &str| {
        names
            .iter()
            .find(|n| n.ends_with(ext))
            .map(|n| format!("/assets/{n}"))
            .unwrap_or_else(|| format!("/assets/missing{ext}"))
    };
    (pick(".css"), pick(".js"))
}

fn http_surface() -> Scenario {
    let mut steps = Vec::new();
    let routes = ["/api/session", "/api/health", "/api/settings", "/api/cards", "/api/summary", "/api/quota-state"];
    for p in routes {
        steps.push(send(format!("HEAD {p}"), req("HEAD", p, &[("Host", HOST)], "")));
        steps.push(send(format!("OPTIONS {p}"), req("OPTIONS", p, &[("Host", HOST)], "")));
        steps.push(Step::Revalidate { id: format!("revalidate {p}"), req: get(p) });
    }
    for p in ["/api/cards/deepseek", "/api/cards/deepseek/refresh"] {
        steps.push(send(format!("OPTIONS {p}"), req("OPTIONS", p, &[("Host", HOST)], "")));
    }
    for (m, p) in [
        ("POST", "/api/health"),
        ("PATCH", "/api/settings"),
        ("DELETE", "/api/session"),
        ("PUT", "/api/quota-state"),
        ("GET", "/api/cards/deepseek"),
        ("GET", "/api/cards/deepseek/refresh"),
        ("POST", "/api/cards"),
        ("POST", "/"),
        ("DELETE", "/index.html"),
    ] {
        steps.push(send(format!("{m} {p}"), req(m, p, &[("Host", HOST)], "")));
    }
    for p in [
        "/",
        "/index.html",
        "/favicon.svg",
        "/favicon.ico",
        "/favicon-16x16.png",
        "/assets",
        "/assets/",
        "/assets/missing.js",
        "/cards",
        "/settings/deep/link",
        "/apifoo",
        "/api",
        "/api/",
        "/api/nope",
        "/api/quota-state/extra",
        "/api/health/",
        "/API/health",
        "/%2e%2e/package.json",
        "/../package.json",
        "/index.html?x=1",
    ] {
        steps.push(send(format!("GET {p}"), get(p)));
    }
    // The hashed bundle names change with every UI build: request the built
    // ones under stable record ids.
    let (css, js) = built_assets();
    steps.push(send("GET <built css>".to_string(), get(&css)));
    steps.push(send("GET <built js>".to_string(), get(&js)));
    for (id, p) in [("/", "/"), ("/favicon.svg", "/favicon.svg"), ("<built css>", css.as_str())] {
        steps.push(Step::Revalidate { id: format!("revalidate {id}"), req: get(p) });
        steps.push(send(format!("HEAD {id}"), req("HEAD", p, &[("Host", HOST)], "")));
    }
    for range in ["bytes=0-9", "bytes=-5", "bytes=100-", "bytes=5000-6000", "bytes=0-1,4-5", "items=0-1"] {
        steps.push(send(
            format!("GET /favicon.svg Range: {range}"),
            req("GET", "/favicon.svg", &[("Host", HOST), ("Range", range)], ""),
        ));
    }
    steps.push(send(
        "GET /favicon.svg If-Modified-Since",
        req("GET", "/favicon.svg", &[("Host", HOST), ("If-Modified-Since", "Sun, 20 Dec 2026 18:00:00 GMT")], ""),
    ));
    for host in [
        Some("localhost:{port}"),
        Some("LOCALHOST:{port}"),
        Some("[::1]:{port}"),
        Some("::1:{port}"),
        Some("127.0.0.1"),
        Some("127.0.0.1:1"),
        Some("evil.example:{port}"),
        Some("127.0.0.1.nip.io:{port}"),
        Some(""),
        None,
    ] {
        let headers: Vec<(&str, &str)> = host.map(|h| vec![("Host", h)]).unwrap_or_default();
        for p in ["/api/health", "/", "/api/nope"] {
            steps.push(send(format!("GET {p} Host: {host:?}"), req("GET", p, &headers, "")));
        }
    }
    Scenario { name: "http-surface".into(), fixture: "full".into(), fresh_each: false, env: vec![], steps }
}

fn settings_body_cases() -> Vec<(&'static str, &'static str)> {
    vec![
        ("empty patch", "{}"),
        ("refresh 60", r#"{"refresh_seconds":60}"#),
        ("refresh 10", r#"{"refresh_seconds":10}"#),
        ("refresh 300", r#"{"refresh_seconds":300}"#),
        ("view 900", r#"{"view_seconds":900}"#),
        ("view 86400", r#"{"view_seconds":86400}"#),
        ("smart_quiet false", r#"{"smart_quiet":false}"#),
        ("card override", r#"{"cards":{"deepseek":45}}"#),
        ("card clear", r#"{"cards":{"anthropic":null}}"#),
        ("card view", r#"{"card_views":{"openai":28800}}"#),
        ("card view clear", r#"{"card_views":{"gemini":null}}"#),
        ("card view custom", r#"{"card_views":{"anthropic":7200}}"#),
        ("view custom 300", r#"{"view_seconds":300}"#),
        ("alias set", r#"{"account_aliases":{"gemini":{"you@example.com":"  Work ","second@example.com":"Personal"},"deepseek":{"":"Main"}}}"#),
        ("alias clear", r#"{"account_aliases":{"gemini":{"you@example.com":null,"second@example.com":" "}}}"#),
        ("alias control chars", r#"{"account_aliases":{"openai":{"":"ab"}}}"#),
        ("alias too long", r#"{"account_aliases":{"openai":{"":"12345678901234567890123456789012345678901"}}}"#),
        ("alias number", r#"{"account_aliases":{"openai":{"":5}}}"#),
        ("alias not nested", r#"{"account_aliases":{"openai":"Work"}}"#),
        ("alerts all", r#"{"alerts":{"enabled":false,"used_pct_threshold":70,"notify_unavailable":false,"toast":true,"cards":{"openai":95,"moonshot":null}}}"#),
        ("unknown key", r#"{"nope":1,"refresh_seconds":20}"#),
        ("refresh too low", r#"{"refresh_seconds":5}"#),
        ("refresh too high", r#"{"refresh_seconds":301}"#),
        ("refresh float", r#"{"refresh_seconds":10.5}"#),
        ("refresh string", r#"{"refresh_seconds":"30"}"#),
        ("refresh null", r#"{"refresh_seconds":null}"#),
        ("view too short", r#"{"view_seconds":299}"#),
        ("view too long", r#"{"view_seconds":86401}"#),
        ("view float", r#"{"view_seconds":900.5}"#),
        ("smart_quiet string", r#"{"smart_quiet":"yes"}"#),
        ("cards not object", r#"{"cards":[1]}"#),
        ("card too low", r#"{"cards":{"x":5}}"#),
        ("card string", r#"{"cards":{"x":"a"}}"#),
        ("card view bad", r#"{"card_views":{"x":7}}"#),
        ("alerts threshold 0", r#"{"alerts":{"used_pct_threshold":0}}"#),
        ("alerts threshold 101", r#"{"alerts":{"used_pct_threshold":101}}"#),
        ("alerts enabled number", r#"{"alerts":{"enabled":1}}"#),
        ("alerts card 0", r#"{"alerts":{"cards":{"x":0}}}"#),
        ("alerts not object", r#"{"alerts":true}"#),
        ("many errors", r#"{"refresh_seconds":1,"view_seconds":2,"smart_quiet":3,"alerts":{"toast":"no"}}"#),
        ("array body", "[]"),
        ("string body", "\"hello\""),
        ("null body", "null"),
        ("number body", "42"),
    ]
}

const MALFORMED: &[(&str, &str)] = &[
    ("unclosed object", "{"),
    ("missing value", r#"{"a":}"#),
    ("trailing comma", r#"{"a":1,}"#),
    ("single quotes", "{'a':1}"),
    ("bare word", "nope"),
    ("unterminated string", r#"{"a":"b"#),
    ("bad unicode escape", r#"{"a":"\u12"}"#),
];

fn settings_writes() -> Scenario {
    let mut steps = Vec::new();
    for (name, body) in settings_body_cases() {
        steps.push(send(format!("PUT /api/settings {name}"), write("PUT", "/api/settings", body)));
    }
    for (name, body) in MALFORMED {
        steps.push(send(format!("PUT /api/settings malformed {name}"), write("PUT", "/api/settings", body)));
    }
    let big = format!(r#"{{"pad":"{}"}}"#, "x".repeat(101 * 1024));
    steps.push(send("PUT /api/settings 101 KB body", write("PUT", "/api/settings", &big)));
    let ok_big = format!(r#"{{"pad":"{}"}}"#, "x".repeat(99 * 1024));
    steps.push(send("PUT /api/settings 99 KB body", write("PUT", "/api/settings", &ok_big)));
    steps.push(send(
        "PUT /api/settings text/plain body",
        req("PUT", "/api/settings", &[("Host", HOST), ("Authorization", BEARER), ("Content-Type", "text/plain")], r#"{"refresh_seconds":5}"#),
    ));
    steps.push(send(
        "PUT /api/settings no content type",
        req("PUT", "/api/settings", &[("Host", HOST), ("Authorization", BEARER)], r#"{"refresh_seconds":5}"#),
    ));
    steps.push(send(
        "PUT /api/settings json charset",
        req("PUT", "/api/settings", &[("Host", HOST), ("Authorization", BEARER), ("Content-Type", "application/json; charset=utf-8")], r#"{"refresh_seconds":40}"#),
    ));
    steps.push(send(
        "PUT /api/settings vnd+json",
        req("PUT", "/api/settings", &[("Host", HOST), ("Authorization", BEARER), ("Content-Type", "application/vnd.api+json")], r#"{"refresh_seconds":40}"#),
    ));
    steps.push(send("PUT /api/settings empty json body", write("PUT", "/api/settings", "")));
    Scenario { name: "settings-writes".into(), fixture: "settings".into(), fresh_each: true, env: vec![], steps }
}

/// Token and Origin guards, on every mutating route.
fn write_guards() -> Scenario {
    let mut steps = Vec::new();
    let routes = [
        ("PUT", "/api/settings", r#"{"refresh_seconds":60}"#),
        ("PUT", "/api/cards/my-new", r#"{"id":"my-new","label":"New","windows":[]}"#),
        ("DELETE", "/api/cards/my-local", ""),
        ("POST", "/api/cards/nope/refresh", ""),
    ];
    let auths: &[(&str, Option<&str>)] = &[
        ("no token", None),
        ("wrong token", Some("Bearer wrong")),
        ("lowercase bearer", Some("bearer parity-token-0123456789abcdef")),
        ("token with spaces", Some("Bearer   parity-token-0123456789abcdef  ")),
        ("raw token", Some("parity-token-0123456789abcdef")),
    ];
    let origins: &[(&str, &str)] = &[
        ("loopback origin", "http://127.0.0.1:{port}"),
        ("localhost dev origin", "http://localhost:5173"),
        ("ipv6 origin", "http://[::1]:8080"),
        ("foreign origin", "https://evil.example"),
        ("null origin", "null"),
        ("malformed origin", "not a url"),
    ];
    for (m, p, body) in routes {
        for (name, auth) in auths {
            let mut headers = vec![("Host", HOST), ("Content-Type", "application/json")];
            if let Some(a) = auth {
                headers.push(("Authorization", a));
            }
            steps.push(send(format!("{m} {p} {name}"), req(m, p, &headers, body)));
        }
        for (name, origin) in origins {
            let headers = [("Host", HOST), ("Content-Type", "application/json"), ("Authorization", BEARER), ("Origin", origin)];
            steps.push(send(format!("{m} {p} {name}"), req(m, p, &headers, body)));
        }
        // A foreign Origin without a token: which guard answers first.
        let headers = [("Host", HOST), ("Content-Type", "application/json"), ("Origin", "https://evil.example")];
        steps.push(send(format!("{m} {p} foreign origin no token"), req(m, p, &headers, body)));
    }
    Scenario { name: "write-guards".into(), fixture: "cards".into(), fresh_each: true, env: vec![], steps }
}

fn card_writes() -> Scenario {
    let valid = r#"{"id":"my-new","label":"My new card","windows":[{"id":"my-new-plan","label":"plan","kind":"five_hour","tier":"rolling_window"}]}"#;
    let cases: Vec<(&str, &str, &str, &str)> = vec![
        ("create", "PUT", "/api/cards/my-new", valid),
        ("create path id wins", "PUT", "/api/cards/other-id", valid),
        ("create minimal", "PUT", "/api/cards/tiny", r#"{"label":"Tiny"}"#),
        ("update user card", "PUT", "/api/cards/my-local", r#"{"id":"my-local","label":"Renamed","windows":[]}"#),
        ("override shipped", "PUT", "/api/cards/zai", r#"{"id":"zai","label":"Z.ai custom","shown":false}"#),
        ("update override", "PUT", "/api/cards/deepseek", r#"{"id":"deepseek","label":"DeepSeek again"}"#),
        ("invalid label type", "PUT", "/api/cards/my-new", r#"{"id":"my-new","label":5}"#),
        ("invalid windows", "PUT", "/api/cards/my-new", r#"{"id":"my-new","label":"x","windows":"nope"}"#),
        ("unknown field", "PUT", "/api/cards/my-new", r#"{"id":"my-new","label":"x","bogus":true}"#),
        ("array body", "PUT", "/api/cards/my-new", "[]"),
        ("empty body", "PUT", "/api/cards/my-new", "{}"),
        ("bad id chars", "PUT", "/api/cards/Bad%20Id", valid),
        ("traversal encoded slash", "PUT", "/api/cards/..%2Fevil", valid),
        ("traversal dots", "PUT", "/api/cards/%2E%2E", valid),
        ("dot id", "PUT", "/api/cards/.hidden", valid),
        ("long id", "PUT", "/api/cards/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", valid),
        ("delete user card", "DELETE", "/api/cards/my-local", ""),
        ("delete override", "DELETE", "/api/cards/deepseek", ""),
        ("delete hidden override", "DELETE", "/api/cards/openai", ""),
        ("delete shipped", "DELETE", "/api/cards/zai", ""),
        ("delete unknown", "DELETE", "/api/cards/nope", ""),
        ("delete broken file", "DELETE", "/api/cards/broken-json", ""),
        ("delete traversal", "DELETE", "/api/cards/..%2Fstate", ""),
    ];
    let mut steps: Vec<Step> = cases.into_iter().map(|(n, m, p, b)| send(format!("{m} {p} {n}"), write(m, p, b))).collect();
    for (name, body) in MALFORMED.iter().take(3) {
        steps.push(send(format!("PUT /api/cards/my-new malformed {name}"), write("PUT", "/api/cards/my-new", body)));
    }
    Scenario { name: "card-writes".into(), fixture: "cards".into(), fresh_each: true, env: vec![], steps }
}

fn refresh_cases() -> Vec<Scenario> {
    let refresh = |id: &str| write("POST", &format!("/api/cards/{id}/refresh"), "");
    let one = |name: &str, fixture: &str, id: &str| Scenario {
        name: format!("refresh-{name}"),
        fixture: fixture.into(),
        fresh_each: true,
        env: vec![],
        steps: vec![send(format!("POST refresh {id} on {fixture}"), refresh(id))],
    };
    vec![
        one("mock", "mock", "anthropic"),
        one("unknown", "full", "nope"),
        one("no-state", "empty", "zai"),
        one("invalid-state", "invalid-state", "zai"),
        one("no-key", "full", "zai"),
        Scenario {
            name: "refresh-rate-limit".into(),
            fixture: "full".into(),
            fresh_each: false,
            env: vec![],
            steps: {
                // Per-card 10 s interval, then the 30-per-60 s global cap.
                let mut s: Vec<Step> = (1..=11).map(|i| send(format!("same card #{i}"), refresh("nope-a"))).collect();
                s.push(Step::Advance(9_999));
                s.push(send("same card at 9.999 s", refresh("nope-a")));
                s.push(Step::Advance(1));
                s.push(send("same card at 10 s", refresh("nope-a")));
                s.extend((1..=20).map(|i| send(format!("distinct card #{i}"), refresh(&format!("nope-{i}")))));
                s.push(Step::Advance(30_000));
                s.push(send("global cap at 40 s", refresh("nope-x")));
                s.push(Step::Advance(20_000));
                s.push(send("window reset at 60 s", refresh("nope-y")));
                s
            },
        },
    ]
}

/// Malformed JSON again under NODE_ENV=production (no stack trace page).
fn production_errors() -> Scenario {
    let mut steps: Vec<Step> = MALFORMED
        .iter()
        .map(|(name, body)| send(format!("PUT /api/settings malformed {name}"), write("PUT", "/api/settings", body)))
        .collect();
    steps.push(send("GET /api/nope", get("/api/nope")));
    let big = format!(r#"{{"pad":"{}"}}"#, "x".repeat(101 * 1024));
    steps.push(send("PUT /api/settings 101 KB body", write("PUT", "/api/settings", &big)));
    Scenario {
        name: "production-errors".into(),
        fixture: "settings".into(),
        fresh_each: true,
        env: vec![("NODE_ENV".into(), "production".into())],
        steps,
    }
}

pub fn all() -> Vec<Scenario> {
    let mut out: Vec<Scenario> = FIXTURES.iter().map(|f| reads(f)).collect();
    out.push(http_surface());
    out.push(settings_writes());
    out.push(write_guards());
    out.push(card_writes());
    out.extend(refresh_cases());
    out.push(production_errors());
    out
}

pub fn request_count() -> usize {
    all()
        .iter()
        .flat_map(|s| &s.steps)
        .map(|s| match s {
            Step::Send { .. } => 1,
            Step::Revalidate { .. } => 2,
            Step::Advance(_) => 0,
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn ids_are_unique_per_scenario() {
        for s in all() {
            let mut seen = HashSet::new();
            for step in &s.steps {
                if let Step::Send { id, .. } | Step::Revalidate { id, .. } = step {
                    assert!(seen.insert(id.clone()), "duplicate id {id} in {}", s.name);
                }
            }
        }
    }

    #[test]
    fn corpus_is_about_four_hundred_requests() {
        let n = request_count();
        assert!((350..=700).contains(&n), "{n}");
    }
}
