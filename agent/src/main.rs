//! One Linux program with two jobs. Typed by the user it is the Launcher.
//! Started by the Viewer with `agent` it is the Agent of the current folder.

mod git;
mod launcher;
mod ports;
mod search;
mod serve;
mod watch;

use std::process::ExitCode;

const USAGE: &str = "usage: whatadiff [folder]

Opens a window on the git repo that contains the folder, or the current
folder when none is given.";

fn main() -> ExitCode {
    let argument = std::env::args().nth(1);
    match argument.as_deref() {
        Some("agent") => serve::run(),
        Some("-h" | "--help") => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some("-V" | "--version") => {
            println!("whatadiff {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        dir => launcher::run(dir),
    }
}
