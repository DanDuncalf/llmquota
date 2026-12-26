//! Wall clock. With the `parity` feature, `PARITY_CLOCK_FILE` (integer ms)
//! overrides it, as the TypeScript fake-clock preload does; shipped builds
//! carry no test hook.

pub fn now_ms() -> i64 {
    #[cfg(feature = "parity")]
    if let Some(ms) = std::env::var_os("PARITY_CLOCK_FILE")
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|s| s.trim().parse().ok())
    {
        return ms;
    }
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}
