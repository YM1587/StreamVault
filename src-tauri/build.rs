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
    tauri_build::build();
}
