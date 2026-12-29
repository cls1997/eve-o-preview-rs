#[cfg(target_os = "macos")]
fn macos() {
    use std::{env, path::PathBuf, process::Command};
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let source = "src/platform/mac/Eve.m";
    println!("cargo:rerun-if-changed=src/platform/mac");
    let obj = out.join("Eve.o");
    assert!(
        Command::new("xcrun")
            .args([
                "clang",
                "-fobjc-arc",
                "-fmodules",
                "-O2",
                "-Wall",
                "-mmacosx-version-min=26.0",
                "-c",
                source,
                "-o"
            ])
            .arg(&obj)
            .status()
            .unwrap()
            .success()
    );
    println!("cargo:rustc-link-arg={}", obj.display());
    for name in [
        "AppKit",
        "ApplicationServices",
        "Foundation",
        "CoreGraphics",
        "ScreenCaptureKit",
        "CoreMedia",
        "CoreVideo",
        "CoreImage",
        "QuartzCore",
        "Metal",
    ] {
        println!("cargo:rustc-link-lib=framework={name}");
    }
}
fn main() {
    #[cfg(target_os = "macos")]
    macos();
    tauri_build::build()
}
