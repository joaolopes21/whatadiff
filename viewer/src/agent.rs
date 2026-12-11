//! The Viewer's line to the Agent. The Agent is a child process: started
//! through `wsl.exe` on Windows, directly on macOS. Requests go out on its
//! stdin, and a thread reads its stdout into a channel that the window drains.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::future::Future;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::rc::Rc;

use futures::channel::{mpsc, oneshot};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::value::RawValue;
use whatadiff_protocol::{Ask, Event, Request};

use crate::Target;

/// One line the Agent wrote, or the end of it.
pub enum Incoming {
    Reply(Reply),
    Event(Event),
    /// The Agent ended. Holds what it, or `wsl.exe`, said that was not a message.
    Closed(String),
}

#[derive(Deserialize)]
pub struct Reply {
    id: u64,
    etag: Option<String>,
    #[serde(default)]
    same: bool,
    ok: Option<Box<RawValue>>,
    err: Option<String>,
}

/// An answer to a question asked again whenever the repo changes, with the
/// tag that lets the Agent say "the same" instead of sending it again.
pub struct Held<T> {
    ask: Ask,
    etag: String,
    pub value: Rc<T>,
}

type Waiting = Rc<RefCell<HashMap<u64, oneshot::Sender<Reply>>>>;

pub struct Agent {
    child: Child,
    stdin: ChildStdin,
    next_id: Cell<u64>,
    waiting: Waiting,
}

impl Drop for Agent {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

fn command(target: &Target) -> Command {
    match &target.distro {
        Some(distro) => {
            let mut command = Command::new("wsl.exe");
            command.args(["-d", distro, "--cd", &target.repo, "--exec", &target.agent, "agent"]);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                command.creation_flags(CREATE_NO_WINDOW);
            }
            command
        }
        None => {
            let mut command = Command::new(&target.agent);
            command.arg("agent").current_dir(&target.repo);
            command
        }
    }
}

impl Agent {
    /// Starts the Agent of `target`. Every line it writes arrives on the
    /// returned channel. Replies must be passed to `deliver`.
    pub fn start(target: &Target) -> Result<(Agent, mpsc::UnboundedReceiver<Incoming>), String> {
        let mut child = command(target)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("could not start the Agent: {e}"))?;
        let stdin = child.stdin.take().expect("piped");
        let mut stdout = BufReader::new(child.stdout.take().expect("piped"));
        let mut stderr = child.stderr.take().expect("piped");
        let (sender, receiver) = mpsc::unbounded();

        std::thread::spawn(move || {
            let mut noise = String::new();
            let mut line = Vec::new();
            while stdout.read_until(b'\n', &mut line).is_ok_and(|read| read > 0) {
                let text = String::from_utf8_lossy(&line);
                let incoming = if whatadiff_protocol::is_event(&text) {
                    serde_json::from_str::<Event>(&text).ok().map(Incoming::Event)
                } else {
                    serde_json::from_str::<Reply>(&text).ok().map(Incoming::Reply)
                };
                match incoming {
                    Some(incoming) => {
                        if sender.unbounded_send(incoming).is_err() {
                            return;
                        }
                    }
                    // wsl.exe reports its own errors in UTF-16.
                    None => noise.push_str(&text.replace('\0', "")),
                }
                line.clear();
            }
            let mut errors = Vec::new();
            let _ = stderr.read_to_end(&mut errors);
            noise.push_str(&String::from_utf8_lossy(&errors).replace('\0', ""));
            let _ = sender.unbounded_send(Incoming::Closed(noise.trim().to_owned()));
        });

        let agent = Agent { child, stdin, next_id: Cell::new(0), waiting: Rc::default() };
        Ok((agent, receiver))
    }

    /// Hands a reply to the request that waits for it.
    pub fn deliver(&self, reply: Reply) {
        if let Some(waiter) = self.waiting.borrow_mut().remove(&reply.id) {
            let _ = waiter.send(reply);
        }
    }

    /// Fails every request still waiting, because the Agent is gone.
    pub fn fail_waiting(&self) {
        self.waiting.borrow_mut().clear();
    }

    fn request(&self, ask: Ask, etag: Option<String>) -> impl Future<Output = Result<Reply, String>> + 'static {
        let id = self.next_id.get() + 1;
        self.next_id.set(id);
        let (sender, receiver) = oneshot::channel();
        self.waiting.borrow_mut().insert(id, sender);
        let line = serde_json::to_string(&Request { id, etag, ask }).expect("a request is plain data");
        let sent = writeln!(&self.stdin, "{line}").and_then(|()| (&self.stdin).flush());
        async move {
            sent.map_err(|_| "The Agent stopped.".to_owned())?;
            let reply = receiver.await.map_err(|_| "The Agent stopped.".to_owned())?;
            match reply.err {
                Some(message) => Err(message),
                None => Ok(reply),
            }
        }
    }

    /// Asks once.
    pub fn ask<T: DeserializeOwned + 'static>(&self, ask: Ask) -> impl Future<Output = Result<T, String>> + 'static {
        let reply = self.request(ask, None);
        async move { parse(&reply.await?) }
    }

    /// Asks a question whose answer `held` may already hold. When the answer
    /// is the same, the very same `Rc` comes back, so the caller can tell
    /// with `Rc::ptr_eq` that nothing changed.
    pub fn ask_again<T: DeserializeOwned + 'static>(
        &self,
        ask: Ask,
        held: Option<&Held<T>>,
    ) -> impl Future<Output = Result<Held<T>, String>> + 'static {
        let same_question = held.filter(|held| held.ask == ask);
        let last = same_question.map(|held| (held.etag.clone(), held.value.clone()));
        let reply = self.request(ask.clone(), last.as_ref().map(|(etag, _)| etag.clone()));
        async move {
            let reply = reply.await?;
            if reply.same {
                if let Some((etag, value)) = last {
                    return Ok(Held { ask, etag, value });
                }
            }
            let value = Rc::new(parse(&reply)?);
            Ok(Held { ask, etag: reply.etag.unwrap_or_default(), value })
        }
    }
}

fn parse<T: DeserializeOwned>(reply: &Reply) -> Result<T, String> {
    let body = reply.ok.as_ref().ok_or("The Agent sent an empty answer.")?;
    serde_json::from_str(body.get()).map_err(|e| format!("The Agent sent an answer the Viewer cannot read: {e}"))
}
