//! The Launcher: `whatadiff` typed in a terminal (a WSL one on Windows)
//! opens a Viewer on the repo of the current folder.

use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use crate::git::Repo;

/// The file where the install script wrote the Viewer's path, as WSL sees it.
fn viewer_record() -> PathBuf {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"));
    config.join("whatadiff/viewer")
}

fn open(dir: &Path) -> Result<(), String> {
    let repo = Repo::containing(dir)?;
    let record = viewer_record();
    let viewer = std::fs::read_to_string(&record)
        .map(|text| PathBuf::from(text.trim()))
        .map_err(|_| format!("{} is missing. Run install.sh from the whatadiff repo.", record.display()))?;
    let distro = std::env::var("WSL_DISTRO_NAME").ok();
    if distro.is_none() && cfg!(target_os = "linux") {
        return Err("the Launcher only runs inside WSL or on macOS".into());
    }
    let agent = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut command = Command::new(&viewer);
    if let Some(distro) = distro {
        command.arg("--distro").arg(distro);
    }
    command
        .arg("--repo").arg(&repo.root)
        .arg("--agent").arg(agent)
        // A Windows program started in a WSL folder gets a network path as its folder.
        .current_dir(viewer.parent().unwrap_or(Path::new("/")))
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        // Its own group, so closing the terminal does not close the Viewer.
        .process_group(0)
        .spawn()
        .map_err(|e| format!("could not start {}: {e}", viewer.display()))?;
    Ok(())
}

pub fn run(dir: Option<&str>) -> ExitCode {
    match open(Path::new(dir.unwrap_or("."))) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("whatadiff: {message}");
            ExitCode::FAILURE
        }
    }
}
