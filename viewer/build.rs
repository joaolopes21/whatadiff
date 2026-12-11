fn main() {
    // Without this, a new icon reaches the exe only after some other file changes.
    println!("cargo:rerun-if-changed=icons/icon.ico");
    tauri_build::build()
}
