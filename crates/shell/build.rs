use std::{env, path::PathBuf, process::Command};

/// Apple's local model, which macOS offers to Swift alone.
const SOURCE: &str = "src/local_ai/FoundationModel.swift";

fn main() {
    println!("cargo:rerun-if-changed={SOURCE}");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("aarch64") => "arm64",
        Ok("x86_64") => "x86_64",
        other => panic!("unsupported Mac architecture: {other:?}"),
    };
    let sdk = Command::new("xcrun")
        .args(["--sdk", "macosx", "--show-sdk-version"])
        .output()
        .expect("query macOS SDK version");
    assert!(sdk.status.success(), "locate the macOS SDK with xcrun");
    let sdk = String::from_utf8(sdk.stdout).expect("SDK version");
    let sdk: u32 = sdk
        .split('.')
        .next()
        .unwrap()
        .trim()
        .parse()
        .expect("SDK major version");
    assert!(
        sdk >= 26,
        "building the Swift library requires the macOS 26 SDK or newer"
    );

    let path = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("libLocalAI.dylib");
    let mut swift = Command::new("xcrun");
    swift
        .args([
            "--sdk",
            "macosx",
            "swiftc",
            "-swift-version",
            "6",
            "-O",
            "-emit-library",
            "-target",
            &format!("{arch}-apple-macosx13.0"),
            "-module-name",
            "LocalAI",
            "-Xlinker",
            "-weak_framework",
            "-Xlinker",
            "FoundationModels",
            "-Xlinker",
            "-install_name",
            "-Xlinker",
            "@rpath/libLocalAI.dylib",
        ])
        .arg(SOURCE)
        .arg("-o")
        .arg(&path);
    if sdk >= 27 {
        swift.args(["-D", "HAS_MODEL_TOKEN_COUNT"]);
    }
    assert!(
        swift.status().expect("run swiftc").success(),
        "build the Swift library"
    );
    println!("cargo:rustc-env=LOCAL_AI_BUILD_LIBRARY={}", path.display());
}
