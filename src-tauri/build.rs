use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=../.git/HEAD");
    let commit = std::env::var("GITHUB_SHA").ok().or_else(|| {
        let output = Command::new("git")
            .args(["rev-parse", "HEAD"])
            .output()
            .ok()?;
        output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
    });
    if let Some(commit) = commit.filter(|value| !value.is_empty()) {
        println!("cargo:rustc-env=STREAMVAULT_GIT_COMMIT={commit}");
    }
    // Debug runs resolve the media tools on PATH. Only packaged builds
    // need Tauri to copy target-specific sidecar binaries.
    if tauri_build::is_dev() && std::env::var("PROFILE").as_deref() == Ok("debug") {
        let mut config: serde_json::Value = std::env::var("TAURI_CONFIG")
            .ok()
            .map(|json| serde_json::from_str(&json).expect("invalid Tauri config override"))
            .unwrap_or_else(|| serde_json::json!({}));
        config["bundle"]["externalBin"] = serde_json::json!([]);
        config["bundle"]["resources"] = serde_json::json!(["../THIRD_PARTY_NOTICES.md"]);
        std::env::set_var("TAURI_CONFIG", config.to_string());
    }
    tauri_build::build();
}
