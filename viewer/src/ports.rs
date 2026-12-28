//! The Ports panel, under the editor: the programs that listen on
//! a port and the containers. Those that run are split between this repo and
//! the others, and the stopped containers have a group of their own.

use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::{Context, Task};
use whatadiff_protocol::{Ask, Listener, Ports};

use crate::agent::Held;
use crate::rows::{Content, Key, PortGroup, Row};
use crate::workspace::Workspace;

/// Nothing announces that a port opened, so the Agent is asked again this often while the panel is open.
const AGAIN: Duration = Duration::from_secs(2);

pub struct PortsView {
    held: Option<Held<Ports>>,
    error: Option<String>,
    collapsed: HashSet<PortGroup>,
    task: Option<Task<()>>,
}

impl Default for PortsView {
    /// The stopped containers start folded: they use no CPU and no memory, and most are old.
    fn default() -> PortsView {
        PortsView { held: None, error: None, collapsed: HashSet::from([PortGroup::Stopped]), task: None }
    }
}

fn group_of(listener: &Listener) -> PortGroup {
    match (listener.running, listener.here) {
        (false, _) => PortGroup::Stopped,
        (true, true) => PortGroup::Here,
        (true, false) => PortGroup::Others,
    }
}

impl PortsView {
    /// Asks for the ports until the panel closes.
    pub fn watch(&mut self, cx: &mut Context<Workspace>) {
        self.task = Some(cx.spawn(async move |this, cx| {
            loop {
                let asked = this.update(cx, |workspace, _| {
                    let held = workspace.ports.held.as_ref();
                    workspace.panel_open.then(|| workspace.agent.as_ref().map(|agent| agent.ask_again::<Ports>(Ask::Ports, held)))
                });
                let Ok(Some(asked)) = asked else { return };
                if let Some(asked) = asked {
                    let answer = asked.await;
                    let _ = this.update(cx, |workspace, cx| {
                        if workspace.ports.receive(answer) {
                            cx.notify();
                        }
                    });
                }
                cx.background_executor().timer(AGAIN).await;
            }
        }));
    }

    /// Takes an answer in. Says whether there is something new to draw.
    fn receive(&mut self, answer: Result<Held<Ports>, String>) -> bool {
        let error = match answer {
            Ok(held) => {
                let same = self.held.as_ref().is_some_and(|old| Rc::ptr_eq(&old.value, &held.value));
                self.held = Some(held);
                if same && self.error.is_none() {
                    return false;
                }
                None
            }
            Err(message) => Some(message),
        };
        self.error = error;
        true
    }

    pub fn toggle(&mut self, group: PortGroup) {
        if !self.collapsed.remove(&group) {
            self.collapsed.insert(group);
        }
    }

    /// Where the browser finds a listener, when a browser can open it.
    pub fn url(&self, port: Option<u16>, name: &str) -> Option<String> {
        let listeners = &self.held.as_ref()?.value.listeners;
        let listener = listeners.iter().find(|listener| listener.running && listener.port == port && listener.name == name)?;
        listener.port.filter(|_| listener.web).map(|port| format!("http://localhost:{port}"))
    }

    pub fn message(&self) -> Option<String> {
        if let Some(error) = &self.error {
            return Some(error.clone());
        }
        match &self.held {
            None => Some("Looking for open ports…".into()),
            Some(held) => held.value.docker.as_ref().map(|error| format!("Docker: {error}")),
        }
    }

    pub fn rows(&self) -> Vec<Row> {
        let Some(held) = &self.held else { return Vec::new() };
        let mut rows = Vec::new();
        for group in PortGroup::ALL {
            let listeners: Vec<_> = held.value.listeners.iter().filter(|listener| group_of(listener) == group).collect();
            if group == PortGroup::Stopped && listeners.is_empty() {
                continue;
            }
            let open = !self.collapsed.contains(&group);
            rows.push(Row::item(Key::PortGroup(group), 0, None, group.title()).twistie(open).count(listeners.len()));
            if !open {
                continue;
            }
            for listener in listeners {
                let mut row = Row::item(Key::Port(listener.port, listener.name.clone()), 0, None, "").leaf();
                row.content = Content::Port {
                    port: listener.port.map_or("–".into(), |port| port.to_string()).into(),
                    kind: listener.kind,
                    name: listener.name.clone().into(),
                    // The other groups say by themselves whose a listener is.
                    place: match group == PortGroup::Stopped && listener.here {
                        true => format!("this repo · {}", listener.place).into(),
                        false => listener.place.clone().into(),
                    },
                    state: listener.state.clone().into(),
                    web: listener.web,
                    running: listener.running,
                };
                rows.push(row);
            }
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use whatadiff_protocol::ListenerKind;

    use super::*;

    #[test]
    fn a_stopped_container_leaves_the_group_of_its_repo() {
        let listener = |here, running| Listener {
            port: None,
            name: "db".into(),
            place: String::new(),
            here,
            web: false,
            running,
            state: String::new(),
            kind: ListenerKind::Container,
        };
        assert_eq!(group_of(&listener(true, true)), PortGroup::Here);
        assert_eq!(group_of(&listener(false, true)), PortGroup::Others);
        assert_eq!(group_of(&listener(true, false)), PortGroup::Stopped);
        assert!(PortsView::default().collapsed.contains(&PortGroup::Stopped));
    }
}
