//! The icon of an app on Windows, and what Explorer and Task Manager say about
//! it. An app calls this in its `build.rs`.
use std::{env, fs, path::PathBuf};

/// `name` is what the app calls itself and `icon` a file in its folder. The
/// program is called as the package.
pub fn embed(name: &str, icon: &str) {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={icon}");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let package = env::var("CARGO_PKG_NAME").expect("package name");
    let version = env::var("CARGO_PKG_VERSION").expect("package version");
    let folder = PathBuf::from(env::var_os("OUT_DIR").expect("output folder"));
    let resources = folder.join("windows.rc");
    fs::write(&resources, include_str!("../windows.rc")).expect("write the resources");
    // Beside the resources, which name it.
    fs::copy(icon, folder.join("app.ico")).expect("copy the icon");
    embed_resource::compile_for(
        &resources,
        [&package],
        [
            format!("APP_NAME=\"{name}\""),
            format!("APP_FILE=\"{package}.exe\""),
            format!("APP_VERSION={},0", version.replace('.', ",")),
            format!("APP_VERSION_TEXT=\"{version}\""),
        ],
    )
    .manifest_required()
    .expect("embed the Windows resources");
}
