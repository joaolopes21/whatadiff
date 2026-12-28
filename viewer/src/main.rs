#![windows_subsystem = "windows"]

//! The Viewer: one window on one repo. It starts the Agent of the repo, asks
//! it for the repo's state and draws it.

mod agent;
mod assets;
mod editor;
mod explorer;
mod fuzzy;
mod graph;
mod icons;
mod languages;
mod picker;
mod ports;
mod rows;
mod scm;
mod search;
mod themes;
mod workspace;

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui_kit::{AppContext as _, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size};
use serde::{Deserialize, Serialize};

const RECENT_LIMIT: usize = 20;

/// A repo to show: the WSL distro it is in on Windows, its path, and the
/// Agent program to start for it.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Target {
    #[serde(default)]
    pub distro: Option<String>,
    pub repo: String,
    pub agent: String,
}

impl Target {
    pub fn name(&self) -> &str {
        self.repo.trim_end_matches('/').rsplit('/').next().filter(|name| !name.is_empty()).unwrap_or("/")
    }
}

/// Reads `--repo <path> --agent <path>`, and `--distro <name>` on Windows, as the Launcher passes them.
fn target_from_args() -> Option<Target> {
    let args: Vec<String> = std::env::args().collect();
    let value = |flag: &str| args.iter().position(|a| a == flag).and_then(|at| args.get(at + 1)).cloned();
    Some(Target { distro: value("--distro"), repo: value("--repo")?, agent: value("--agent")? })
}

/// The folder that holds what the Viewer remembers.
pub fn home() -> PathBuf {
    #[cfg(windows)]
    let base = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default());
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"));
    base.join("whatadiff")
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

/// Opens one of the Recent repos in a window of its own.
pub fn open_recent(target: &Target) {
    if let Ok(program) = std::env::current_exe() {
        let mut command = std::process::Command::new(program);
        if let Some(distro) = &target.distro {
            command.args(["--distro", distro]);
        }
        let _ = command.args(["--repo", &target.repo, "--agent", &target.agent]).spawn();
    }
}

/// When the benchmark script set `WAD_T0` (launch time, epoch ms) and
/// `WAD_OUT` (a file path), appends `name=elapsed_ms` to that file.
pub fn mark(name: &str) {
    let (Ok(t0), Ok(out)) = (std::env::var("WAD_T0"), std::env::var("WAD_OUT")) else { return };
    let Ok(t0) = t0.parse::<u128>() else { return };
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(out) {
        use std::io::Write;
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
    unsafe extern "system" {
        fn SetForegroundWindow(window: isize) -> i32;
        fn GetForegroundWindow() -> isize;
        fn GetWindowThreadProcessId(window: isize, process: *mut u32) -> u32;
        fn AttachThreadInput(from: u32, to: u32, attach: i32) -> i32;
        fn ShowWindow(window: isize, command: i32) -> i32;
        fn IsIconic(window: isize) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThreadId() -> u32;
    }

    /// Windows lets a program take the front only when it holds the keyboard.
    /// Started from a terminal through WSL, this one may not. Sharing input
    /// with the window that is in front for a moment gives it that right.
    unsafe fn bring_to_front(window: isize) {
        unsafe {
            if IsIconic(window) != 0 {
                ShowWindow(window, SW_RESTORE);
            }
            let front = GetWindowThreadProcessId(GetForegroundWindow(), std::ptr::null_mut());
            let here = GetCurrentThreadId();
            AttachThreadInput(here, front, 1);
            SetForegroundWindow(window);
            AttachThreadInput(here, front, 0);
        }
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

    /// The Win32 handle of a window, to record in its repo's file.
    pub fn handle(window: &gpui_kit::Window) -> Option<isize> {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        match HasWindowHandle::window_handle(window).ok()?.as_raw() {
            RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
            _ => None,
        }
    }
}

/// One window per repo. On macOS the window of a repo listens on a socket
/// named after the repo. A second start for the same repo reaches it there,
/// which asks it to come to the front, and ends.
#[cfg(unix)]
mod one_window {
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::Path;

    pub enum Claim {
        Taken(UnixListener),
        /// A window already listens on the socket, and was asked to come to the front.
        Elsewhere,
        /// The socket could not be made. The window opens without it.
        Failed,
    }

    pub fn claim(socket: &Path) -> Claim {
        if UnixStream::connect(socket).is_ok() {
            return Claim::Elsewhere;
        }
        if let Some(folder) = socket.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        // Left by a window that did not end cleanly.
        let _ = std::fs::remove_file(socket);
        match UnixListener::bind(socket) {
            Ok(listener) => Claim::Taken(listener),
            Err(error) => {
                eprintln!("whatadiff: {}: {error}", socket.display());
                Claim::Failed
            }
        }
    }

    /// Calls `focus` each time another start for the same repo knocks.
    pub fn listen(listener: UnixListener, cx: &mut gpui_kit::App) {
        let (knocked, mut knocks) = futures::channel::mpsc::unbounded::<()>();
        std::thread::spawn(move || {
            for _ in listener.incoming() {
                if knocked.unbounded_send(()).is_err() {
                    return;
                }
            }
        });
        cx.spawn(async move |cx| {
            use futures::StreamExt as _;
            while knocks.next().await.is_some() {
                let _ = cx.update(|cx| {
                    cx.activate(true);
                    for window in cx.windows() {
                        let _ = window.update(cx, |_, window, _| window.activate_window());
                    }
                });
            }
        })
        .detach();
    }
}

/// The name of the file that stands for a repo's window.
fn window_file(target: &Target) -> PathBuf {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    (target.distro.as_deref().unwrap_or_default(), &target.repo).hash(&mut hasher);
    home().join("windows").join(format!("{:016x}", hasher.finish()))
}

fn main() {
    let target = target_from_args();
    #[cfg(windows)]
    let claim = match &target {
        Some(target) => {
            let file = window_file(target);
            match one_window::claim(&file) {
                Some(claim) => Some(claim),
                None => return one_window::focus_owner(&file),
            }
        }
        None => None,
    };
    #[cfg(unix)]
    let claim = match &target {
        Some(target) => match one_window::claim(&window_file(target).with_extension("sock")) {
            one_window::Claim::Taken(listener) => Some(listener),
            one_window::Claim::Elsewhere => return,
            one_window::Claim::Failed => None,
        },
        None => None,
    };
    let recent = match &target {
        Some(target) => remember(target, read_recent()),
        None => read_recent(),
    };
    let title = match &target {
        Some(target) => format!("{} — whatadiff", target.name()),
        None => "whatadiff".to_owned(),
    };

    gpui_kit::application().with_assets(assets::Assets).run(move |cx| {
        gpui_kit::init(cx);
        assets::load_fonts(cx);
        themes::init(cx);
        workspace::init(cx);
        #[cfg(unix)]
        if let Some(listener) = claim {
            one_window::listen(listener, cx);
        }
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1280.), px(820.)), cx))),
            window_min_size: Some(size(px(480.), px(320.))),
            titlebar: Some(TitlebarOptions { title: Some(title.into()), ..Default::default() }),
            app_id: Some("whatadiff".into()),
            ..Default::default()
        };
        gpui_kit::open_window(options, cx, move |window, cx| {
            #[cfg(windows)]
            if let Some(file) = claim {
                if let Some(handle) = one_window::handle(window) {
                    one_window::record(&file, handle);
                }
                // The file stays taken while the window lives, which is until the process ends.
                std::mem::forget(file);
            }
            cx.new(|cx| workspace::Workspace::new(target, recent, window, cx))
        })
        .detach();
        // On macOS an app outlives its windows unless it says otherwise.
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        cx.activate(true);
    });
}
