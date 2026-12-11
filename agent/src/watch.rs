//! Tells the Viewer that the repo changed. Watches every folder git does not
//! ignore, and the files of the git directory that move with the index, HEAD
//! and the refs. Ignored folders are left out, so a build that writes
//! thousands of files into one costs nothing.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::git::Repo;

/// Changes closer together than this are reported as one.
const QUIET: Duration = Duration::from_millis(120);
/// A repo that never goes quiet is still reported this often.
const LONGEST_WAIT: Duration = Duration::from_millis(800);
/// The report names at most this many paths.
const MAX_PATHS: usize = 64;

/// The folders to watch: the git directory's, and those git does not ignore.
fn wanted(repo: &Repo) -> BTreeSet<PathBuf> {
    let mut wanted: BTreeSet<PathBuf> = repo.git_dirs().into_iter().collect();
    wanted.extend(repo.listing().map(|l| l.dirs).unwrap_or_default());
    wanted
}

/// Starts watching and calls `report` with the changed paths, the last one
/// changed last, relative to the repo when they are inside it.
pub fn start(repo: Arc<Repo>, report: impl Fn(Vec<String>) + Send + 'static) -> Result<(), String> {
    let (changed, changes) = channel::<PathBuf>();
    let mut source = platform::Source::start(changed.clone())?;
    source.watch(wanted(&repo));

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
            if source.watch(wanted(&repo)) {
                let _ = changed.send(repo.root.clone());
            }
            report(relative(&repo.root, &paths));
        }
    });
    Ok(())
}

/// The last paths that changed, oldest first.
fn relative(root: &Path, paths: &[PathBuf]) -> Vec<String> {
    paths[paths.len().saturating_sub(MAX_PATHS)..]
        .iter()
        .map(|path| path.strip_prefix(root).unwrap_or(path).to_string_lossy().into_owned())
        .collect()
}

/// inotify watches one folder at a time, so each wanted folder gets a watch.
#[cfg(target_os = "linux")]
mod platform {
    use std::collections::{BTreeSet, HashMap};
    use std::path::PathBuf;
    use std::sync::mpsc::Sender;
    use std::sync::{Arc, Mutex};

    use inotify::{EventMask, Inotify, WatchDescriptor, WatchMask, Watches};

    pub struct Source {
        watches: Watches,
        folders: Arc<Mutex<HashMap<WatchDescriptor, PathBuf>>>,
        watched: BTreeSet<PathBuf>,
    }

    impl Source {
        pub fn start(changed: Sender<PathBuf>) -> Result<Source, String> {
            let mut inotify = Inotify::init().map_err(|e| format!("inotify: {e}"))?;
            let source = Source { watches: inotify.watches(), folders: Arc::default(), watched: BTreeSet::new() };
            let folders = source.folders.clone();
            std::thread::spawn(move || {
                let mut buffer = [0; 16 << 10];
                while let Ok(events) = inotify.read_events_blocking(&mut buffer) {
                    for event in events {
                        let mut folders = folders.lock().unwrap();
                        if event.mask.contains(EventMask::IGNORED) {
                            folders.remove(&event.wd);
                            continue;
                        }
                        let folder = folders.get(&event.wd).cloned().unwrap_or_default();
                        let _ = changed.send(event.name.map_or(folder.clone(), |name| folder.join(name)));
                    }
                }
            });
            Ok(source)
        }

        /// Watches the folders that are not watched yet. Says whether the set of folders changed.
        pub fn watch(&mut self, wanted: BTreeSet<PathBuf>) -> bool {
            if wanted == self.watched {
                return false;
            }
            let mask = WatchMask::CREATE | WatchMask::DELETE | WatchMask::MODIFY | WatchMask::MOVE | WatchMask::ATTRIB;
            let mut folders = self.folders.lock().unwrap();
            // Asking again for a folder that is watched returns the same descriptor.
            for folder in &wanted {
                if let Ok(descriptor) = self.watches.add(folder, mask) {
                    folders.insert(descriptor, folder.clone());
                }
            }
            self.watched = wanted;
            true
        }
    }
}

/// FSEvents watches a whole tree, so every top folder is watched with all
/// that is under it, and what happens outside the wanted folders is dropped.
#[cfg(target_os = "macos")]
mod platform {
    use std::collections::BTreeSet;
    use std::path::PathBuf;
    use std::sync::mpsc::Sender;
    use std::sync::{Arc, Mutex};

    use notify::{RecursiveMode, Watcher};

    pub struct Source {
        watcher: notify::FsEventWatcher,
        wanted: Arc<Mutex<BTreeSet<PathBuf>>>,
        roots: BTreeSet<PathBuf>,
    }

    impl Source {
        pub fn start(changed: Sender<PathBuf>) -> Result<Source, String> {
            let wanted: Arc<Mutex<BTreeSet<PathBuf>>> = Arc::default();
            let filter = wanted.clone();
            let watcher = notify::FsEventWatcher::new(
                move |event: notify::Result<notify::Event>| {
                    let Ok(event) = event else { return };
                    let wanted = filter.lock().unwrap();
                    for path in event.paths {
                        let inside = wanted.contains(&path) || path.parent().is_some_and(|folder| wanted.contains(folder));
                        if inside {
                            let _ = changed.send(path);
                        }
                    }
                },
                notify::Config::default(),
            )
            .map_err(|e| format!("FSEvents: {e}"))?;
            Ok(Source { watcher, wanted, roots: BTreeSet::new() })
        }

        /// Says whether the set of folders changed.
        pub fn watch(&mut self, wanted: BTreeSet<PathBuf>) -> bool {
            if *self.wanted.lock().unwrap() == wanted {
                return false;
            }
            // The folders with no wanted folder above them: the repo and the git directory.
            // Sorted by component, the folders under one come right after it.
            let mut roots: BTreeSet<PathBuf> = BTreeSet::new();
            for folder in &wanted {
                if !roots.last().is_some_and(|root| folder.starts_with(root)) {
                    roots.insert(folder.clone());
                }
            }
            *self.wanted.lock().unwrap() = wanted;
            // Without the lock: notify waits for its callback, which takes it.
            for root in roots.difference(&self.roots) {
                let _ = self.watcher.watch(root, RecursiveMode::Recursive);
            }
            for root in self.roots.difference(&roots) {
                let _ = self.watcher.unwatch(root);
            }
            self.roots = roots;
            true
        }
    }
}
