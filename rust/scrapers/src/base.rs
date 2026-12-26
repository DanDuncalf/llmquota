//! Shared provider helpers. Port of src/scraper/providers/base.ts (minus the
//! HTTP helpers, which live in http.rs).

use crate::ctx::Ctx;
use llmquota_core::text::{iso, parse_ms};
use serde_json::{json, Map, Value};

/// One bucket under construction; keys go in TS insertion order.
pub type Bucket = Value;

pub fn round_pct(n: f64) -> f64 {
    js_round(n.clamp(0.0, 100.0) * 10.0) / 10.0
}

/// `Math.round`: halves go up (towards +inf).
pub fn js_round(n: f64) -> f64 {
    (n + 0.5).floor()
}

pub fn round_money(n: f64, digits: i32) -> f64 {
    let f = 10f64.powi(digits);
    js_round(n * f) / f
}

pub fn future_iso(ctx: &Ctx, offset_seconds: f64) -> String {
    iso(ctx.now_ms() + (offset_seconds * 1000.0) as i64)
}

#[derive(Default, Clone, Copy)]
pub struct ResetInput<'a> {
    pub iso: Option<&'a str>,
    pub epoch_ms: Option<f64>,
    pub epoch_sec: Option<f64>,
    pub relative_sec: Option<f64>,
    pub default: Option<f64>,
}

/// `resetSecondsFrom`.
pub fn reset_seconds_from(now_ms: i64, input: ResetInput) -> (f64, Option<String>) {
    let fallback = input.default.unwrap_or(0.0);
    let now = now_ms as f64;
    if let Some(ms) = input.epoch_ms.filter(|m| *m > 0.0) {
        return ((js_round((ms - now) / 1000.0)).max(0.0), Some(iso(ms as i64)));
    }
    if let Some(sec) = input.epoch_sec {
        return ((sec - (now / 1000.0).floor()).max(0.0), Some(iso((sec * 1000.0) as i64)));
    }
    if let Some(rel) = input.relative_sec {
        return (rel, Some(iso((now + rel * 1000.0) as i64)));
    }
    if let Some(s) = input.iso {
        return match parse_ms(s) {
            None => (fallback, None),
            Some(ts) => ((js_round((ts as f64 - now) / 1000.0)).max(0.0), Some(s.to_string())),
        };
    }
    (fallback, None)
}

/// `strictNumber`.
pub fn strict_number(raw: &Value) -> Option<f64> {
    match raw {
        Value::Number(n) => n.as_f64().filter(|f| f.is_finite()),
        Value::String(s) if !s.trim().is_empty() => js_number(s.trim()).filter(|f| f.is_finite()),
        _ => None,
    }
}

/// `Number(str)` for a trimmed, non-empty string (decimal, exponent, hex).
pub fn js_number(s: &str) -> Option<f64> {
    let t = s.trim();
    if t.is_empty() {
        return Some(0.0);
    }
    if let Some(h) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        return u64::from_str_radix(h, 16).ok().map(|v| v as f64);
    }
    match t {
        "Infinity" | "+Infinity" => return Some(f64::INFINITY),
        "-Infinity" => return Some(f64::NEG_INFINITY),
        _ => {}
    }
    if t.chars().all(|c| c.is_ascii_digit() || "+-.eE".contains(c)) && !t.contains("inf") {
        t.parse::<f64>().ok()
    } else {
        None
    }
}

/// `Number.parseFloat`: longest numeric prefix.
pub fn parse_float(s: &str) -> Option<f64> {
    let t = s.trim_start();
    let mut end = 0;
    let b = t.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    if t[i..].starts_with("Infinity") {
        return Some(if b.first() == Some(&b'-') { f64::NEG_INFINITY } else { f64::INFINITY });
    }
    let mut digits = false;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
        digits = true;
        end = i;
    }
    if i < b.len() && b[i] == b'.' {
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
            digits = true;
            end = i;
        }
    }
    if digits && i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        let start = j;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if j > start {
            end = j;
        }
    }
    if !digits {
        return None;
    }
    t[..end].parse().ok()
}

/// `parseNumeric`.
pub fn parse_numeric(raw: &Value) -> Option<f64> {
    match raw {
        Value::Number(n) => n.as_f64().filter(|f| f.is_finite()),
        Value::Null => None,
        Value::String(s) => parse_float(s.trim()).filter(|f| f.is_finite()),
        other => parse_float(&other.to_string()).filter(|f| f.is_finite()),
    }
}

/// `timestampMsFrom`.
pub fn timestamp_ms_from(raw: &Value) -> Option<f64> {
    let in_range = |ms: f64| {
        let y = jiff::Timestamp::from_millisecond(ms as i64).map(|t| t.to_zoned(jiff::tz::TimeZone::UTC).year()).unwrap_or(0);
        (2001..=2100).contains(&y)
    };
    if let Some(n) = strict_number(raw) {
        let ms = if (1e9..1e11).contains(&n) {
            Some(n * 1000.0)
        } else if (1e12..1e13).contains(&n) {
            Some(n)
        } else {
            None
        };
        return ms.filter(|m| in_range(*m));
    }
    let s = raw.as_str()?;
    parse_ms(s).map(|m| m as f64).filter(|m| in_range(*m))
}

/// `parseMinorMoney`.
pub fn parse_minor_money(v: &Value) -> Option<f64> {
    match v {
        Value::Null => None,
        Value::Number(n) => n.as_f64().filter(|f| f.is_finite()).map(|f| round_money(f, 4)),
        Value::Object(o) => {
            let amt = o.get("amount_minor").and_then(Value::as_f64).filter(|f| f.is_finite())?;
            let exp = o.get("exponent").and_then(Value::as_f64).filter(|f| f.is_finite()).unwrap_or(2.0);
            Some(round_money(amt / 10f64.powf(exp), 4))
        }
        _ => None,
    }
}

/// `decodeJwt`.
pub fn decode_jwt(token: &str) -> Option<Value> {
    let part = token.split('.').nth(1).filter(|p| !p.is_empty())?;
    let bytes = base64url(part)?;
    llmquota_core::jsparse::parse(&String::from_utf8_lossy(&bytes)).ok()
}

pub fn jwt_exp_seconds(token: &str) -> Option<f64> {
    decode_jwt(token)?.get("exp")?.as_f64()
}

/// Lenient base64url decode (Node's Buffer.from(s, 'base64url') ignores
/// padding and stray characters).
pub fn base64url(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut buf = 0u32;
    let mut bits = 0;
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            b'=' => break,
            _ => continue,
        } as u32;
        buf = (buf << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    Some(out)
}

#[derive(Clone, Debug, PartialEq)]
pub struct KeyAccount {
    pub key: String,
    pub index: usize,
    pub label: Option<String>,
}

/// `keyedAccounts`: BASE, BASE_2, ... until the first missing number.
pub fn keyed_accounts(ctx: &Ctx, base: &str) -> Vec<KeyAccount> {
    let mut out = Vec::new();
    for i in 1.. {
        let var = if i == 1 { base.to_string() } else { format!("{base}_{i}") };
        let Some(raw) = ctx.var(&var) else { break };
        let key = raw.trim();
        if key.is_empty() {
            continue;
        }
        let lv = if i == 1 { format!("{base}_LABEL") } else { format!("{base}_LABEL_{i}") };
        let label = ctx.var(&lv).map(str::trim).filter(|l| !l.is_empty()).map(str::to_string);
        out.push(KeyAccount { key: key.to_string(), index: i, label });
    }
    out
}

pub fn key_account_name(acct: &KeyAccount, total: usize) -> Option<String> {
    if let Some(l) = &acct.label {
        return Some(l.clone());
    }
    if total <= 1 {
        return None;
    }
    let chars: Vec<char> = acct.key.chars().collect();
    let tail: String = chars[chars.len().saturating_sub(4)..].iter().collect();
    Some(format!("key ····{tail}"))
}

pub fn account_model_suffix(acct: &KeyAccount, total: usize) -> String {
    if total > 1 && acct.index > 1 { format!("-{}", acct.index) } else { String::new() }
}

/// Identity of a provider-level unavailable placeholder (`UnavailableSpec`).
#[derive(Clone, Debug, Default)]
pub struct Spec {
    pub model_id: String,
    pub provider: String,
    pub display_name: String,
    pub window_label: Option<String>,
    pub tier_type: String,
    pub limit_label: Option<String>,
    pub account: Option<String>,
}

impl Spec {
    pub fn new(model_id: &str, provider: &str, display_name: &str, window_label: Option<&str>, tier_type: &str) -> Spec {
        Spec {
            model_id: model_id.into(),
            provider: provider.into(),
            display_name: display_name.into(),
            window_label: window_label.map(str::to_string),
            tier_type: tier_type.into(),
            limit_label: None,
            account: None,
        }
    }
    /// `unavailableFactory(spec)(reason, overrides)`.
    pub fn unavailable(&self, ctx: &Ctx, reason: &str) -> Bucket {
        unavailable_bucket(ctx, self, reason)
    }
    pub fn with_window(&self, wl: &str) -> Spec {
        Spec { window_label: Some(wl.into()), ..self.clone() }
    }
    pub fn with_account(&self, acct: Option<&str>) -> Spec {
        Spec { account: acct.map(str::to_string), ..self.clone() }
    }
}

/// `unavailableBucket`.
pub fn unavailable_bucket(ctx: &Ctx, s: &Spec, reason: &str) -> Bucket {
    let mut m = Map::new();
    m.insert("model_id".into(), json!(s.model_id));
    m.insert("provider".into(), json!(s.provider));
    if let Some(a) = &s.account {
        m.insert("account".into(), json!(a));
    }
    m.insert("display_name".into(), json!(s.display_name));
    if let Some(w) = &s.window_label {
        m.insert("window_label".into(), json!(w));
    }
    m.insert("tier_type".into(), json!(s.tier_type));
    let mut cap = Map::new();
    cap.insert("used_pct".into(), json!(0));
    cap.insert("reset_in_seconds".into(), json!(0));
    if let Some(l) = &s.limit_label {
        cap.insert("limit_label".into(), json!(l));
    }
    m.insert("capacity".into(), Value::Object(cap));
    m.insert("last_updated".into(), json!(ctx.now_iso()));
    m.insert("notes".into(), json!(reason));
    m.insert("unavailable".into(), json!(true));
    m.insert("unavailable_reason".into(), json!(reason));
    Value::Object(m)
}

/// Arguments of `meteredBucket` / `planWindowBucket` / `infoBucket`.
#[derive(Clone, Debug, Default)]
pub struct Row {
    pub provider: String,
    pub model_id: String,
    pub display_name: String,
    pub window_label: String,
    pub account: Option<String>,
    pub tier_type: String,
    pub used_pct: f64,
    pub reset_in_seconds: f64,
    pub resets_at: Option<String>,
    pub reset_unknown: bool,
    pub limit_window_hours: Option<f64>,
    pub balance_usd: Option<f64>,
    pub balance_credits: Option<f64>,
    pub balance_count: Option<f64>,
    pub balance_unit_label: Option<String>,
    pub spend_usd: Option<f64>,
    pub spend_period_label: Option<String>,
    pub backup_enabled: Option<bool>,
    pub limit_label: Option<String>,
    pub last_updated: Option<String>,
    pub notes: Option<String>,
}

fn head(r: &Row, tier: &str) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("model_id".into(), json!(r.model_id));
    m.insert("provider".into(), json!(r.provider));
    if let Some(a) = &r.account {
        m.insert("account".into(), json!(a));
    }
    m.insert("display_name".into(), json!(r.display_name));
    m.insert("window_label".into(), json!(r.window_label));
    m.insert("tier_type".into(), json!(tier));
    m
}

fn tail(ctx: &Ctx, r: &Row, m: &mut Map<String, Value>) {
    m.insert("last_updated".into(), json!(r.last_updated.clone().unwrap_or_else(|| ctx.now_iso())));
    if let Some(n) = &r.notes {
        m.insert("notes".into(), json!(n));
    }
}

fn opt(cap: &mut Map<String, Value>, k: &str, v: Option<Value>) {
    if let Some(v) = v {
        cap.insert(k.into(), v);
    }
}

/// `meteredBucket`.
pub fn metered_bucket(ctx: &Ctx, r: &Row) -> Bucket {
    let mut m = head(r, "metered");
    let mut cap = Map::new();
    cap.insert("used_pct".into(), json!(0));
    cap.insert("reset_in_seconds".into(), json!(0));
    opt(&mut cap, "balance_usd", r.balance_usd.map(num));
    opt(&mut cap, "balance_credits", r.balance_credits.map(num));
    opt(&mut cap, "spend_usd", r.spend_usd.map(num));
    opt(&mut cap, "spend_period_label", r.spend_period_label.clone().map(Value::String));
    opt(&mut cap, "backup_enabled", r.backup_enabled.map(Value::Bool));
    opt(&mut cap, "limit_label", r.limit_label.clone().map(Value::String));
    m.insert("capacity".into(), Value::Object(cap));
    tail(ctx, r, &mut m);
    Value::Object(m)
}

/// `planWindowBucket`.
pub fn plan_window_bucket(ctx: &Ctx, r: &Row) -> Bucket {
    let mut m = head(r, &r.tier_type);
    let mut cap = Map::new();
    cap.insert("used_pct".into(), num(r.used_pct));
    cap.insert("reset_in_seconds".into(), num(r.reset_in_seconds));
    opt(&mut cap, "limit_window_hours", r.limit_window_hours.map(num));
    opt(&mut cap, "resets_at", r.resets_at.clone().map(Value::String));
    if r.reset_unknown {
        cap.insert("reset_unknown".into(), json!(true));
    }
    opt(&mut cap, "limit_label", r.limit_label.clone().map(Value::String));
    m.insert("capacity".into(), Value::Object(cap));
    tail(ctx, r, &mut m);
    Value::Object(m)
}

/// `infoBucket`.
pub fn info_bucket(ctx: &Ctx, r: &Row) -> Bucket {
    let mut m = head(r, "metered");
    m.insert("info_only".into(), json!(true));
    let mut cap = Map::new();
    cap.insert("used_pct".into(), json!(0));
    cap.insert("reset_in_seconds".into(), json!(0));
    opt(&mut cap, "balance_count", r.balance_count.map(num));
    opt(&mut cap, "balance_unit_label", r.balance_unit_label.clone().map(Value::String));
    opt(&mut cap, "limit_label", r.limit_label.clone().map(Value::String));
    m.insert("capacity".into(), Value::Object(cap));
    tail(ctx, r, &mut m);
    Value::Object(m)
}

/// A JS number as JSON (integers stay integers, NaN/inf become null).
pub fn num(f: f64) -> Value {
    if !f.is_finite() {
        Value::Null
    } else if f == f.trunc() && f.abs() < 9.007_199_254_740_992e15 {
        json!(f as i64)
    } else {
        json!(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_like_js() {
        assert_eq!(round_pct(33.35), 33.4);
        assert_eq!(round_pct(-1.0), 0.0);
        assert_eq!(js_round(-2.5), -2.0);
        assert_eq!(parse_float(" 12.5abc"), Some(12.5));
        assert_eq!(parse_float("abc"), None);
        assert_eq!(parse_float("1e3x"), Some(1000.0));
        assert_eq!(strict_number(&json!(" 7 ")), Some(7.0));
        assert_eq!(strict_number(&json!("")), None);
        assert_eq!(parse_minor_money(&json!({"amount_minor": 1234})), Some(12.34));
    }

    #[test]
    fn jwt_payload() {
        // {"exp":1700000000}
        let t = "x.eyJleHAiOjE3MDAwMDAwMDB9.sig";
        assert_eq!(jwt_exp_seconds(t), Some(1_700_000_000.0));
        assert!(decode_jwt("nodots").is_none());
    }
}

/// `n.toLocaleString('en-US', { minimumFractionDigits: d, maximumFractionDigits: d })`:
/// half-expand rounding on the shortest decimal form, with thousands commas.
pub fn locale_fixed(n: f64, digits: usize) -> String {
    if !n.is_finite() {
        return if n.is_nan() { "NaN".into() } else if n > 0.0 { "∞".into() } else { "-∞".into() };
    }
    let neg = n < 0.0;
    let s = format!("{}", n.abs());
    let (int, frac) = s.split_once('.').unwrap_or((&s, ""));
    let mut digs: Vec<u8> = int.bytes().chain(frac.bytes().chain(std::iter::repeat(b'0')).take(digits)).map(|b| b - b'0').collect();
    let round_up = frac.as_bytes().get(digits).is_some_and(|b| *b >= b'5');
    if round_up {
        let mut i = digs.len();
        loop {
            if i == 0 {
                digs.insert(0, 1);
                break;
            }
            i -= 1;
            if digs[i] == 9 {
                digs[i] = 0;
            } else {
                digs[i] += 1;
                break;
            }
        }
    }
    let split = digs.len() - digits;
    let int_s: String = digs[..split].iter().map(|d| (b'0' + d) as char).collect();
    let mut grouped = String::new();
    for (i, c) in int_s.chars().enumerate() {
        if i > 0 && (int_s.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(c);
    }
    let frac_s: String = digs[split..].iter().map(|d| (b'0' + d) as char).collect();
    let body = if digits > 0 { format!("{grouped}.{frac_s}") } else { grouped };
    let is_zero = digs.iter().all(|d| *d == 0);
    if neg && !is_zero { format!("-{body}") } else { body }
}

#[cfg(test)]
mod locale_tests {
    #[test]
    fn locale_fixed_matches_icu() {
        use super::locale_fixed;
        assert_eq!(locale_fixed(1234567.5, 2), "1,234,567.50");
        assert_eq!(locale_fixed(0.005, 2), "0.01");
        assert_eq!(locale_fixed(1.005, 2), "1.01");
        assert_eq!(locale_fixed(999.999, 2), "1,000.00");
        assert_eq!(locale_fixed(0.0, 2), "0.00");
    }
}

/// `n.toLocaleString('en-US')`: up to 3 fraction digits, grouped.
pub fn locale_num(n: f64) -> String {
    let s = locale_fixed(n, 3);
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}
