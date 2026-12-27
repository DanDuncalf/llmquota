//! Token usage: local CLI logs, provider catalogs, billing APIs, and the
//! provider_models assembly.

pub mod build;
pub mod catalogs;
pub mod deepseek_platform;
pub mod local;
pub mod pulse;
pub mod tracker;

/// `[...new Set(v)].sort()`: deduplicated, in UTF-16 code unit order.
pub(crate) fn sorted_unique(mut v: Vec<String>) -> Vec<String> {
    v.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    v.dedup();
    v
}
