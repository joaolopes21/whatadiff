//! On Windows, puts the app icon in the executable as icon 1, where GPUI looks for the window's icon.

use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=icons/icon.ico");
    println!("cargo:rerun-if-changed=icons/whatadiff.rc");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let object = PathBuf::from(std::env::var("OUT_DIR").expect("cargo sets OUT_DIR")).join("icon.o");
    let status = Command::new("x86_64-w64-mingw32-windres")
        .args(["-I", "icons", "-O", "coff", "icons/whatadiff.rc", "-o"])
        .arg(&object)
        .status()
        .expect("x86_64-w64-mingw32-windres, from llvm-mingw, compiles the icon. build.sh fetches it.");
    assert!(status.success(), "windres could not compile icons/whatadiff.rc");
    println!("cargo:rustc-link-arg-bins={}", object.display());
}
