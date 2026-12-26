//! llmquotad — the per-user daemon. M1: a headless server configured from the
//! environment (`API_HOST`, `API_PORT`, `LLMQUOTA_ROOT`, `LLMQUOTA_DATA`).

#[tokio::main]
async fn main() {
    let cfg = llmquota_server::Config::from_env();
    if let Err(e) = llmquota_server::serve(cfg).await {
        eprintln!("llmquotad: {e}");
        std::process::exit(1);
    }
}
