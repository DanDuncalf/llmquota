// package.json stays the single version source (AGENTS.md); expose it as
// LLMQUOTA_VERSION.
fn main() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../package.json");
    println!("cargo:rerun-if-changed={}", path.display());
    let text = std::fs::read_to_string(&path).expect("package.json");
    let version = text
        .lines()
        .find_map(|l| l.trim().strip_prefix("\"version\":"))
        .map(|v| v.trim().trim_end_matches(',').trim_matches('"').to_string())
        .expect("version in package.json");
    println!("cargo:rustc-env=LLMQUOTA_VERSION={version}");
}
