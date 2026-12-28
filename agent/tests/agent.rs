//! Drives the built Agent over its pipes against a real repo made for each test.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

use serde_json::{json, Value};

static NEXT: AtomicU32 = AtomicU32::new(0);

struct Session {
    root: PathBuf,
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<Value>,
    events: Vec<Value>,
    next_id: u64,
}

fn git(root: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args(args)
        .current_dir(root)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .envs([("GIT_AUTHOR_NAME", "Ana"), ("GIT_AUTHOR_EMAIL", "ana@example.com")])
        .envs([("GIT_COMMITTER_NAME", "Ana"), ("GIT_COMMITTER_EMAIL", "ana@example.com")])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .expect("git runs");
    assert!(status.success(), "git {args:?}");
}

fn write(root: &Path, path: &str, content: impl AsRef<[u8]>) {
    let file = root.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, content).unwrap();
}

/// A repo with one commit, built by `prepare`, and an Agent started in it.
fn session(prepare: impl FnOnce(&Path)) -> Session {
    let root = std::env::temp_dir().join(format!("whatadiff-test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "-q", "-b", "main"]);
    write(&root, "src/main.rs", "fn main() {\n    println!(\"one\");\n}\n");
    write(&root, ".gitignore", "target/\n*.log\n");
    git(&root, &["add", "."]);
    git(&root, &["commit", "-q", "-m", "first commit"]);
    prepare(&root);

    let mut child = Command::new(env!("CARGO_BIN_EXE_whatadiff"))
        .arg("agent")
        .current_dir(&root)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("agent starts");
    let stdin = child.stdin.take().unwrap();
    let stdout = BufReader::new(child.stdout.take().unwrap());
    let (sender, lines) = channel();
    std::thread::spawn(move || {
        for line in stdout.lines().map_while(Result::ok) {
            let _ = sender.send(serde_json::from_str(&line).expect("the Agent writes JSON lines"));
        }
    });
    let mut session = Session { root, child, stdin, lines, events: Vec::new(), next_id: 0 };
    let hello = session.event("hello", 5000).expect("hello");
    assert_eq!(hello["version"], env!("CARGO_PKG_VERSION"));
    session
}

impl Session {
    /// Sends a request and returns the whole reply line.
    fn reply(&mut self, mut request: Value) -> Value {
        self.next_id += 1;
        request["id"] = json!(self.next_id);
        writeln!(self.stdin, "{request}").unwrap();
        loop {
            let line = self.lines.recv_timeout(Duration::from_secs(10)).expect("a reply");
            if line["id"] == json!(self.next_id) {
                return line;
            }
            self.events.push(line);
        }
    }

    fn ask(&mut self, request: Value) -> Value {
        let reply = self.reply(request);
        assert!(reply.get("ok").is_some(), "{reply}");
        reply["ok"].clone()
    }

    /// Waits for an event by name.
    fn event(&mut self, name: &str, within_ms: u64) -> Option<Value> {
        if let Some(at) = self.events.iter().position(|e| e["event"] == name) {
            return Some(self.events.remove(at));
        }
        while let Ok(line) = self.lines.recv_timeout(Duration::from_millis(within_ms)) {
            if line["event"] == name {
                return Some(line);
            }
            self.events.push(line);
        }
        None
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn strings(value: &Value) -> Vec<String> {
    let mut list: Vec<String> = value.as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_owned()).collect();
    list.sort();
    list
}

fn rows(group: &Value) -> Vec<String> {
    let mut list: Vec<String> = group.as_array().unwrap().iter()
        .map(|c| format!("{} {}", c["status"].as_str().unwrap(), c["path"].as_str().unwrap()))
        .collect();
    list.sort();
    list
}

#[test]
fn status_puts_each_change_in_its_group() {
    let mut s = session(|root| {
        write(root, "src/main.rs", "fn main() {\n    println!(\"two\");\n}\n");
        git(root, &["add", "src/main.rs"]);
        write(root, "src/main.rs", "fn main() {\n    println!(\"three\");\n}\n");
        write(root, "notes/new file.md", "# new\n");
        write(root, "target/debug/out", "ignored");
    });
    let status = s.ask(json!({ "op": "status" }));
    assert_eq!(status["branch"], "main");
    assert_eq!(rows(&status["staged"]), ["M src/main.rs"]);
    assert_eq!(rows(&status["changes"]), ["M src/main.rs", "U notes/new file.md"]);
}

#[cfg(target_os = "linux")]
#[test]
fn a_program_that_listens_is_listed_with_its_port() {
    let mut s = session(|_| ());
    // This test is the program. It runs from the checkout, not from the repo of the session.
    let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = socket.local_addr().unwrap().port();
    let mut listed = || {
        let ports = s.ask(json!({ "op": "ports" }));
        ports["listeners"].as_array().unwrap().iter().find(|listener| listener["port"] == port).cloned()
    };
    let listener = listed().expect("the port is listed");
    assert_eq!((&listener["here"], &listener["running"], &listener["kind"]), (&json!(false), &json!(true), &json!("process")));
    drop(socket);
    assert_eq!(listed(), None);
}

#[test]
fn a_staged_rename_is_one_change() {
    let mut s = session(|root| git(root, &["mv", "src/main.rs", "src/app.rs"]));
    let status = s.ask(json!({ "op": "status" }));
    assert_eq!(rows(&status["staged"]), ["R src/app.rs"]);
    assert_eq!(status["staged"][0]["from"], "src/main.rs");
}

#[test]
fn each_version_of_a_file_can_be_read() {
    let mut s = session(|root| {
        write(root, "src/main.rs", "staged\n");
        git(root, &["add", "src/main.rs"]);
        write(root, "src/main.rs", "working\n");
        write(root, "logo.png", b"\x89PNG\0\0binary");
    });
    let mut read = |path: &str, rev: &str| s.ask(json!({ "op": "read", "path": path, "rev": rev }));
    assert!(read("src/main.rs", "HEAD")["text"].as_str().unwrap().contains("one"));
    assert_eq!(read("src/main.rs", "index")["text"], "staged\n");
    assert_eq!(read("src/main.rs", "worktree")["text"], "working\n");
    assert_eq!(read("logo.png", "worktree")["binary"], 12);
    assert_eq!(read("nowhere.rs", "HEAD")["missing"], true);
    assert_eq!(read("nowhere.rs", "worktree")["missing"], true);
}

#[test]
fn an_image_is_read_as_bytes_at_each_version() {
    let mut s = session(|root| {
        write(root, "logo.png", b"\x89PNG\0old");
        git(root, &["add", "logo.png"]);
        write(root, "logo.png", b"\x89PNG\0new!");
        write(root, "icon.svg", "<svg/>");
    });
    let mut raw = |path: &str, rev: &str| s.ask(json!({ "op": "read", "path": path, "rev": rev, "raw": true }));
    assert_eq!(raw("logo.png", "index")["bytes"], "iVBORwBvbGQ=");
    assert_eq!(raw("logo.png", "worktree")["bytes"], "iVBORwBuZXch");
    assert_eq!(raw("icon.svg", "worktree")["bytes"], "PHN2Zy8+");
    assert_eq!(raw("logo.png", "HEAD")["missing"], true);
}

#[test]
fn a_path_outside_the_repo_is_refused() {
    let mut s = session(|_| {});
    for path in ["../secret", "/etc/passwd", "src/../../secret"] {
        let reply = s.reply(json!({ "op": "read", "path": path, "rev": "worktree" }));
        assert!(reply["err"].is_string(), "{path}: {reply}");
    }
    let reply = s.reply(json!({ "op": "read", "path": "a", "rev": "--help" }));
    assert!(reply.get("ok").is_none(), "{reply}");
}

#[test]
fn files_leave_ignored_and_nested_folders_closed() {
    let mut s = session(|root| {
        write(root, "target/debug/out", "x");
        write(root, "run.log", "x");
        write(root, "docs/guide.md", "x");
        std::fs::create_dir_all(root.join("empty")).unwrap();
        std::fs::create_dir_all(root.join("vendor/lib")).unwrap();
        git(&root.join("vendor/lib"), &["init", "-q"]);
        write(root, "vendor/lib/inner.rs", "x");
    });
    let listing = s.ask(json!({ "op": "files" }));
    assert_eq!(strings(&listing["files"]), [".gitignore", "docs/guide.md", "empty/", "src/main.rs", "vendor/"]);
    assert_eq!(strings(&listing["ignored"]), ["run.log", "target/"]);
    assert_eq!(strings(&listing["nested"]), ["vendor/lib/"]);
    let inside = s.ask(json!({ "op": "list", "path": "target" }));
    assert_eq!(inside, json!([{ "name": "debug", "dir": true }]));
}

#[test]
fn the_log_lists_commits_and_a_commit_lists_its_changes() {
    let mut s = session(|root| {
        write(root, "src/lib.rs", "pub fn lib() {}\n");
        git(root, &["mv", "src/main.rs", "src/bin.rs"]);
        git(root, &["add", "."]);
        git(root, &["commit", "-q", "-m", "second commit"]);
        git(root, &["tag", "v1"]);
    });
    let log = s.ask(json!({ "op": "log", "skip": 0, "count": 200 }));
    let commits = log.as_array().unwrap();
    assert_eq!(commits.len(), 2);
    assert_eq!((&commits[0]["subject"], &commits[0]["author"]), (&json!("second commit"), &json!("Ana")));
    assert_eq!(commits[0]["refs"], json!([{ "name": "main", "kind": "head" }, { "name": "v1", "kind": "tag" }]));
    assert_eq!(commits[0]["parents"], json!([commits[1]["id"]]));

    let second = s.ask(json!({ "op": "commit", "commit": commits[0]["id"], "parent": commits[1]["id"] }));
    assert_eq!(rows(&second), ["A src/lib.rs", "R src/bin.rs"]);
    let first = s.ask(json!({ "op": "commit", "commit": commits[1]["id"] }));
    assert_eq!(rows(&first), ["A .gitignore", "A src/main.rs"]);
    let old = s.ask(json!({ "op": "read", "path": "src/main.rs", "rev": commits[1]["id"] }));
    assert!(old["text"].as_str().unwrap().contains("one"));

    assert_eq!(s.ask(json!({ "op": "log", "skip": 1, "count": 200 })).as_array().unwrap().len(), 1);
}

#[test]
fn a_repo_without_commits_has_an_empty_log() {
    let mut s = session(|root| {
        std::fs::remove_dir_all(root.join(".git")).unwrap();
        git(root, &["init", "-q", "-b", "main"]);
    });
    assert_eq!(s.ask(json!({ "op": "log", "skip": 0, "count": 200 })), json!([]));
    assert_eq!(rows(&s.ask(json!({ "op": "status" }))["changes"]), ["U .gitignore", "U src/main.rs"]);
}

#[test]
fn an_unchanged_answer_is_not_sent_twice() {
    let mut s = session(|_| {});
    let first = s.reply(json!({ "op": "status" }));
    let again = s.reply(json!({ "op": "status", "etag": first["etag"] }));
    assert_eq!(again["same"], true);
    write(&s.root, "new.rs", "x");
    let changed = s.reply(json!({ "op": "status", "etag": first["etag"] }));
    assert_eq!(rows(&changed["ok"]["changes"]), ["U new.rs"]);
}

#[test]
fn a_change_is_reported_without_being_asked_for() {
    let mut s = session(|_| {});
    write(&s.root, "src/main.rs", "changed\n");
    let event = s.event("changed", 3000).expect("an edit is reported");
    assert!(strings(&event["paths"]).contains(&"src/main.rs".to_owned()), "{event}");

    // A folder made after the Agent started is watched too.
    write(&s.root, "fresh/deep/a.rs", "a");
    s.event("changed", 3000).expect("a new folder is reported");
    std::thread::sleep(Duration::from_millis(500));
    while s.event("changed", 300).is_some() {}
    write(&s.root, "fresh/deep/b.rs", "b");
    let event = s.event("changed", 3000).expect("a file in the new folder is reported");
    assert!(strings(&event["paths"]).contains(&"fresh/deep/b.rs".to_owned()), "{event}");

    // git writing its own files is a change: here, the index.
    git(&s.root, &["add", "."]);
    assert!(s.event("changed", 3000).is_some(), "staging is reported");
}

#[test]
fn writes_to_an_ignored_folder_are_not_reported() {
    let mut s = session(|root| write(root, "target/debug/out", "x"));
    s.ask(json!({ "op": "status" }));
    write(&s.root, "target/debug/out", "y");
    write(&s.root, "target/debug/more", "z");
    assert!(s.event("changed", 800).is_none());
}

#[test]
fn asking_does_not_look_like_a_change() {
    let mut s = session(|root| write(root, "src/main.rs", "edited\n"));
    for op in ["status", "files"] {
        s.ask(json!({ "op": op }));
    }
    s.ask(json!({ "op": "log", "skip": 0, "count": 200 }));
    assert!(s.event("changed", 800).is_none());
}

#[test]
fn search_reads_tracked_and_new_files_but_not_ignored_ones() {
    let mut s = session(|root| {
        write(root, "notes.md", "a Needle in a new file\n");
        write(root, "src/lib.rs", "// needle one\nfn needle_two() {}\n");
        git(root, &["add", "src/lib.rs"]);
        write(root, "run.log", "needle in an ignored file\n");
    });
    let found = s.ask(json!({ "op": "search", "query": "needle" }));
    assert_eq!((found["count"].as_u64(), found["truncated"].as_bool()), (Some(3), Some(false)));
    let paths: Vec<&str> = found["files"].as_array().unwrap().iter().map(|f| f["path"].as_str().unwrap()).collect();
    assert_eq!(paths, ["notes.md", "src/lib.rs"]);
    assert_eq!(found["files"][1]["matches"][1], json!({ "line": 2, "column": 4, "text": "fn needle_two() {}", "at": 3 }));

    let exact = s.ask(json!({ "op": "search", "query": "needle", "case": true }));
    assert_eq!(exact["count"], 2);
    let word = s.ask(json!({ "op": "search", "query": "needle", "word": true }));
    assert_eq!(word["count"], 2);
    let regex = s.ask(json!({ "op": "search", "query": "needle_\\w+\\(", "regex": true }));
    assert_eq!(regex["count"], 1);
    let literal = s.ask(json!({ "op": "search", "query": "needle_\\w+\\(" }));
    assert_eq!(literal["count"], 0);
    let broken = s.reply(json!({ "op": "search", "query": "(", "regex": true }));
    assert!(broken["err"].as_str().unwrap().contains("parenthes"), "{broken}");
}
