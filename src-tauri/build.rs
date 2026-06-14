fn main() {
    #[cfg(target_os = "macos")]
    build_macos_speech_bridge();
    tauri_build::build()
}

#[cfg(target_os = "macos")]
fn build_macos_speech_bridge() {
    use std::{env, path::PathBuf, process::Command};

    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR is required"));
    let source = "src/providers/transcription/macos_speech.m";
    let object = out_dir.join("macos_speech.o");
    let archive = out_dir.join("libmeeting_minutes_macos_speech.a");

    assert!(
        Command::new("xcrun")
            .args(["clang", "-fobjc-arc", "-fblocks", "-c", source, "-o"])
            .arg(&object)
            .status()
            .expect("failed to start clang")
            .success(),
        "failed to compile macOS Speech bridge"
    );
    assert!(
        Command::new("xcrun")
            .args(["ar", "crs"])
            .arg(&archive)
            .arg(&object)
            .status()
            .expect("failed to start ar")
            .success(),
        "failed to archive macOS Speech bridge"
    );

    println!("cargo:rerun-if-changed={source}");
    println!("cargo:rustc-link-search=native={}", out_dir.display());
    println!("cargo:rustc-link-lib=static=meeting_minutes_macos_speech");
    println!("cargo:rustc-link-lib=framework=Speech");
    println!("cargo:rustc-link-lib=framework=Foundation");
}
