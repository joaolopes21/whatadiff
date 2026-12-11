#![windows_subsystem = "windows"]

//! The Viewer: one Windows window on one repo. The page draws everything and
//! speaks to the Agent by itself. This side starts the Agent inside WSL,
//! carries the lines between the two, and keeps one window per repo.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::ipc::{Channel, Response};
use tauri::{Manager, State, WebviewWindow, WindowEvent};

const RECENT_LIMIT: usize = 20;

/// A repo to show: the WSL distro it is in, its path there, and the Agent
/// program to start for it.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
struct Target {
    distro: String,
    repo: String,
    agent: String,
}

struct Agent {
    child: Child,
    stdin: ChildStdin,
}

struct Viewer {
    target: Option<Target>,
    recent: Vec<Target>,
    agent: Mutex<Option<Agent>>,
    /// The file that marks this window as the one of its repo. Held open until the Viewer ends.
    claim: Option<std::fs::File>,
}

/// Reads `--distro <name> --repo <path> --agent <path>`, as the Launcher passes them.
fn target_from_args() -> Option<Target> {
    let args: Vec<String> = std::env::args().collect();
    let value = |flag: &str| args.iter().position(|a| a == flag).and_then(|at| args.get(at + 1)).cloned();
    Some(Target { distro: value("--distro")?, repo: value("--repo")?, agent: value("--agent")? })
}

/// The folder the install script puts the Viewer in. It also holds what the
/// Viewer remembers.
fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("whatadiff")
}

fn read_recent() -> Vec<Target> {
    std::fs::read(home().join("recent.json")).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

/// Puts `target` first in the Recent repos and saves them.
fn remember(target: &Target, mut recent: Vec<Target>) -> Vec<Target> {
    recent.retain(|other| (&other.distro, &other.repo) != (&target.distro, &target.repo));
    recent.insert(0, target.clone());
    recent.truncate(RECENT_LIMIT);
    let _ = std::fs::create_dir_all(home());
    let _ = std::fs::write(home().join("recent.json"), serde_json::to_vec_pretty(&recent).unwrap_or_default());
    recent
}

#[tauri::command]
fn session(viewer: State<Viewer>) -> serde_json::Value {
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "distro": viewer.target.as_ref().map(|t| &t.distro),
        "repo": viewer.target.as_ref().map(|t| &t.repo),
        "recent": viewer.recent.iter().map(|t| json!({ "distro": t.distro, "repo": t.repo })).collect::<Vec<_>>(),
    })
}

fn wsl(target: &Target) -> Command {
    let mut command = Command::new("wsl.exe");
    command.args(["-d", &target.distro, "--cd", &target.repo, "--exec", &target.agent, "agent"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// Starts the Agent of this window's repo and sends every line it writes to
/// the page. When the Agent ends, the page receives a `closed` event with
/// whatever it, or `wsl.exe`, said that was not a message.
#[tauri::command]
fn connect(channel: Channel<Response>, viewer: State<Viewer>) -> Result<(), String> {
    let target = viewer.target.as_ref().ok_or("this window has no repo")?;
    let mut child = wsl(target)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("could not start wsl.exe: {e}"))?;
    let stdin = child.stdin.take().expect("piped");
    let mut stdout = BufReader::new(child.stdout.take().expect("piped"));
    let mut stderr = child.stderr.take().expect("piped");
    if let Some(mut previous) = viewer.agent.lock().unwrap().replace(Agent { child, stdin }) {
        let _ = previous.child.kill();
    }

    std::thread::spawn(move || {
        let mut noise = String::new();
        let mut line = Vec::new();
        while stdout.read_until(b'\n', &mut line).is_ok_and(|read| read > 0) {
            let text = String::from_utf8_lossy(&line);
            if text.starts_with('{') {
                // The page receives the line as the JSON it is, with no second encoding.
                if channel.send(Response::new(text.trim_end().to_owned())).is_err() {
                    return;
                }
            } else {
                // wsl.exe reports its own errors in UTF-16.
                noise.push_str(&text.replace('\0', ""));
            }
            line.clear();
        }
        let mut errors = Vec::new();
        let _ = stderr.read_to_end(&mut errors);
        noise.push_str(&String::from_utf8_lossy(&errors).replace('\0', ""));
        let _ = channel.send(Response::new(json!({ "event": "closed", "message": noise.trim() }).to_string()));
    });
    Ok(())
}

#[tauri::command]
fn send(line: String, viewer: State<Viewer>) -> Result<(), String> {
    let mut agent = viewer.agent.lock().unwrap();
    let agent = agent.as_mut().ok_or("the Agent is not running")?;
    writeln!(agent.stdin, "{line}").and_then(|()| agent.stdin.flush()).map_err(|e| e.to_string())
}

/// Opens one of the Recent repos in a window of its own, and closes this one.
#[tauri::command]
fn open_recent(index: usize, viewer: State<Viewer>, app: tauri::AppHandle) -> Result<(), String> {
    let target = viewer.recent.get(index).ok_or("no such Recent repo")?;
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    Command::new(program)
        .args(["--distro", &target.distro, "--repo", &target.repo, "--agent", &target.agent])
        .spawn()
        .map_err(|e| e.to_string())?;
    app.exit(0);
    Ok(())
}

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

/// One window per repo. The window of a repo keeps a file open that no other
/// program may write, with its window handle inside. A second start for the
/// same repo finds the file taken, reads the handle and brings that window to
/// the front.
#[cfg(windows)]
mod one_window {
    use std::fs::{File, OpenOptions};
    use std::io::{Read, Write};
    use std::os::windows::fs::OpenOptionsExt;
    use std::path::PathBuf;
    use std::time::Duration;

    const SHARE_READ: u32 = 1;
    const SHARE_READ_WRITE: u32 = 3;
    const SW_RESTORE: i32 = 9;

    #[link(name = "user32")]
    extern "system" {
        fn SetForegroundWindow(window: isize) -> i32;
        fn GetForegroundWindow() -> isize;
        fn GetWindowThreadProcessId(window: isize, process: *mut u32) -> u32;
        fn AttachThreadInput(from: u32, to: u32, attach: i32) -> i32;
        fn ShowWindow(window: isize, command: i32) -> i32;
        fn IsIconic(window: isize) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThreadId() -> u32;
    }

    /// Windows lets a program take the front only when it holds the keyboard.
    /// Started from a terminal through WSL, this one may not. Sharing input
    /// with the window that is in front for a moment gives it that right.
    unsafe fn bring_to_front(window: isize) {
        if IsIconic(window) != 0 {
            ShowWindow(window, SW_RESTORE);
        }
        let front = GetWindowThreadProcessId(GetForegroundWindow(), std::ptr::null_mut());
        let here = GetCurrentThreadId();
        AttachThreadInput(here, front, 1);
        SetForegroundWindow(window);
        AttachThreadInput(here, front, 0);
    }

    /// Takes the repo's file. Fails when a window already holds it.
    pub fn claim(file: &PathBuf) -> Option<File> {
        let _ = std::fs::create_dir_all(file.parent()?);
        OpenOptions::new().write(true).create(true).truncate(true).share_mode(SHARE_READ).open(file).ok()
    }

    pub fn record(mut file: &File, window: isize) {
        let _ = write!(file, "{window}");
        let _ = file.flush();
    }

    /// Brings the window that holds the file to the front. That window may
    /// still be starting, so the handle is waited for.
    pub fn focus_owner(file: &PathBuf) {
        for _ in 0..60 {
            let mut text = String::new();
            if let Ok(mut owner) = OpenOptions::new().read(true).share_mode(SHARE_READ_WRITE).open(file) {
                let _ = owner.read_to_string(&mut text);
            }
            if let Ok(window) = text.trim().parse::<isize>() {
                return unsafe { bring_to_front(window) };
            }
            std::thread::sleep(Duration::from_millis(50));
        }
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

/// Turns off the browser's own shortcuts (Ctrl+P prints, Ctrl+F finds in the
/// page, F5 reloads), which the page uses as VS Code does. Copy, paste and
/// moving in text stay.
#[cfg(windows)]
fn turn_off_browser_shortcuts(window: &WebviewWindow) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings3;
    use windows_core::Interface;

    let _ = window.with_webview(|webview| unsafe {
        let Ok(settings) = webview.controller().CoreWebView2().and_then(|core| core.Settings()) else { return };
        if let Ok(settings) = settings.cast::<ICoreWebView2Settings3>() {
            let _ = settings.SetAreBrowserAcceleratorKeysEnabled(false);
        }
    });
}

fn main() {
    let target = target_from_args();
    let mut claim = None;
    #[cfg(windows)]
    if let Some(target) = &target {
        let mut hasher = DefaultHasher::new();
        (&target.distro, &target.repo).hash(&mut hasher);
        let file = home().join("windows").join(format!("{:016x}", hasher.finish()));
        claim = one_window::claim(&file);
        if claim.is_none() {
            return one_window::focus_owner(&file);
        }
    }
    let recent = match &target {
        Some(target) => remember(target, read_recent()),
        None => read_recent(),
    };
    let title = target.as_ref().map(|t| {
        let name = t.repo.trim_end_matches('/').rsplit('/').next().unwrap_or("/");
        format!("{name} — whatadiff")
    });

    tauri::Builder::default()
        .manage(Viewer { target, recent, agent: Mutex::new(None), claim })
        .invoke_handler(tauri::generate_handler![session, connect, send, open_recent, mark])
        .setup(move |app| {
            let window = app.get_webview_window("main").expect("the window of tauri.conf.json");
            if let Some(title) = &title {
                let _ = window.set_title(title);
            }
            #[cfg(windows)]
            {
                turn_off_browser_shortcuts(&window);
                if let (Some(file), Ok(handle)) = (&app.state::<Viewer>().claim, window.hwnd()) {
                    one_window::record(file, handle.0 as isize);
                }
            }
            Ok(())
        })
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
