//! Route table in registration order, matched like Express 4 routes
//! (path-to-regexp 0.1: case-insensitive, optional trailing slash).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Session,
    QuotaState,
    SettingsGet,
    SettingsPut,
    Summary,
    Health,
    Cards,
    CardPut,
    CardDelete,
    CardRefresh,
    CardLogo,
    AccessGet,
    AccessPut,
    AccessReset,
    Discover,
    CardsSelect,
}

/// (route, method, pattern) in the order `src/server/index.ts` registers them.
const TABLE: &[(Route, &str, &str)] = &[
    (Route::Session, "GET", "/api/session"),
    (Route::QuotaState, "GET", "/api/quota-state"),
    (Route::SettingsGet, "GET", "/api/settings"),
    (Route::SettingsPut, "PUT", "/api/settings"),
    (Route::Summary, "GET", "/api/summary"),
    (Route::Health, "GET", "/api/health"),
    (Route::Cards, "GET", "/api/cards"),
    (Route::CardPut, "PUT", "/api/cards/:id"),
    (Route::CardDelete, "DELETE", "/api/cards/:id"),
    (Route::CardRefresh, "POST", "/api/cards/:id/refresh"),
    (Route::CardLogo, "GET", "/api/cards/:id/logo"),
    // Remote access (not in the TS server, so outside the parity goldens).
    (Route::AccessGet, "GET", "/api/access"),
    (Route::AccessPut, "PUT", "/api/access"),
    (Route::AccessReset, "POST", "/api/access/reset"),
    (Route::Discover, "GET", "/api/discover"),
    (Route::CardsSelect, "POST", "/api/cards/select"),
];

/// Raw (still percent-encoded) params when `path` matches `pattern`.
fn matches(pattern: &str, path: &str) -> Option<Vec<String>> {
    let path = path.strip_suffix('/').filter(|p| !p.is_empty()).unwrap_or(path);
    let pat: Vec<&str> = pattern.split('/').collect();
    let got: Vec<&str> = path.split('/').collect();
    if pat.len() != got.len() {
        return None;
    }
    let mut params = Vec::new();
    for (p, g) in pat.iter().zip(&got) {
        if p.starts_with(':') {
            if g.is_empty() {
                return None;
            }
            params.push(g.to_string());
        } else if !p.eq_ignore_ascii_case(g) {
            return None;
        }
    }
    Some(params)
}

/// Express's `decode_param` (decodeURIComponent; shortcut: invalid escapes
/// stay as typed instead of Express's 400 URIError page).
pub fn decode_param(p: &str) -> String {
    let b = p.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        match (b[i], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                i += 3;
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| p.to_string())
}

/// The first route for this method and path. HEAD matches GET routes.
pub fn find(method: &str, path: &str) -> Option<(Route, Vec<String>)> {
    let method = if method == "HEAD" { "GET" } else { method };
    TABLE
        .iter()
        .filter(|(_, m, _)| *m == method)
        .find_map(|(r, _, p)| matches(p, path).map(|params| (*r, params)))
}

/// Express's automatic OPTIONS answer: methods of every matching route, in
/// registration order, with HEAD after each GET.
pub fn allowed_methods(path: &str) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for (_, m, p) in TABLE {
        if matches(p, path).is_some() {
            let add: &[&'static str] = if *m == "GET" { &["GET", "HEAD"] } else { std::slice::from_ref(m) };
            for a in add {
                if !out.contains(a) {
                    out.push(a);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matching_is_case_insensitive_with_optional_slash() {
        assert_eq!(find("GET", "/API/health"), Some((Route::Health, vec![])));
        assert_eq!(find("GET", "/api/health/"), Some((Route::Health, vec![])));
        assert_eq!(find("HEAD", "/api/cards"), Some((Route::Cards, vec![])));
        assert_eq!(find("PUT", "/api/cards/x%2Fy"), Some((Route::CardPut, vec!["x%2Fy".into()])));
        assert_eq!(find("GET", "/api/cards/x"), None);
    }

    #[test]
    fn options_lists_methods_in_registration_order() {
        assert_eq!(allowed_methods("/api/settings"), vec!["GET", "HEAD", "PUT"]);
        assert_eq!(allowed_methods("/api/cards/deepseek"), vec!["PUT", "DELETE"]);
        assert!(allowed_methods("/nope").is_empty());
    }
}
