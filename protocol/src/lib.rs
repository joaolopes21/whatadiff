//! The messages between the Viewer and the Agent: one JSON object per line.
//! The Viewer writes a `Request` on the Agent's stdin. The Agent answers each
//! one with a reply that carries its `id`, and writes an `Event` when the repo
//! changes.
//!
//! A reply is `{"id":1,"etag":"…","ok":<answer>}`, `{"id":1,"same":true}` when
//! the answer equals the one whose `etag` the request carried, or
//! `{"id":1,"err":"…"}`.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug)]
pub struct Request {
    pub id: u64,
    /// The `etag` of the answer the Viewer already holds for this question.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub etag: Option<String>,
    #[serde(flatten)]
    pub ask: Ask,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Ask {
    /// Answered with a `Status`.
    Status,
    /// Answered with a `Listing`.
    Files,
    /// The content of one folder the `Listing` does not expand. Answered with `Vec<Entry>`.
    List { path: String },
    /// Answered with `Vec<Commit>`, newest first.
    Log { skip: usize, count: usize },
    /// The Changes of a commit against `parent`. Answered with `Vec<Change>`.
    Commit { commit: String, parent: Option<String> },
    /// Answered with a `Content`.
    Read {
        path: String,
        rev: Rev,
        #[serde(default)]
        force: bool,
        #[serde(default)]
        raw: bool,
    },
    /// Answered with `Found`.
    Search(Query),
    /// Answered with `Ports`.
    Ports,
}

/// Says whether a line from the Agent is an `Event` rather than a reply. serde
/// writes an `Event`'s tag first, and a reply starts with its `id`.
pub fn is_event(line: &str) -> bool {
    line.trim_start().starts_with("{\"event\":")
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    Hello { version: String, root: PathBuf, name: String, live: bool },
    /// The paths that changed, relative to the repo, the last one changed last.
    Changed { paths: Vec<String> },
    Fatal { message: String },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Change {
    pub path: String,
    pub status: char,
    /// The old path of a rename or a copy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub submodule: bool,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct Status {
    /// The branch name, or the short hash when HEAD is detached.
    pub branch: String,
    pub staged: Vec<Change>,
    pub changes: Vec<Change>,
    /// Files in conflict during a merge or a rebase.
    pub merge: Vec<Change>,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct Listing {
    /// Every file git does not ignore. A folder with nothing in it ends in `/`.
    pub files: Vec<String>,
    /// Ignored files, and ignored folders ending in `/`. Folders are not expanded.
    pub ignored: Vec<String>,
    /// Folders that are git repos of their own, ending in `/`. Not expanded.
    pub nested: Vec<String>,
    /// The folders the lists above came from, for the Agent's watcher.
    #[serde(skip)]
    pub dirs: Vec<PathBuf>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub dir: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Commit {
    pub id: String,
    pub parents: Vec<String>,
    pub subject: String,
    pub author: String,
    /// Seconds since the Unix epoch.
    pub time: i64,
    pub refs: Vec<Ref>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Ref {
    pub name: String,
    pub kind: RefKind,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum RefKind {
    /// The branch HEAD points at.
    Head,
    Branch,
    Remote,
    Tag,
}

/// Which version of a file to read.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash)]
#[serde(try_from = "String", into = "String")]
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

impl From<Rev> for String {
    fn from(rev: Rev) -> String {
        match rev {
            Rev::Worktree => "worktree".into(),
            Rev::Index => "index".into(),
            Rev::Commit(id) => id,
        }
    }
}

/// Accepts what the Viewer may name a commit with, so a request can never
/// reach git as an option or as another kind of revision.
pub fn commit_id(text: &str) -> Result<&str, String> {
    let hex = (4..=64).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_hexdigit());
    if hex || text == "HEAD" { Ok(text) } else { Err(format!("not a commit id: {text}")) }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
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

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Query {
    pub query: String,
    #[serde(default)]
    pub regex: bool,
    #[serde(default)]
    pub case: bool,
    #[serde(default)]
    pub word: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Match {
    pub line: u64,
    /// Where the match starts in the line, in UTF-16 units from 1.
    pub column: usize,
    pub text: String,
    /// Where the match starts in `text`, in UTF-16 units from 0. A long line
    /// is cut, so this is not always `column - 1`.
    pub at: usize,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct FileMatches {
    pub path: String,
    pub matches: Vec<Match>,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct Found {
    pub files: Vec<FileMatches>,
    pub count: usize,
    pub truncated: bool,
    /// A newer search replaced this one before it finished.
    pub cancelled: bool,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ListenerKind {
    Process,
    Container,
    /// A database, in a container or not.
    Database,
}

/// A program that listens on a port, or a container.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Listener {
    /// None for a container that publishes no port, as most stopped ones.
    pub port: Option<u16>,
    pub name: String,
    /// Where it runs, in words.
    pub place: String,
    /// It runs from this repo.
    pub here: bool,
    /// A browser can probably open the port.
    pub web: bool,
    /// False for a container that was stopped.
    pub running: bool,
    /// What Docker says of a container: "Up 2 hours", "Exited (0) 4 days ago".
    pub state: String,
    pub kind: ListenerKind,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct Ports {
    /// Those of this repo first, the stopped ones after the running ones, then by port.
    pub listeners: Vec<Listener>,
    /// Why the containers are missing, when Docker is installed and did not list them.
    pub docker: Option<String>,
}

const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for group in bytes.chunks(3) {
        let bits = group.iter().fold(0u32, |bits, &byte| bits << 8 | byte as u32) << (8 * (3 - group.len()));
        for digit in 0..4 {
            out.push(if digit <= group.len() { DIGITS[(bits >> (18 - 6 * digit)) as usize & 63] as char } else { '=' });
        }
    }
    out
}

/// Reads what `base64` wrote. Refuses anything else.
pub fn unbase64(text: &str) -> Option<Vec<u8>> {
    let text = text.trim_end_matches('=');
    let mut out = Vec::with_capacity(text.len() / 4 * 3 + 2);
    let (mut bits, mut count) = (0u32, 0);
    for byte in text.bytes() {
        let value = DIGITS.iter().position(|&d| d == byte)? as u32;
        bits = bits << 6 | value;
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_is_told_from_a_reply_that_mentions_event() {
        let event = serde_json::to_string(&Event::Changed { paths: vec!["event".into()] }).unwrap();
        assert!(is_event(&event), "{event}");
        let reply = r#"{"id":3,"etag":"x","ok":{"files":["event"],"dirs":[]}}"#;
        assert!(!is_event(reply));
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

    #[test]
    fn unbase64_reads_what_base64_wrote() {
        for bytes in [&b""[..], b"f", b"fo", b"foo", b"foobar", &[0xfb, 0xff, 0xfe, 0, 7]] {
            assert_eq!(unbase64(&base64(bytes)).as_deref(), Some(bytes));
        }
        assert_eq!(unbase64("Zm9v!"), None);
    }

    #[test]
    fn only_a_hash_or_head_names_a_commit() {
        assert!(commit_id("HEAD").is_ok() && commit_id("0a1b2c3d").is_ok());
        assert!(commit_id("--output=x").is_err() && commit_id("main").is_err() && commit_id("abc").is_err());
    }

    #[test]
    fn a_request_reads_as_the_agent_has_always_read_it() {
        let request: Request = serde_json::from_str(r#"{"id":3,"op":"read","path":"a.rs","rev":"index"}"#).unwrap();
        assert_eq!(request.ask, Ask::Read { path: "a.rs".into(), rev: Rev::Index, force: false, raw: false });
        let line = serde_json::to_string(&Request { id: 4, etag: None, ask: Ask::Log { skip: 0, count: 200 } }).unwrap();
        assert_eq!(line, r#"{"id":4,"op":"log","skip":0,"count":200}"#);
    }
}
