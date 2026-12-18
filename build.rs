//! Embed the same 11-size icon for native MSVC and cargo-xwin builds.
use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=docs/assets/orbit-hub.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo OUT_DIR"));
    let rc = out.join("orbit.rc");
    let res = out.join("orbit.res");
    fs::write(&rc, "101 ICON \"docs/assets/orbit-hub.ico\"\n").expect("write icon resource");
    let compiler = if cfg!(windows) { "rc.exe" } else { "llvm-rc" };
    let status = Command::new(compiler)
        .arg("/FO")
        .arg(&res)
        .arg(rc)
        .status()
        .expect("Windows resource compiler");
    assert!(status.success(), "failed to embed Orbit Hub icon");
    println!("cargo:rustc-link-arg-bin=OrbitHub={}", res.display());
}
