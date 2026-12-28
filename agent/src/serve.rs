//! The Agent: answers the Viewer's requests about one repo and reports when
//! the repo changes. One JSON message per line, requests on stdin, answers
//! and events on stdout.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{BufRead, Write};
use std::process::ExitCode;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use whatadiff_protocol::{Ask, Event, Request};
use serde_json::json;

use crate::git::Repo;
use crate::ports;
use crate::search;
use crate::watch;

#[derive(Deserialize)]
struct RequestId {
    id: u64,
}

fn send(line: &str) {
    let mut out = std::io::stdout().lock();
    // A closed pipe means the Viewer is gone, and the read loop ends on its own.
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

fn send_event(event: &Event) {
    send(&serde_json::to_string(event).expect("an event is plain data"));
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
        Ask::Ports => to_json(Ok(ports::ports(repo))),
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
            send_event(&Event::Fatal { message });
            return ExitCode::FAILURE;
        }
    };
    // Watching starts before the greeting, so nothing that changes after it is missed.
    let watching = watch::start(repo.clone(), |paths| send_event(&Event::Changed { paths }));
    send_event(&Event::Hello {
        version: env!("CARGO_PKG_VERSION").into(),
        root: repo.root.clone(),
        name: repo.name(),
        live: watching.is_ok(),
    });
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let repo = repo.clone();
        // One thread per request: a slow search must not hold a file back.
        std::thread::spawn(move || handle(&repo, &line));
    }
    ExitCode::SUCCESS
}
