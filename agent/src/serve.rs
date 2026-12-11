//! The Agent: answers the Viewer's requests about one repo and reports when
//! the repo changes. One JSON message per line, requests on stdin, answers
//! and events on stdout.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{BufRead, Write};
use std::process::ExitCode;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::git::{Repo, Rev};
use crate::search::{self, Query};
use crate::watch;

#[derive(Deserialize)]
struct Request {
    id: u64,
    /// The `etag` of the answer the Viewer already holds for this question.
    etag: Option<String>,
    #[serde(flatten)]
    ask: Ask,
}

#[derive(Deserialize)]
struct RequestId {
    id: u64,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Ask {
    Status,
    Files,
    List { path: String },
    Log { skip: usize, count: usize },
    Commit { commit: String, parent: Option<String> },
    Read { path: String, rev: Rev, #[serde(default)] force: bool, #[serde(default)] raw: bool },
    Search(Query),
}

fn send(line: &str) {
    let mut out = std::io::stdout().lock();
    // A closed pipe means the Viewer is gone, and the read loop ends on its own.
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

fn to_json(value: Result<impl Serialize, String>) -> Result<String, String> {
    value.and_then(|v| serde_json::to_string(&v).map_err(|e| e.to_string()))
}

fn answer(repo: &Repo, id: u64, ask: &Ask) -> Result<String, String> {
    match ask {
        Ask::Status => to_json(repo.status()),
        Ask::Files => to_json(repo.listing()),
        Ask::List { path } => to_json(repo.list(path)),
        Ask::Log { skip, count } => to_json(repo.log(*skip, *count)),
        Ask::Commit { commit, parent } => to_json(repo.commit(commit, parent.as_deref())),
        Ask::Read { path, rev, force, raw } => to_json(repo.read(path, rev, *force, *raw)),
        Ask::Search(query) => to_json(search::search(repo, id, query)),
    }
}

fn handle(repo: &Repo, line: &str) {
    let request: Request = match serde_json::from_str(line) {
        Ok(request) => request,
        Err(error) => {
            // The id alone is read again, so the Viewer learns which request was refused.
            let id = serde_json::from_str::<RequestId>(line).map_or(0, |r| r.id);
            return send(&json!({ "id": id, "err": format!("bad request: {error}") }).to_string());
        }
    };
    let id = request.id;
    match answer(repo, id, &request.ask) {
        Err(message) => send(&json!({ "id": id, "err": message }).to_string()),
        Ok(body) => {
            let mut hasher = DefaultHasher::new();
            body.hash(&mut hasher);
            let etag = format!("{:016x}", hasher.finish());
            if request.etag.as_deref() == Some(&etag) {
                send(&format!(r#"{{"id":{id},"same":true}}"#));
            } else {
                send(&format!(r#"{{"id":{id},"etag":"{etag}","ok":{body}}}"#));
            }
        }
    }
}

pub fn run() -> ExitCode {
    let repo = match std::env::current_dir().map_err(|e| e.to_string()).and_then(|dir| Repo::containing(&dir)) {
        Ok(repo) => Arc::new(repo),
        Err(message) => {
            send(&json!({ "event": "fatal", "message": message }).to_string());
            return ExitCode::FAILURE;
        }
    };
    // Watching starts before the greeting, so nothing that changes after it is missed.
    let watching = watch::start(repo.clone(), |paths| send(&json!({ "event": "changed", "paths": paths }).to_string()));
    send(&json!({
        "event": "hello", "version": env!("CARGO_PKG_VERSION"), "root": repo.root, "name": repo.name(),
        "live": watching.is_ok(),
    }).to_string());
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let repo = repo.clone();
        // One thread per request: a slow search must not hold a file back.
        std::thread::spawn(move || handle(&repo, &line));
    }
    ExitCode::SUCCESS
}
