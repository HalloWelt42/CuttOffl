//! Bau der App-Hülle. Prüft, dass die Fassung im Arbeitsbereich (Cargo.toml) der zentralen Fassung in version.json
//! entspricht, und dass die Git-Hooks des Projekts eingeschaltet sind (Versionszwang).

use std::path::Path;

fn main() {
    let zentral = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../version.json");
    println!("cargo:rerun-if-changed={}", zentral.display());
    let inhalt =
        std::fs::read_to_string(&zentral).unwrap_or_else(|e| panic!("{} nicht lesbar: {e}", zentral.display()));
    let json: serde_json::Value = serde_json::from_str(&inhalt).expect("version.json ist gültiges JSON");
    let fassung = json["version"].as_str().expect("version.json enthält das Feld version");
    assert_eq!(fassung, env!("CARGO_PKG_VERSION"), "Fassung in version.json und in Cargo.toml müssen gleich sein");
    let wurzel = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    if wurzel.join(".git").exists() {
        let hooks =
            std::process::Command::new("git").arg("-C").arg(&wurzel).args(["config", "core.hooksPath"]).output();
        let eingestellt = hooks.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
        assert_eq!(
            eingestellt, "tools/git-hooks",
            "Git-Hooks nicht eingeschaltet: git config core.hooksPath tools/git-hooks"
        );
    }
    tauri_build::build();
}
