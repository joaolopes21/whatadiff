//! What the Agent knows about a repo. Every answer comes from the installed
//! `git` or from reading the working tree, and nothing here writes to the repo.

use std::collections::HashSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

/// A file above this size is sent only when the Viewer asks again with `force`.
const LARGE: u64 = 2 << 20;
/// The same for a file asked as raw bytes, which is how an image is read.
const LARGE_BYTES: u64 = 16 << 20;
/// git calls a file binary when a NUL byte appears this early in it.
const BINARY_PROBE: usize = 8000;

pub struct Repo {
    pub root: PathBuf,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Change {
    pub path: String,
    pub status: char,
    /// The old path of a rename or a copy.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub submodule: bool,
}

#[derive(Serialize, Default, Debug)]
pub struct Status {
    /// The branch name, or the short hash when HEAD is detached.
    pub branch: String,
    pub staged: Vec<Change>,
    pub changes: Vec<Change>,
    /// Files in conflict during a merge or a rebase.
    pub merge: Vec<Change>,
}

#[derive(Serialize, Default)]
pub struct Listing {
    /// Every file git does not ignore. A folder with nothing in it ends in `/`.
    pub files: Vec<String>,
    /// Ignored files, and ignored folders ending in `/`. Folders are not expanded.
    pub ignored: Vec<String>,
    /// Folders that are git repos of their own, ending in `/`. Not expanded.
    pub nested: Vec<String>,
    /// The folders the lists above came from, for the watcher.
    #[serde(skip)]
    pub dirs: Vec<PathBuf>,
}

#[derive(Serialize)]
pub struct Entry {
    pub name: String,
    pub dir: bool,
}

#[derive(Serialize)]
pub struct Commit {
    pub id: String,
    pub parents: Vec<String>,
    pub subject: String,
    pub author: String,
    pub time: i64,
    pub refs: Vec<Ref>,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Ref {
    pub name: String,
    pub kind: &'static str,
}

/// Which version of a file to read.
#[derive(Deserialize)]
#[serde(try_from = "String")]
pub enum Rev {
    Worktree,
    Index,
    Commit(String),
}

impl TryFrom<String> for Rev {
    type Error = String;
    fn try_from(text: String) -> Result<Self, String> {
        match text.as_str() {
            "worktree" => Ok(Rev::Worktree),
            "index" => Ok(Rev::Index),
            _ => commit_id(&text).map(|id| Rev::Commit(id.to_owned())),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Content {
    Text(String),
    /// Size in bytes of a file that is not text.
    Binary(u64),
    /// Size in bytes of a file that was held back.
    Large(u64),
    /// The file as it is, in base64, for the Viewer to show as an image.
    Bytes(String),
    Missing(bool),
}

fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for group in bytes.chunks(3) {
        let bits = group.iter().fold(0u32, |bits, &byte| bits << 8 | byte as u32) << (8 * (3 - group.len()));
        for digit in 0..4 {
            out.push(if digit <= group.len() { DIGITS[(bits >> (18 - 6 * digit)) as usize & 63] as char } else { '=' });
        }
    }
    out
}

/// Accepts what the Viewer may name a commit with, so a request can never
/// reach git as an option or as another kind of revision.
pub fn commit_id(text: &str) -> Result<&str, String> {
    let hex = (4..=64).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_hexdigit());
    if hex || text == "HEAD" { Ok(text) } else { Err(format!("not a commit id: {text}")) }
}

impl Repo {
    /// The repo that contains `dir`, as git reports it.
    pub fn containing(dir: &Path) -> Result<Repo, String> {
        let output = Command::new("git").arg("-C").arg(dir).args(["rev-parse", "--show-toplevel"]).output();
        match output {
            Err(_) => Err("git is not installed in this WSL distro".into()),
            Ok(output) if !output.status.success() => Err(format!("{} is not inside a git repository", dir.display())),
            Ok(output) => Ok(Repo { root: PathBuf::from(text(&output.stdout).trim_end_matches('\n')) }),
        }
    }

    pub fn name(&self) -> String {
        self.root.file_name().map_or_else(|| "/".into(), |n| n.to_string_lossy().into_owned())
    }

    /// A git command that only reads. Optional locks are off so that git does
    /// not rewrite the index while another tool is working on the repo.
    pub fn git(&self) -> Command {
        let mut command = Command::new("git");
        command.arg("--no-optional-locks").current_dir(&self.root).stdin(Stdio::null());
        command
    }

    fn run(&self, args: &[&str]) -> Result<Vec<u8>, String> {
        let output = self.git().args(args).output().map_err(|e| format!("git: {e}"))?;
        if output.status.success() { Ok(output.stdout) } else { Err(text(&output.stderr).trim().to_owned()) }
    }

    /// Where a path sent by the Viewer is in the working tree. Refuses a path
    /// that would leave the repo.
    fn inside(&self, path: &str) -> Result<PathBuf, String> {
        let relative = Path::new(path);
        if relative.components().all(|c| matches!(c, Component::Normal(_))) {
            Ok(self.root.join(relative))
        } else {
            Err(format!("not a path inside the repo: {path}"))
        }
    }

    pub fn status(&self) -> Result<Status, String> {
        let output = self.run(&["status", "--porcelain=v2", "-z", "--branch", "--untracked-files=all"])?;
        Ok(parse_status(&text(&output)))
    }

    pub fn listing(&self) -> Result<Listing, String> {
        let output = self.run(&["ls-files", "-z", "--others", "--ignored", "--exclude-standard", "--directory"])?;
        let ignored: Vec<String> = text(&output).split_terminator('\0').map(str::to_owned).collect();
        let mut listing = Listing { dirs: vec![self.root.clone()], ..Listing::default() };
        self.walk("", &ignored.iter().map(String::as_str).collect(), &mut listing);
        listing.ignored = ignored;
        Ok(listing)
    }

    fn walk(&self, prefix: &str, ignored: &HashSet<&str>, listing: &mut Listing) {
        let Ok(entries) = std::fs::read_dir(self.root.join(prefix)) else { return };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let path = format!("{prefix}{}", name.to_string_lossy());
            if prefix.is_empty() && name == ".git" {
                continue;
            }
            // A link to a folder counts as a file, as git sees it.
            if !entry.file_type().is_ok_and(|t| t.is_dir()) {
                if !ignored.contains(path.as_str()) {
                    listing.files.push(path);
                }
                continue;
            }
            let folder = format!("{path}/");
            if ignored.contains(folder.as_str()) {
                continue;
            }
            if entry.path().join(".git").exists() {
                listing.nested.push(folder);
                continue;
            }
            listing.dirs.push(entry.path());
            let before = listing.files.len();
            self.walk(&folder, ignored, listing);
            if listing.files.len() == before {
                listing.files.push(folder);
            }
        }
    }

    /// The content of one folder, for the folders `listing` does not expand.
    pub fn list(&self, path: &str) -> Result<Vec<Entry>, String> {
        let entries = std::fs::read_dir(self.inside(path)?).map_err(|e| format!("{path}: {e}"))?;
        Ok(entries
            .flatten()
            .map(|e| Entry { name: e.file_name().to_string_lossy().into_owned(), dir: e.file_type().is_ok_and(|t| t.is_dir()) })
            .collect())
    }

    pub fn log(&self, skip: usize, count: usize) -> Result<Vec<Commit>, String> {
        // A repo with no commits has no HEAD to list.
        if self.run(&["rev-parse", "-q", "--verify", "HEAD"]).is_err() {
            return Ok(Vec::new());
        }
        let (skip, count) = (skip.to_string(), count.min(5000).to_string());
        let output = self.run(&[
            "log", "-z", "--decorate=full", "-n", &count, "--skip", &skip,
            "--format=%H%x1f%P%x1f%s%x1f%an%x1f%at%x1f%D", "HEAD", "--",
        ])?;
        Ok(text(&output).split_terminator('\0').filter_map(parse_commit).collect())
    }

    /// The Changes of a commit against its first parent, or against nothing
    /// when it has none.
    pub fn commit(&self, id: &str, parent: Option<&str>) -> Result<Vec<Change>, String> {
        let id = commit_id(id)?;
        let output = match parent {
            Some(parent) => self.run(&["diff", "--name-status", "-z", "-M", commit_id(parent)?, id, "--"])?,
            None => self.run(&["diff-tree", "--root", "-r", "-z", "--no-commit-id", "--name-status", "-M", id])?,
        };
        Ok(parse_name_status(&text(&output)))
    }

    /// `raw` asks for the bytes as they are, instead of the text.
    pub fn read(&self, path: &str, rev: &Rev, force: bool, raw: bool) -> Result<Content, String> {
        let limit = if force { u64::MAX } else if raw { LARGE_BYTES } else { LARGE };
        let bytes = match rev {
            Rev::Worktree => {
                let file = self.inside(path)?;
                let Ok(meta) = std::fs::symlink_metadata(&file) else { return Ok(Content::Missing(true)) };
                if meta.is_symlink() {
                    // git stores a link as the path it points to.
                    std::fs::read_link(&file).map_err(|e| e.to_string())?.to_string_lossy().into_owned().into_bytes()
                } else if meta.is_dir() {
                    return Err(format!("{path} is a folder"));
                } else if meta.len() > limit {
                    return Ok(Content::Large(meta.len()));
                } else {
                    std::fs::read(&file).map_err(|e| format!("{path}: {e}"))?
                }
            }
            Rev::Index => match self.blob(&format!(":{path}"), limit)? {
                Ok(bytes) => bytes,
                Err(held_back) => return Ok(held_back),
            },
            Rev::Commit(id) => match self.blob(&format!("{id}:{path}"), limit)? {
                Ok(bytes) => bytes,
                Err(held_back) => return Ok(held_back),
            },
        };
        if raw {
            return Ok(Content::Bytes(base64(&bytes)));
        }
        if bytes.iter().take(BINARY_PROBE).any(|&b| b == 0) {
            return Ok(Content::Binary(bytes.len() as u64));
        }
        Ok(Content::Text(text(&bytes)))
    }

    /// Reads one object by name. The inner error is the answer to give when
    /// there is no content to send.
    fn blob(&self, name: &str, limit: u64) -> Result<Result<Vec<u8>, Content>, String> {
        if name.contains('\n') {
            return Err("a path with a line break cannot be read".into());
        }
        let mut child = self
            .git()
            .args(["cat-file", "--batch"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("git: {e}"))?;
        writeln!(child.stdin.take().expect("piped"), "{name}").map_err(|e| e.to_string())?;
        let mut out = BufReader::new(child.stdout.take().expect("piped"));
        let mut header = String::new();
        out.read_line(&mut header).map_err(|e| e.to_string())?;
        // "<id> <type> <size>", or "<name> missing".
        let mut fields = header.trim_end().rsplitn(3, ' ');
        let size = fields.next().and_then(|s| s.parse::<u64>().ok());
        let result = match (size, fields.next()) {
            (Some(size), Some("blob")) if size > limit => Err(Content::Large(size)),
            (Some(size), Some("blob")) => {
                let mut bytes = vec![0; size as usize];
                out.read_exact(&mut bytes).map_err(|e| e.to_string())?;
                Ok(bytes)
            }
            _ => Err(Content::Missing(true)),
        };
        let _ = child.kill();
        let _ = child.wait();
        Ok(result)
    }

    /// The folders of the git directory whose files change when the index,
    /// HEAD or a ref changes.
    pub fn git_dirs(&self) -> Vec<PathBuf> {
        let Ok(output) = self.run(&["rev-parse", "--path-format=absolute", "--git-dir", "--git-common-dir"]) else {
            return Vec::new();
        };
        let mut dirs: Vec<PathBuf> = text(&output).lines().map(PathBuf::from).collect();
        dirs.dedup();
        if let Some(refs) = dirs.last().map(|common| common.join("refs")) {
            let mut pending = vec![refs];
            while let Some(dir) = pending.pop() {
                for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                    if entry.file_type().is_ok_and(|t| t.is_dir()) {
                        pending.push(entry.path());
                    }
                }
                dirs.push(dir);
            }
        }
        dirs
    }
}

pub fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Reads `git status --porcelain=v2 -z --branch`.
pub fn parse_status(output: &str) -> Status {
    let mut status = Status::default();
    let mut oid = "";
    let mut records = output.split_terminator('\0');
    while let Some(record) = records.next() {
        let (kind, rest) = record.split_once(' ').unwrap_or((record, ""));
        match kind {
            "#" => {
                if let Some(value) = rest.strip_prefix("branch.oid ") {
                    oid = value;
                } else if let Some(value) = rest.strip_prefix("branch.head ") {
                    status.branch = if value == "(detached)" { oid.chars().take(8).collect() } else { value.to_owned() };
                }
            }
            "?" => status.changes.push(Change { path: rest.to_owned(), status: 'U', from: None, submodule: false }),
            "u" => {
                let fields: Vec<&str> = rest.splitn(10, ' ').collect();
                if let Some(path) = fields.get(9) {
                    status.merge.push(Change { path: (*path).to_owned(), status: '!', from: None, submodule: false });
                }
            }
            "1" | "2" => {
                // "XY sub mH mI mW hH hI path", and a rename has a score before the path.
                let fields: Vec<&str> = rest.splitn(if kind == "1" { 8 } else { 9 }, ' ').collect();
                let (Some(xy), Some(sub), Some(path)) = (fields.first(), fields.get(1), fields.last()) else { continue };
                let from = if kind == "2" { records.next() } else { None };
                let submodule = sub.starts_with('S');
                let mut sides = xy.chars();
                for group in [&mut status.staged, &mut status.changes] {
                    let letter = sides.next().unwrap_or('.');
                    if letter == '.' {
                        continue;
                    }
                    let from = from.filter(|_| matches!(letter, 'R' | 'C')).map(str::to_owned);
                    group.push(Change { path: (*path).to_owned(), status: letter, from, submodule });
                }
            }
            _ => {}
        }
    }
    status
}

/// Reads `--name-status -z`: a status, then one path, or two for a rename.
pub fn parse_name_status(output: &str) -> Vec<Change> {
    let mut changes = Vec::new();
    let mut tokens = output.split_terminator('\0');
    while let Some(status) = tokens.next() {
        let letter = status.chars().next().unwrap_or('M');
        let from = if matches!(letter, 'R' | 'C') { tokens.next().map(str::to_owned) } else { None };
        let Some(path) = tokens.next() else { break };
        changes.push(Change { path: path.to_owned(), status: letter, from, submodule: false });
    }
    changes
}

fn parse_commit(record: &str) -> Option<Commit> {
    let mut fields = record.trim_start_matches('\n').split('\x1f');
    Some(Commit {
        id: fields.next()?.to_owned(),
        parents: fields.next()?.split_whitespace().map(str::to_owned).collect(),
        subject: fields.next()?.to_owned(),
        author: fields.next()?.to_owned(),
        time: fields.next()?.parse().ok()?,
        refs: parse_refs(fields.next()?),
    })
}

/// Reads the `%D` of `git log --decorate=full`.
pub fn parse_refs(decoration: &str) -> Vec<Ref> {
    let mut refs = Vec::new();
    for item in decoration.split(", ").filter(|s| !s.is_empty()) {
        let (head, name) = match item.strip_prefix("HEAD -> ") {
            Some(name) => (true, name),
            None => (false, item),
        };
        let (kind, name) = if let Some(name) = name.strip_prefix("refs/heads/") {
            (if head { "head" } else { "branch" }, name)
        } else if let Some(name) = name.strip_prefix("refs/remotes/") {
            ("remote", name)
        } else if let Some(name) = name.strip_prefix("tag: refs/tags/") {
            ("tag", name)
        } else {
            // A detached HEAD, a stash and the like have no label in VS Code.
            continue;
        };
        refs.push(Ref { name: name.to_owned(), kind });
    }
    refs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_splits_a_record_into_its_two_groups() {
        let status = parse_status(concat!(
            "# branch.oid 1234567890abcdef\0# branch.head main\0",
            "1 MM N... 100644 100644 100644 aaa bbb src/a b.rs\0",
            "2 R. N... 100644 100644 100644 aaa bbb R100 new name.rs\0old name.rs\0",
            "1 .D N... 100644 100644 000000 aaa bbb gone.rs\0",
            "u UU N... 100644 100644 100644 100644 aaa bbb ccc both.rs\0",
            "? notes/new file.md\0",
        ));
        assert_eq!(status.branch, "main");
        let paths = |group: &[Change]| group.iter().map(|c| format!("{} {}", c.status, c.path)).collect::<Vec<_>>();
        assert_eq!(paths(&status.staged), ["M src/a b.rs", "R new name.rs"]);
        assert_eq!(status.staged[1].from.as_deref(), Some("old name.rs"));
        assert_eq!(paths(&status.changes), ["M src/a b.rs", "D gone.rs", "U notes/new file.md"]);
        assert_eq!(paths(&status.merge), ["! both.rs"]);
    }

    #[test]
    fn a_detached_head_shows_its_short_hash() {
        let status = parse_status("# branch.oid 1234567890abcdef\0# branch.head (detached)\0");
        assert_eq!(status.branch, "12345678");
    }

    #[test]
    fn refs_keep_their_kind() {
        let refs = parse_refs("HEAD -> refs/heads/main, refs/remotes/origin/main, tag: refs/tags/v1, refs/heads/origin/odd, refs/stash");
        let pairs: Vec<_> = refs.iter().map(|r| (r.kind, r.name.as_str())).collect();
        assert_eq!(pairs, [("head", "main"), ("remote", "origin/main"), ("tag", "v1"), ("branch", "origin/odd")]);
    }

    #[test]
    fn a_rename_in_a_commit_has_both_paths() {
        let changes = parse_name_status("M\0a.rs\0R087\0old.rs\0new.rs\0D\0gone.rs\0");
        assert_eq!(changes.len(), 3);
        assert_eq!((changes[1].path.as_str(), changes[1].from.as_deref()), ("new.rs", Some("old.rs")));
    }

    #[test]
    fn only_a_hash_or_head_names_a_commit() {
        assert!(commit_id("HEAD").is_ok() && commit_id("0a1b2c3d").is_ok());
        assert!(commit_id("--output=x").is_err() && commit_id("main").is_err() && commit_id("abc").is_err());
    }

    #[test]
    fn base64_pads_the_last_group() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64(&[0xfb, 0xff, 0xfe]), "+//+");
    }
}
