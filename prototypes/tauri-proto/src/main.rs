#![windows_subsystem = "windows"]

use std::time::{SystemTime, UNIX_EPOCH};

/// Called by the page once its first frame is on screen. When the benchmark
/// script set `WAD_T0` (launch time, epoch ms) and `WAD_OUT` (a file path),
/// writes the elapsed milliseconds there.
#[tauri::command]
fn first_frame() {
    let (Ok(t0), Ok(out)) = (std::env::var("WAD_T0"), std::env::var("WAD_OUT")) else {
        return;
    };
    let Ok(t0) = t0.parse::<u128>() else { return };
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let _ = std::fs::write(out, now.saturating_sub(t0).to_string());
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![first_frame])
        .run(tauri::generate_context!())
        .expect("tauri run");
}
