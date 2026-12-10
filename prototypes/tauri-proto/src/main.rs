#![windows_subsystem = "windows"]

use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::{Manager, WebviewWindow, WindowEvent};

/// Called by the page when a moment worth timing is on screen. When the
/// benchmark script set `WAD_T0` (launch time, epoch ms) and `WAD_OUT` (a file
/// path), appends `name=elapsed_ms` to that file.
#[tauri::command]
fn mark(name: String) {
    let (Ok(t0), Ok(out)) = (std::env::var("WAD_T0"), std::env::var("WAD_OUT")) else {
        return;
    };
    let Ok(t0) = t0.parse::<u128>() else { return };
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(out) {
        let _ = write!(file, "{name}={} ", now.saturating_sub(t0));
    }
}

/// Asks WebView2 to give memory back while the window is minimized, and to
/// take it again when the window returns. Only a change of state reaches
/// WebView2, so opening the window calls nothing.
#[cfg(windows)]
fn release_memory_while_minimized(window: &WebviewWindow) {
    use std::sync::atomic::{AtomicBool, Ordering};
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    use windows_core::Interface;

    static MINIMIZED: AtomicBool = AtomicBool::new(false);
    let minimized = window.is_minimized().unwrap_or(false);
    if MINIMIZED.swap(minimized, Ordering::Relaxed) == minimized {
        return;
    }
    let level = if minimized {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
    } else {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
    };
    let _ = window.with_webview(move |webview| unsafe {
        let Ok(core) = webview.controller().CoreWebView2() else { return };
        if let Ok(core) = core.cast::<ICoreWebView2_19>() {
            let _ = core.SetMemoryUsageTargetLevel(level);
        }
    });
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![mark])
        .on_window_event(|window, event| {
            // Windows reports a minimize as a resize.
            #[cfg(windows)]
            if matches!(event, WindowEvent::Resized(_)) {
                if let Some(window) = window.app_handle().get_webview_window(window.label()) {
                    release_memory_while_minimized(&window);
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("tauri run");
}
