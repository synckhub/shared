use std::{env, path::PathBuf, process::Command};

const SOURCE: &str = "src/Dictation.swift";

/// Only Swift reaches the newer engine of macOS. It goes into the app itself, so
/// an app has nothing to pack.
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
    let sdk = xcrun(&["--show-sdk-version"]);
    let major = sdk.split('.').next().and_then(|major| major.parse().ok());
    assert!(
        major.is_some_and(|major: u32| major >= 26),
        "dictation requires the macOS 26 SDK or newer, not {sdk}"
    );
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let built = Command::new("xcrun")
        .args(["--sdk", "macosx", "swiftc", "-swift-version", "6", "-O"])
        .args(["-emit-library", "-static", "-parse-as-library"])
        .args(["-module-name", "Dictation"])
        .args(["-target", &format!("{arch}-apple-macosx12.0")])
        .arg(SOURCE)
        .arg("-o")
        .arg(out.join("libDictationSwift.a"))
        .status()
        .expect("run swiftc");
    assert!(built.success(), "build {SOURCE}");
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=DictationSwift");
    // The runtime of Swift is part of macOS. What it lacks on an older one is
    // beside the compiler.
    println!(
        "cargo:rustc-link-search=native={}/usr/lib/swift",
        xcrun(&["--show-sdk-path"])
    );
    let compiler = PathBuf::from(xcrun(&["--find", "swiftc"]));
    let beside = compiler.parent().unwrap().join("../lib/swift/macosx");
    println!("cargo:rustc-link-search=native={}", beside.display());
}

fn xcrun(args: &[&str]) -> String {
    let told = Command::new("xcrun")
        .args(["--sdk", "macosx"])
        .args(args)
        .output()
        .expect("run xcrun");
    assert!(told.status.success(), "find the macOS SDK with xcrun");
    String::from_utf8(told.stdout).unwrap().trim().to_owned()
}
