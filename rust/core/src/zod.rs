//! The subset of Zod 3 that llmquota's schemas use, reproducing Zod's output
//! (unknown keys stripped, keys in schema order, defaults filled) and its
//! issues byte for byte (field order and default English messages).

use serde_json::{Map, Value};

#[derive(Clone)]
pub enum StrCheck {
    Min(usize),
    Max(usize),
    Regex(fn(&str) -> bool, &'static str),
    Url,
}

#[derive(Clone)]
pub enum NumCheck {
    Int,
    Min(f64),
    Max(f64),
    Positive,
}

#[derive(Clone)]
pub enum S {
    Any,
    /// `z.literal(v)` (only pass/fail matters where it is used).
    Literal(Value),
    Str(Vec<StrCheck>),
    Num(Vec<NumCheck>),
    Bool,
    Enum(&'static [&'static str]),
    Arr(Box<S>, Option<usize>),
    Obj(Vec<(&'static str, S)>),
    Record(Box<S>),
    Opt(Box<S>),
    Nullable(Box<S>),
    Default(Box<S>, fn() -> Value),
    /// `.refine(fn, message)`: runs only when the inner schema passed.
    Refine(Box<S>, fn(&Value) -> bool, &'static str),
}

impl S {
    pub fn opt(self) -> S {
        S::Opt(Box::new(self))
    }
    pub fn nullable(self) -> S {
        S::Nullable(Box::new(self))
    }
    pub fn default(self, f: fn() -> Value) -> S {
        S::Default(Box::new(self), f)
    }
}

pub fn str() -> S {
    S::Str(vec![])
}
pub fn num() -> S {
    S::Num(vec![])
}
pub fn arr(item: S) -> S {
    S::Arr(Box::new(item), None)
}
pub fn obj(fields: Vec<(&'static str, S)>) -> S {
    S::Obj(fields)
}
pub fn record(v: S) -> S {
    S::Record(Box::new(v))
}

/// Zod's `getParsedType` names for JSON values (`None` = undefined).
fn type_name(v: Option<&Value>) -> &'static str {
    match v {
        None => "undefined",
        Some(Value::Null) => "null",
        Some(Value::Bool(_)) => "boolean",
        Some(Value::Number(_)) => "number",
        Some(Value::String(_)) => "string",
        Some(Value::Array(_)) => "array",
        Some(Value::Object(_)) => "object",
    }
}

fn path_value(path: &[Value]) -> Value {
    Value::Array(path.to_vec())
}

fn issue(fields: Vec<(&str, Value)>) -> Value {
    Value::Object(fields.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

/// JS `String(n)` for a schema bound.
fn n(f: f64) -> Value {
    if f.fract() == 0.0 && f.abs() < 9e15 { Value::from(f as i64) } else { Value::from(f) }
}

fn invalid_type(expected: &str, got: Option<&Value>, path: &[Value]) -> Value {
    let received = type_name(got);
    let message = if received == "undefined" { "Required".to_string() } else { format!("Expected {expected}, received {received}") };
    issue(vec![
        ("code", "invalid_type".into()),
        ("expected", expected.into()),
        ("received", received.into()),
        ("path", path_value(path)),
        ("message", message.into()),
    ])
}

/// Characters as JS counts them (UTF-16 units) for string length checks.
fn js_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// shortcut: a scheme followed by ':' and something, not full WHATWG URL
/// parsing; the http(s) refine that follows covers what the cards need.
fn is_url(s: &str) -> bool {
    s.split_once(':').is_some_and(|(scheme, rest)| {
        !rest.is_empty()
            && scheme.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
            && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
    })
}

/// Parse `v` against `s`, pushing issues; returns the output (`None` = undefined).
pub fn parse(s: &S, v: Option<&Value>, path: &mut Vec<Value>, issues: &mut Vec<Value>) -> Option<Value> {
    match s {
        S::Any => v.cloned(),
        S::Literal(want) => {
            if v != Some(want) {
                issues.push(issue(vec![("code", "invalid_literal".into()), ("expected", want.clone()), ("path", path_value(path)), ("message", "Invalid literal value".into())]));
            }
            v.cloned()
        }
        S::Opt(inner) => match v {
            None => None,
            Some(_) => parse(inner, v, path, issues),
        },
        S::Nullable(inner) => match v {
            Some(Value::Null) => Some(Value::Null),
            _ => parse(inner, v, path, issues),
        },
        S::Default(inner, f) => match v {
            None => {
                let d = f();
                parse(inner, Some(&d), path, issues)
            }
            Some(_) => parse(inner, v, path, issues),
        },
        S::Refine(inner, ok, msg) => {
            // Zod runs a refinement unless the inner parse aborted (type error);
            // failed checks only make it dirty.
            let out = parse(inner, v, path, issues);
            {
                if let Some(o) = &out {
                    if !ok(o) {
                        issues.push(issue(vec![("code", "custom".into()), ("message", (*msg).into()), ("path", path_value(path))]));
                    }
                }
            }
            out
        }
        S::Bool => match v {
            Some(Value::Bool(b)) => Some(Value::Bool(*b)),
            _ => {
                issues.push(invalid_type("boolean", v, path));
                None
            }
        },
        S::Enum(options) => match v {
            Some(Value::String(s)) if options.contains(&s.as_str()) => Some(Value::String(s.clone())),
            Some(Value::String(s)) => {
                let joined = options.iter().map(|o| format!("'{o}'")).collect::<Vec<_>>().join(" | ");
                issues.push(issue(vec![
                    ("received", s.clone().into()),
                    ("code", "invalid_enum_value".into()),
                    ("options", options.iter().map(|o| Value::from(*o)).collect()),
                    ("path", path_value(path)),
                    ("message", format!("Invalid enum value. Expected {joined}, received '{s}'").into()),
                ]));
                None
            }
            _ => {
                // Zod reports enum type errors with the joined options as "expected".
                let joined = options.iter().map(|o| format!("'{o}'")).collect::<Vec<_>>().join(" | ");
                let received = type_name(v);
                let message = if received == "undefined" { "Required".to_string() } else { format!("Expected {joined}, received {received}") };
                issues.push(issue(vec![
                    ("expected", joined.into()),
                    ("received", received.into()),
                    ("code", "invalid_type".into()),
                    ("path", path_value(path)),
                    ("message", message.into()),
                ]));
                None
            }
        },
        S::Str(checks) => {
            let Some(Value::String(s)) = v else {
                issues.push(invalid_type("string", v, path));
                return None;
            };
            for c in checks {
                let bad = match c {
                    StrCheck::Min(m) if js_len(s) < *m => Some(vec![
                        ("code", "too_small".into()),
                        ("minimum", Value::from(*m)),
                        ("type", "string".into()),
                        ("inclusive", true.into()),
                        ("exact", false.into()),
                        ("message", format!("String must contain at least {m} character(s)").into()),
                    ]),
                    StrCheck::Max(m) if js_len(s) > *m => Some(vec![
                        ("code", "too_big".into()),
                        ("maximum", Value::from(*m)),
                        ("type", "string".into()),
                        ("inclusive", true.into()),
                        ("exact", false.into()),
                        ("message", format!("String must contain at most {m} character(s)").into()),
                    ]),
                    StrCheck::Regex(f, msg) if !f(s) => Some(vec![
                        ("validation", "regex".into()),
                        ("code", "invalid_string".into()),
                        ("message", (*msg).into()),
                    ]),
                    StrCheck::Url if !is_url(s) => Some(vec![
                        ("validation", "url".into()),
                        ("code", "invalid_string".into()),
                        ("message", "Invalid url".into()),
                    ]),
                    _ => None,
                };
                if let Some(mut fields) = bad {
                    fields.push(("path", path_value(path)));
                    issues.push(issue(fields));
                }
            }
            Some(Value::String(s.clone()))
        }
        S::Num(checks) => {
            let Some(Value::Number(num)) = v else {
                issues.push(invalid_type("number", v, path));
                return None;
            };
            let x = num.as_f64().unwrap_or(f64::NAN);
            for c in checks {
                let bad: Option<Vec<(&str, Value)>> = match c {
                    NumCheck::Int if x.fract() != 0.0 => Some(vec![
                        ("code", "invalid_type".into()),
                        ("expected", "integer".into()),
                        ("received", "float".into()),
                        ("message", "Expected integer, received float".into()),
                    ]),
                    NumCheck::Min(m) if x < *m => Some(vec![
                        ("code", "too_small".into()),
                        ("minimum", n(*m)),
                        ("type", "number".into()),
                        ("inclusive", true.into()),
                        ("exact", false.into()),
                        ("message", format!("Number must be greater than or equal to {}", crate::json::number(*m)).into()),
                    ]),
                    NumCheck::Max(m) if x > *m => Some(vec![
                        ("code", "too_big".into()),
                        ("maximum", n(*m)),
                        ("type", "number".into()),
                        ("inclusive", true.into()),
                        ("exact", false.into()),
                        ("message", format!("Number must be less than or equal to {}", crate::json::number(*m)).into()),
                    ]),
                    NumCheck::Positive if x <= 0.0 => Some(vec![
                        ("code", "too_small".into()),
                        ("minimum", 0.into()),
                        ("type", "number".into()),
                        ("inclusive", false.into()),
                        ("exact", false.into()),
                        ("message", "Number must be greater than 0".into()),
                    ]),
                    _ => None,
                };
                if let Some(mut fields) = bad {
                    fields.push(("path", path_value(path)));
                    issues.push(issue(fields));
                }
            }
            Some(Value::Number(num.clone()))
        }
        S::Arr(item, max) => {
            let Some(Value::Array(items)) = v else {
                issues.push(invalid_type("array", v, path));
                return None;
            };
            if let Some(m) = max {
                if items.len() > *m {
                    issues.push(issue(vec![
                        ("code", "too_big".into()),
                        ("maximum", Value::from(*m)),
                        ("type", "array".into()),
                        ("inclusive", true.into()),
                        ("exact", false.into()),
                        ("message", format!("Array must contain at most {m} element(s)").into()),
                        ("path", path_value(path)),
                    ]));
                }
            }
            let mut out = Vec::new();
            for (i, it) in items.iter().enumerate() {
                path.push(Value::from(i));
                out.push(parse(item, Some(it), path, issues).unwrap_or(Value::Null));
                path.pop();
            }
            Some(Value::Array(out))
        }
        S::Record(val) => {
            let Some(Value::Object(m)) = v else {
                issues.push(invalid_type("object", v, path));
                return None;
            };
            let mut out = Map::new();
            for (k, it) in m {
                path.push(Value::from(k.clone()));
                if let Some(o) = parse(val, Some(it), path, issues) {
                    out.insert(k.clone(), o);
                }
                path.pop();
            }
            Some(Value::Object(out))
        }
        S::Obj(fields) => {
            let Some(Value::Object(m)) = v else {
                issues.push(invalid_type("object", v, path));
                return None;
            };
            let mut out = Map::new();
            for (k, fs) in fields {
                path.push(Value::from(*k));
                let present = m.get(*k);
                if let Some(o) = parse(fs, present, path, issues) {
                    out.insert(k.to_string(), o);
                }
                path.pop();
            }
            Some(Value::Object(out))
        }
    }
}

/// `schema.safeParse(v)`: output, or the issues.
pub fn safe_parse(s: &S, v: &Value) -> Result<Value, Vec<Value>> {
    let mut issues = Vec::new();
    let out = parse(s, Some(v), &mut Vec::new(), &mut issues);
    if issues.is_empty() { Ok(out.unwrap_or(Value::Null)) } else { Err(issues) }
}

/// `ZodError.message`: the issues as 2-space JSON.
pub fn error_message(issues: &[Value]) -> String {
    crate::json::stringify_pretty(&Value::Array(issues.to_vec()), 2)
}

/// `${path.join('.') || fallback}: ${message}` lines, as the server reports.
pub fn issue_lines(issues: &[Value], fallback: &str) -> Vec<String> {
    issues
        .iter()
        .map(|i| {
            let path: Vec<String> = i["path"]
                .as_array()
                .map(|p| p.iter().map(|s| s.as_str().map(str::to_string).unwrap_or_else(|| s.to_string())).collect())
                .unwrap_or_default();
            let joined = path.join(".");
            format!("{}: {}", if joined.is_empty() { fallback } else { &joined }, i["message"].as_str().unwrap_or(""))
        })
        .collect()
}
