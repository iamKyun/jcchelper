use std::{env, fs, path::PathBuf};

// Only these packaged recordings may be embedded. An absent line is silent
// unless the player separately enabled the corresponding short sound.
fn voice_catalog() {
    println!("cargo:rerun-if-changed=sounds");
    let mut files = String::from("&[\n");
    for id in [
        "buy", "deploy", "restore", "equip", "position", "hold", "level", "roll",
    ] {
        let path = format!("sounds/voice/{id}.wav");
        if std::path::Path::new(&path).is_file() {
            files.push_str(&format!(
                r#"("{id}", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/{path}"))),"#
            ));
        }
    }
    files.push(']');
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("voice_catalog.rs"), files).expect("无法生成柯基语音目录");
}

fn main() {
    // Rust's --release controls optimization only. Local builds, including
    // direct cargo builds, must not look like a published release.
    println!("cargo:rerun-if-env-changed=BUDDY_BUILD_CHANNEL");
    println!("cargo:rerun-if-changed=icons/icon.ico");
    println!("cargo:rerun-if-changed=icons/icon.png");
    println!("cargo:rerun-if-changed=assets/overlay");
    let base = env!("CARGO_PKG_VERSION");
    let channel = if cfg!(feature = "smoke") {
        "beta".into()
    } else {
        env::var("BUDDY_BUILD_CHANNEL").unwrap_or_else(|_| "alpha".into())
    };
    let version = match channel.as_str() {
        "alpha" | "beta" => format!("{base}-{channel}"),
        "stable" => base.to_owned(),
        _ => panic!("BUDDY_BUILD_CHANNEL must be alpha, beta or stable"),
    };

    // Both tauri-build (Windows resources) and generate_context! (WebView
    // metadata) must see the same version. Preserve other Tauri overrides.
    let mut config: serde_json::Value = env::var("TAURI_CONFIG")
        .map(|s| serde_json::from_str(&s).expect("Invalid TAURI_CONFIG"))
        .unwrap_or_else(|_| serde_json::json!({}));
    config["version"] = version.clone().into();
    let config = config.to_string();
    env::set_var("TAURI_CONFIG", &config);
    println!("cargo:rustc-env=TAURI_CONFIG={config}");
    println!("cargo:rustc-env=BUDDY_APP_VERSION={version}");
    voice_catalog();
    tauri_build::build()
}
