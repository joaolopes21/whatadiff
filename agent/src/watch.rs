//! Tells the Viewer that the repo changed. Watches every folder git does not
//! ignore, and the files of the git directory that move with the index, HEAD
//! and the refs. Ignored folders are left out, so a build that writes
//! thousands of files into one costs nothing.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use inotify::{EventMask, Inotify, WatchDescriptor, WatchMask, Watches};

use crate::git::Repo;

/// Changes closer together than this are reported as one.
const QUIET: Duration = Duration::from_millis(120);
/// A repo that never goes quiet is still reported this often.
const LONGEST_WAIT: Duration = Duration::from_millis(800);
/// The report names at most this many paths.
const MAX_PATHS: usize = 64;

type Folders = Arc<Mutex<HashMap<WatchDescriptor, PathBuf>>>;

/// Starts watching and calls `report` with the changed paths, the last one
/// changed last, relative to the repo when they are inside it.
pub fn start(repo: Arc<Repo>, report: impl Fn(Vec<String>) + Send + 'static) -> Result<(), String> {
    let mut inotify = Inotify::init().map_err(|e| format!("inotify: {e}"))?;
    let watches = inotify.watches();
    let folders: Folders = Arc::default();
    let (changed, changes) = channel::<PathBuf>();

    let mut watched = BTreeSet::new();
    watch_folders(&repo, &watches, &folders, &mut watched);

    let reader_folders = folders.clone();
    let again = changed.clone();
    std::thread::spawn(move || {
        let mut buffer = [0; 16 << 10];
        while let Ok(events) = inotify.read_events_blocking(&mut buffer) {
            for event in events {
                let mut folders = reader_folders.lock().unwrap();
                if event.mask.contains(EventMask::IGNORED) {
                    folders.remove(&event.wd);
                    continue;
                }
                let folder = folders.get(&event.wd).cloned().unwrap_or_default();
                let _ = changed.send(event.name.map_or(folder.clone(), |name| folder.join(name)));
            }
        }
    });

    std::thread::spawn(move || {
        while let Ok(first) = changes.recv() {
            let started = Instant::now();
            // In the order they changed, each path once, at its last change.
            let mut paths = vec![first];
            while started.elapsed() < LONGEST_WAIT {
                match changes.recv_timeout(QUIET) {
                    Ok(path) => {
                        paths.retain(|other| *other != path);
                        paths.push(path);
                    }
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
            // A new folder may have received files before it was watched, so
            // one more round looks at it again.
            if watch_folders(&repo, &watches, &folders, &mut watched) {
                let _ = again.send(repo.root.clone());
            }
            report(relative(&repo.root, &paths));
        }
    });
    Ok(())
}

/// Watches the folders that are not watched yet. Says whether the set of
/// folders changed.
fn watch_folders(repo: &Repo, watches: &Watches, folders: &Folders, watched: &mut BTreeSet<PathBuf>) -> bool {
    let mut wanted: BTreeSet<PathBuf> = repo.git_dirs().into_iter().collect();
    wanted.extend(repo.listing().map(|l| l.dirs).unwrap_or_default());
    if wanted == *watched {
        return false;
    }
    let mask = WatchMask::CREATE | WatchMask::DELETE | WatchMask::MODIFY | WatchMask::MOVE | WatchMask::ATTRIB;
    let mut watches = watches.clone();
    let mut folders = folders.lock().unwrap();
    // Asking again for a folder that is watched returns the same descriptor.
    for folder in &wanted {
        if let Ok(descriptor) = watches.add(folder, mask) {
            folders.insert(descriptor, folder.clone());
        }
    }
    *watched = wanted;
    true
}

/// The last paths that changed, oldest first.
fn relative(root: &Path, paths: &[PathBuf]) -> Vec<String> {
    paths[paths.len().saturating_sub(MAX_PATHS)..]
        .iter()
        .map(|path| path.strip_prefix(root).unwrap_or(path).to_string_lossy().into_owned())
        .collect()
}
