//! `.env` loader. Port of src/env.ts: KEY=value lines, `#` comments, matching
//! surrounding quotes stripped, and real environment variables always win.

use std::collections::HashMap;
use std::path::Path;

/// Parse `.env` text into pairs, in file order (later duplicates kept, as TS
/// would only set the first one; see `merge`).
pub fn parse(content: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for raw in content.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw).trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some(eq) = line.find('=') else { continue };
        let key = line[..eq].trim();
        if key.is_empty() {
            continue;
        }
        let mut value = line[eq + 1..].trim();
        if value.len() >= 2 && ((value.starts_with('"') && value.ends_with('"')) || (value.starts_with('\'') && value.ends_with('\''))) {
            value = &value[1..value.len() - 1];
        } else if value == "\"" || value == "'" {
            // JS: '"'.startsWith('"') && '"'.endsWith('"') → slice(1, -1) = ''.
            value = "";
        }
        out.push((key.to_string(), value.to_string()));
    }
    out
}

/// The process environment with `.env` filled in underneath it.
/// `QUOTA_ENV_FILE` overrides the path, as in TS.
pub fn load(root: &Path) -> HashMap<String, String> {
    let mut env: HashMap<String, String> = std::env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
        .collect();
    let path = env.get("QUOTA_ENV_FILE").map(std::path::PathBuf::from).unwrap_or_else(|| root.join(".env"));
    if let Ok(text) = std::fs::read_to_string(&path) {
        merge(&mut env, &text);
    }
    env
}

pub fn merge(env: &mut HashMap<String, String>, text: &str) {
    for (k, v) in parse(text) {
        env.entry(k).or_insert(v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_like_env_ts() {
        let mut env = HashMap::from([("A".to_string(), "real".to_string())]);
        merge(&mut env, "# c\nA=dotenv\r\nB = \"q v\" \nC='x'\nD\n=E\nB=second\nF=\"\n");
        assert_eq!(env["A"], "real");
        assert_eq!(env["B"], "q v");
        assert_eq!(env["C"], "x");
        assert_eq!(env["F"], "");
        assert!(!env.contains_key("D"));
    }
}
