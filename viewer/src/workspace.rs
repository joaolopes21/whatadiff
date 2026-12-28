//! The window: the Activity bar, the sidebar with its views, the editor area
//! and the Status bar, and the line to the Agent that keeps them live.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use futures::StreamExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon, Selectable as _, Sizable as _};
use gpui_kit::{
    AnyElement, App, Context, DispatchPhase, FocusHandle, FontWeight, InteractiveElement as _, IntoElement, KeyBinding, MouseButton,
    MouseMoveEvent, ParentElement as _, Pixels, Render, ScrollDelta, ScrollEvent, SharedString, StatefulInteractiveElement as _, Styled as _, Task,
    UniformListScrollHandle, WeakEntity, Window, actions, canvas, div, prelude::FluentBuilder as _, px, uniform_list,
};
use whatadiff_protocol::{Ask, Change, Commit, Entry, Event, Listing, Status};

use crate::Target;
use crate::agent::{Agent, Held, Incoming};
use crate::editor::{Document, Editor, Source, group_source};
use crate::explorer::Explorer;
use crate::graph::{self, RowLanes};
use crate::languages::{label, language_of};
use crate::picker::{self, Kind, Picker};
use crate::ports::PortsView;
use crate::rows::{self, Group, Key, Row, Shared};
use crate::scm::{self, ChangeOptions};
use crate::search::{Search, Toggle};
use crate::themes;

const LOG_PAGE: usize = 200;
/// How many of the paths the Agent reported last are kept for Follow mode.
const EDITED_KEPT: usize = 64;
const SIDEBAR_MIN: f32 = 170.;
const SIDEBAR_MAX: f32 = 700.;
const PANEL_MIN: f32 = 90.;
/// What the panel leaves to the editor above it.
const PANEL_LEAVES: f32 = 200.;
const STATUS_BAR: f32 = 22.;
/// How close to the end of the Graph the next page of commits is asked for.
const LOAD_AHEAD: usize = 40;

actions!(whatadiff, [QuickOpen, FindInFiles, Find, ShowExplorer, ShowSourceControl, TogglePanel, Quit]);

/// A shortcut with Cmd on macOS and Ctrl elsewhere, as VS Code has it.
#[cfg(target_os = "macos")]
macro_rules! secondary {
    ($keys:literal) => {
        concat!("cmd-", $keys)
    };
}
#[cfg(not(target_os = "macos"))]
macro_rules! secondary {
    ($keys:literal) => {
        concat!("ctrl-", $keys)
    };
}

pub fn init(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new(secondary!("p"), QuickOpen, None),
        KeyBinding::new(secondary!("shift-f"), FindInFiles, None),
        KeyBinding::new(secondary!("f"), Find, None),
        KeyBinding::new(secondary!("shift-e"), ShowExplorer, None),
        KeyBinding::new(secondary!("shift-g"), ShowSourceControl, None),
        KeyBinding::new(secondary!("j"), TogglePanel, None),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-q", Quit, None),
    ]);
    cx.on_action(|_: &Quit, cx| cx.quit());
}

#[derive(Clone, Copy, PartialEq)]
enum View {
    Explorer,
    Search,
    SourceControl,
}

impl View {
    const ALL: [View; 3] = [View::Explorer, View::Search, View::SourceControl];

    fn title(self) -> &'static str {
        match self {
            View::Explorer => "Explorer",
            View::Search => "Search",
            View::SourceControl => "Source Control",
        }
    }

    fn icon(self) -> IconName {
        match self {
            View::Explorer => IconName::Files,
            View::Search => IconName::Search,
            View::SourceControl => IconName::GitBranch,
        }
    }
}

pub struct Workspace {
    target: Option<Target>,
    recent_repos: Vec<Target>,
    pub agent: Option<Rc<Agent>>,
    /// Counts the connections, so a late message of an old one is ignored.
    connection: usize,
    connected: bool,
    banner: Option<String>,
    name: String,

    status: Option<Held<Status>>,
    listing: Option<Held<Listing>>,
    log: Option<Held<Vec<Commit>>>,
    commits: Rc<Vec<Commit>>,
    lanes: Rc<Vec<RowLanes>>,
    more_commits: bool,
    loading_commits: bool,
    lazy: HashMap<String, Vec<Entry>>,
    commit_changes: HashMap<String, Vec<Change>>,
    explorer: Explorer,

    view: View,
    closed_panes: HashSet<&'static str>,
    collapsed_groups: HashSet<Group>,
    expanded_dirs: HashSet<String>,
    expanded_commits: HashSet<String>,
    changes_tree: bool,
    closed_change_dirs: HashSet<(Group, String)>,
    selected: Option<Key>,
    /// The paths the Agent reported last, the last one changed last. Turning Follow mode on opens the newest Change among them.
    edited: Vec<String>,

    pub editor: Editor,
    pub search: Search,
    pub ports: PortsView,
    pub panel_open: bool,
    panel_height: Pixels,
    resizing_panel: bool,
    pub picker: Option<Picker>,

    refreshing: bool,
    pending: Option<Vec<String>>,
    loaded: bool,
    marked_diff: bool,
    /// A change the Agent reported is drawn in the next frame, for the benchmark.
    mark_change: bool,
    now: i64,
    sidebar_width: Pixels,
    resizing: bool,
    focus: FocusHandle,
    graph_scroll: UniformListScrollHandle,
    _tasks: Vec<Task<()>>,
}

/// Whether an answer asked again is the one already held.
/// Ctrl, or Cmd on macOS, with the mouse wheel zooms the pictures when they are shown, or else the code, and nothing scrolls.
fn zoom_on_wheel(workspace: &WeakEntity<Workspace>, event: &ScrollEvent, phase: DispatchPhase, _: &mut Window, cx: &mut App) {
    thread_local! {
        static TRACKPAD: std::cell::Cell<f32> = const { std::cell::Cell::new(0.) };
    }
    const TRACKPAD_STEP: f32 = 30.;
    if phase != DispatchPhase::Capture || !event.modifiers.secondary(cx) {
        return;
    }
    cx.stop_propagation();
    let steps = match event.delta {
        ScrollDelta::Lines(lines) => lines.y.signum(),
        ScrollDelta::Pixels(pixels) => TRACKPAD.with(|moved| {
            let total = moved.get() + f32::from(pixels.y);
            let steps = (total / TRACKPAD_STEP).trunc();
            moved.set(total - steps * TRACKPAD_STEP);
            steps
        }),
    };
    if steps == 0. {
        return;
    }
    let pictures = workspace
        .update(cx, |workspace, cx| {
            let zoomed = workspace.editor.zoom_pictures(steps);
            cx.notify();
            zoomed
        })
        .unwrap_or(false);
    if !pictures {
        crate::themes::zoom(steps, cx);
    }
}

fn same<T>(old: &Option<Held<T>>, new: &Held<T>) -> bool {
    old.as_ref().is_some_and(|old| Rc::ptr_eq(&old.value, &new.value))
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

impl Workspace {
    pub fn new(target: Option<Target>, recent_repos: Vec<Target>, window: &mut Window, cx: &mut Context<Self>) -> Workspace {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let changes_tree = std::fs::read_to_string(crate::home().join("changes")).is_ok_and(|text| text.trim() == "tree");
        let ticker = cx.spawn(async move |this, cx| {
            // The age of each commit in the Graph grows while the window stays open.
            loop {
                cx.background_executor().timer(Duration::from_secs(60)).await;
                if this.update(cx, |workspace, cx| {
                    workspace.now = now();
                    cx.notify();
                })
                .is_err()
                {
                    return;
                }
            }
        });
        window.on_next_frame(|_, _| crate::mark("first_frame"));
        let mut workspace = Workspace {
            name: target.as_ref().map(|target| target.name().to_owned()).unwrap_or_default(),
            target,
            recent_repos,
            agent: None,
            connection: 0,
            connected: false,
            banner: None,
            status: None,
            listing: None,
            log: None,
            commits: Rc::default(),
            lanes: Rc::default(),
            more_commits: false,
            loading_commits: false,
            lazy: HashMap::new(),
            commit_changes: HashMap::new(),
            explorer: Explorer::default(),
            view: View::SourceControl,
            closed_panes: HashSet::new(),
            collapsed_groups: HashSet::new(),
            expanded_dirs: HashSet::new(),
            expanded_commits: HashSet::new(),
            changes_tree,
            closed_change_dirs: HashSet::new(),
            selected: None,
            edited: Vec::new(),
            editor: Editor::new(cx),
            search: Search::new(window, cx),
            ports: PortsView::default(),
            panel_open: false,
            panel_height: px(220.),
            resizing_panel: false,
            picker: None,
            refreshing: false,
            pending: None,
            loaded: false,
            marked_diff: false,
            mark_change: false,
            now: now(),
            sidebar_width: px(300.),
            resizing: false,
            focus,
            graph_scroll: UniformListScrollHandle::new(),
            _tasks: vec![ticker],
        };
        workspace.connect(cx);
        workspace.recall_panel(cx);
        workspace
    }


    fn connect(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.target.clone() else { return };
        self.connection += 1;
        let connection = self.connection;
        self.banner = None;
        match Agent::start(&target) {
            Err(message) => {
                self.agent = None;
                self.connected = false;
                self.banner = Some(message);
            }
            Ok((agent, mut incoming)) => {
                self.agent = Some(Rc::new(agent));
                let task = cx.spawn(async move |this, cx| {
                    while let Some(message) = incoming.next().await {
                        let alive = this.update(cx, |workspace, cx| {
                            if workspace.connection == connection {
                                workspace.on_incoming(message, cx);
                            }
                        });
                        if alive.is_err() {
                            return;
                        }
                    }
                });
                self._tasks.push(task);
            }
        }
        cx.notify();
    }

    fn on_incoming(&mut self, message: Incoming, cx: &mut Context<Self>) {
        match message {
            Incoming::Reply(reply) => {
                if let Some(agent) = &self.agent {
                    agent.deliver(reply);
                }
            }
            Incoming::Event(Event::Hello { version, name, .. }) => {
                self.connected = true;
                self.name = name;
                if version != env!("CARGO_PKG_VERSION") {
                    self.banner = Some(format!(
                        "The Agent is version {version} and the Viewer is {}. Run install.sh again.",
                        env!("CARGO_PKG_VERSION")
                    ));
                }
                self.refresh(Vec::new(), cx);
            }
            Incoming::Event(Event::Changed { paths }) => {
                self.edited.retain(|path| !paths.contains(path));
                self.edited.extend(paths.iter().cloned());
                let extra = self.edited.len().saturating_sub(EDITED_KEPT);
                self.edited.drain(..extra);
                self.refresh(paths, cx);
            }
            Incoming::Event(Event::Fatal { message }) => {
                self.disconnected(message, cx);
            }
            Incoming::Closed(noise) => {
                let message = if noise.is_empty() {
                    "The Agent stopped. Click \"Disconnected\" in the Status bar to start it again.".to_owned()
                } else {
                    noise
                };
                if self.banner.is_none() || self.connected {
                    self.disconnected(message, cx);
                }
            }
        }
    }

    fn disconnected(&mut self, message: String, cx: &mut Context<Self>) {
        self.connected = false;
        if let Some(agent) = self.agent.take() {
            agent.fail_waiting();
        }
        self.refreshing = false;
        self.pending = None;
        self.banner = Some(message);
        cx.notify();
    }

    /// Asks the Agent for the repo again and draws what changed.
    fn refresh(&mut self, paths: Vec<String>, cx: &mut Context<Self>) {
        if self.refreshing {
            self.pending.get_or_insert_default().extend(paths);
            return;
        }
        let Some(agent) = self.agent.clone() else { return };
        self.refreshing = true;
        let count = LOG_PAGE.max(self.commits.len());
        let status = agent.ask_again(Ask::Status, self.status.as_ref());
        let files = agent.ask_again(Ask::Files, self.listing.as_ref());
        let log = agent.ask_again(Ask::Log { skip: 0, count }, self.log.as_ref());
        cx.spawn(async move |this, cx| {
            let (status, files, log) = futures::join!(status, files, log);
            let _ = this.update(cx, |workspace, cx| {
                workspace.refreshing = false;
                match (status, files, log) {
                    (Ok(status), Ok(files), Ok(log)) => workspace.apply(status, files, log, count, &paths, cx),
                    (Err(message), _, _) | (_, Err(message), _) | (_, _, Err(message)) => {
                        if workspace.connected {
                            workspace.banner = Some(message);
                        }
                    }
                }
                cx.notify();
                if let Some(paths) = workspace.pending.take() {
                    workspace.refresh(paths, cx);
                }
            });
        })
        .detach();
    }

    fn apply(&mut self, status: Held<Status>, files: Held<Listing>, log: Held<Vec<Commit>>, count: usize, paths: &[String], cx: &mut Context<Self>) {
        let index_before = self.open_change_index();
        if !same(&self.status, &status) {
            self.explorer.status_changed(&status.value);
            self.status = Some(status);
        }
        if !same(&self.listing, &files) {
            self.explorer.files_changed();
            self.listing = Some(files);
        }
        if !same(&self.log, &log) {
            self.more_commits = log.value.len() == count;
            self.commits = log.value.clone();
            self.lanes = Rc::new(graph::lanes(&self.commits));
            self.log = Some(log);
        }
        self.mark_change |= !paths.is_empty();
        if self.loaded {
            self.settle_open(index_before, paths, cx);
        } else {
            self.loaded = true;
            self.first_open(cx);
        }
    }

    fn status_value(&self) -> Rc<Status> {
        self.status.as_ref().map(|held| held.value.clone()).unwrap_or_default()
    }

    /// Opens the first modified Change when the window opens.
    fn first_open(&mut self, cx: &mut Context<Self>) {
        let status = self.status_value();
        let first = status
            .changes
            .iter()
            .find(|change| change.status == 'M')
            .map(|change| (Group::Changes, change))
            .or_else(|| status.changes.first().map(|change| (Group::Changes, change)))
            .or_else(|| status.staged.first().map(|change| (Group::Staged, change)));
        if let Some((group, change)) = first {
            self.selected = Some(Key::Change(group, change.path.clone()));
            self.open_change(group, change, cx);
        }
    }

    /// Where the open Change is in its group's list.
    fn open_change_index(&self) -> usize {
        let (Some(open), Some(status)) = (&self.editor.open, &self.status) else { return 0 };
        let group = match open.source {
            Source::Staged => Group::Staged,
            Source::Changes => Group::Changes,
            _ => return 0,
        };
        scm::by_path(scm::group_list(&status.value, group)).iter().position(|change| change.path == open.path).unwrap_or(0)
    }

    /// After the Changes changed, keeps the open Diff on its Change or moves it to the next one.
    fn settle_open(&mut self, index_before: usize, paths: &[String], cx: &mut Context<Self>) {
        if self.editor.follow && self.follow_to(paths, cx) {
            return;
        }
        let status = self.status_value();
        let find = |group: Group, path: &str| scm::group_list(&status, group).iter().find(|change| change.path == path).cloned();
        let Some(open) = self.editor.open.clone() else { return };
        let Some(agent) = self.agent.clone() else { return };
        let group = match open.source {
            Source::Staged => Group::Staged,
            Source::Changes => Group::Changes,
            _ => return self.editor.refresh(&agent, cx),
        };
        let other = if group == Group::Staged { Group::Changes } else { Group::Staged };
        let (group_now, change) = match find(group, &open.path) {
            Some(change) => (group, Some(change)),
            None => match find(other, &open.path) {
                // Staging or unstaging moved it to the other group.
                Some(change) => (other, Some(change)),
                // It is gone, and the Change that took its place in the list is next.
                None => {
                    let group_now = if scm::group_list(&status, group).is_empty() { other } else { group };
                    let list = scm::by_path(scm::group_list(&status, group_now));
                    (group_now, list.get(index_before.min(list.len().saturating_sub(1))).map(|change| (*change).clone()))
                }
            },
        };
        let Some(change) = change else {
            self.editor.close(cx);
            return;
        };
        if group_now == group && change.path == open.path && Some(change.status) == open.status && change.from == open.from {
            return self.editor.refresh(&agent, cx);
        }
        self.selected = Some(Key::Change(group_now, change.path.clone()));
        self.open_change(group_now, &change, cx);
    }

    /// Opens the Change of the newest of `paths`, oldest first, unless it is open. Says whether it opened one.
    fn follow_to(&mut self, paths: &[String], cx: &mut Context<Self>) -> bool {
        let status = self.status_value();
        let followed = paths.iter().rev().find_map(|path| {
            [Group::Changes, Group::Staged]
                .into_iter()
                .find_map(|group| scm::group_list(&status, group).iter().find(|change| change.path == *path).map(|change| (group, change.clone())))
        });
        let Some((group, change)) = followed else { return false };
        if self.editor.open.as_ref().is_some_and(|open| open.path == change.path && open.source == group_source(group)) {
            return false;
        }
        self.selected = Some(Key::Change(group, change.path.clone()));
        self.open_change(group, &change, cx);
        true
    }

    /// Turns Follow mode on, at the Change modified last, or off.
    pub fn toggle_follow(&mut self, cx: &mut Context<Self>) {
        self.editor.follow = !self.editor.follow;
        if self.editor.follow {
            let edited = std::mem::take(&mut self.edited);
            self.follow_to(&edited, cx);
            self.edited = edited;
        }
        cx.notify();
    }

    fn open(&mut self, document: Document, cx: &mut Context<Self>) {
        if let Some(agent) = self.agent.clone() {
            self.editor.open(document, &agent, cx);
        }
        cx.notify();
    }

    fn open_change(&mut self, group: Group, change: &Change, cx: &mut Context<Self>) {
        // A file in conflict is shown as it is in the working tree, with its markers.
        let document = if group == Group::Merge {
            Document::file(change.path.clone(), Some('!'), None)
        } else {
            Document {
                path: change.path.clone(),
                from: change.from.clone(),
                status: Some(change.status),
                submodule: change.submodule,
                source: group_source(group),
                force: false,
            }
        };
        self.open(document, cx);
    }

    fn open_file(&mut self, path: String, place: Option<crate::editor::Place>, cx: &mut Context<Self>) {
        let status = self.explorer.status_of(&path);
        self.open(Document::file(path, status, place), cx);
    }

    fn load_more_commits(&mut self, cx: &mut Context<Self>) {
        if !self.more_commits || self.loading_commits {
            return;
        }
        let Some(agent) = self.agent.clone() else { return };
        self.loading_commits = true;
        let asked = agent.ask::<Vec<Commit>>(Ask::Log { skip: self.commits.len(), count: LOG_PAGE });
        let base = self.commits.clone();
        cx.spawn(async move |this, cx| {
            let more = asked.await;
            let _ = this.update(cx, |workspace, cx| {
                workspace.loading_commits = false;
                // A refresh that came first, after a checkout for example, replaced the commits this page continues.
                if !Rc::ptr_eq(&workspace.commits, &base) {
                    return;
                }
                if let Ok(more) = more {
                    workspace.more_commits = more.len() == LOG_PAGE;
                    let mut commits = (*workspace.commits).clone();
                    commits.extend(more);
                    workspace.lanes = Rc::new(graph::lanes(&commits));
                    workspace.commits = Rc::new(commits);
                    cx.notify();
                }
            });
        })
        .detach();
    }


    pub fn click_row(&mut self, key: Key, window: &mut Window, cx: &mut Context<Self>) {
        // The panel is beside the sidebar's lists, whose selection stays where it is.
        match &key {
            Key::PortGroup(group) => {
                self.ports.toggle(*group);
                return cx.notify();
            }
            Key::Port(port, name) => {
                if let Some(url) = self.ports.url(*port, name) {
                    cx.open_url(&url);
                }
                return;
            }
            _ => {}
        }
        self.selected = Some(key.clone());
        // Opening a document by hand ends Follow mode. Folding a group or a folder does not.
        if matches!(key, Key::File(_) | Key::Change(..) | Key::CommitFile(..) | Key::Match(..)) {
            self.editor.follow = false;
        }
        window.focus(&self.focus, cx);
        match key {
            Key::Dir(path) => self.toggle_folder(path, cx),
            Key::File(path) => self.open_file(path, None, cx),
            Key::Group(group) => {
                if !self.collapsed_groups.remove(&group) {
                    self.collapsed_groups.insert(group);
                }
            }
            Key::Change(group, path) => {
                if let Some(change) = scm::group_list(&self.status_value(), group).iter().find(|change| change.path == path).cloned() {
                    self.open_change(group, &change, cx);
                }
            }
            Key::ChangeDir(group, path) => {
                let key = (group, path);
                if !self.closed_change_dirs.remove(&key) {
                    self.closed_change_dirs.insert(key);
                }
            }
            Key::Commit(id) => self.toggle_commit(id, cx),
            Key::CommitFile(id, path) => {
                let change = self.commit_changes.get(&id).and_then(|changes| changes.iter().find(|change| change.path == path)).cloned();
                let parent = self.commits.iter().find(|commit| commit.id == id).and_then(|commit| commit.parents.first().cloned());
                if let Some(change) = change {
                    self.open(
                        Document {
                            path: change.path,
                            from: change.from,
                            status: Some(change.status),
                            submodule: change.submodule,
                            source: Source::Commit { id, parent },
                            force: false,
                        },
                        cx,
                    );
                }
            }
            Key::SearchFile(path) => {
                if !self.search.collapsed.remove(&path) {
                    self.search.collapsed.insert(path);
                }
            }
            Key::Match(path, index) => {
                if let Some(hit) = self.search.hit(&path, index) {
                    let place = hit.place.clone();
                    self.open_file(path, Some(place), cx);
                }
            }
            Key::PortGroup(_) | Key::Port(..) => {}
        }
        cx.notify();
    }

    fn toggle_folder(&mut self, path: String, cx: &mut Context<Self>) {
        if self.expanded_dirs.remove(&path) {
            return;
        }
        self.expanded_dirs.insert(path.clone());
        let (Some(listing), Some(agent)) = (&self.listing, self.agent.clone()) else { return };
        if !self.explorer.is_lazy(&path, &listing.value, &self.lazy) {
            return;
        }
        let asked = agent.ask::<Vec<Entry>>(Ask::List { path: path.clone() });
        cx.spawn(async move |this, cx| {
            if let Ok(entries) = asked.await {
                let _ = this.update(cx, |workspace, cx| {
                    workspace.lazy.insert(path, entries);
                    workspace.explorer.files_changed();
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn toggle_commit(&mut self, id: String, cx: &mut Context<Self>) {
        if self.expanded_commits.remove(&id) {
            return;
        }
        self.expanded_commits.insert(id.clone());
        if self.commit_changes.contains_key(&id) {
            return;
        }
        let Some(agent) = self.agent.clone() else { return };
        let parent = self.commits.iter().find(|commit| commit.id == id).and_then(|commit| commit.parents.first().cloned());
        let asked = agent.ask::<Vec<Change>>(Ask::Commit { commit: id.clone(), parent });
        cx.spawn(async move |this, cx| {
            let changes = asked.await;
            let _ = this.update(cx, |workspace, cx| {
                match changes {
                    Ok(changes) => {
                        workspace.commit_changes.insert(id, changes);
                    }
                    // Closed again, so the next click asks again.
                    Err(_) => {
                        workspace.expanded_commits.remove(&id);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn focus_self(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        cx.notify();
    }

    pub fn toggle_pane(&mut self, id: &'static str, cx: &mut Context<Self>) {
        if !self.closed_panes.remove(id) {
            self.closed_panes.insert(id);
        }
        cx.notify();
    }

    fn show_view(&mut self, view: View, cx: &mut Context<Self>) {
        self.view = view;
        cx.notify();
    }

    /// Reads whether the panel was open, and its height, as `open 220`.
    fn recall_panel(&mut self, cx: &mut Context<Self>) {
        let text = std::fs::read_to_string(crate::home().join("panel")).unwrap_or_default();
        let (state, height) = text.trim().split_once(' ').unwrap_or_default();
        if let Ok(height) = height.parse::<f32>() {
            self.panel_height = px(height.max(PANEL_MIN));
        }
        if state == "open" && self.target.is_some() {
            self.toggle_panel(cx);
        }
    }

    fn remember_panel(&self) {
        let state = if self.panel_open { "open" } else { "closed" };
        let _ = std::fs::create_dir_all(crate::home());
        let _ = std::fs::write(crate::home().join("panel"), format!("{state} {}", f32::from(self.panel_height).round()));
    }

    fn toggle_panel(&mut self, cx: &mut Context<Self>) {
        self.panel_open = !self.panel_open;
        if self.panel_open {
            self.ports.watch(cx);
        }
        self.remember_panel();
        cx.notify();
    }

    fn toggle_changes_view(&mut self, cx: &mut Context<Self>) {
        self.changes_tree = !self.changes_tree;
        let _ = std::fs::create_dir_all(crate::home());
        let _ = std::fs::write(crate::home().join("changes"), if self.changes_tree { "tree" } else { "list" });
        cx.notify();
    }

    fn open_picker(&mut self, kind: Kind, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(picker) = &self.picker {
            if picker.kind == kind {
                let input = picker.input.clone();
                input.update(cx, |input, cx| input.select_all(window, cx));
                return;
            }
            picker.cancel(cx);
        }
        self.picker = Some(Picker::new(kind, window, cx));
        self.update_picker(cx);
        cx.notify();
    }

    pub fn update_picker(&mut self, cx: &mut Context<Self>) {
        let Some(picker) = &mut self.picker else { return };
        let files: &[String] = self.listing.as_ref().map_or(&[], |held| &held.value.files);
        picker.update(files, &self.editor.recent, cx);
    }

    /// Takes the picker away, with the focused row as the choice or without one.
    pub fn close_picker(&mut self, choose: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(picker) = self.picker.take() else { return };
        window.focus(&self.focus, cx);
        let chosen = picker.chosen().cloned().filter(|_| choose);
        match (picker.kind, chosen) {
            (Kind::Files, Some(item)) => {
                let value = picker.value(cx);
                let (_, place) = picker::parse(&value);
                self.selected = Some(Key::File(item.text.clone()));
                self.editor.follow = false;
                self.open_file(item.text, place, cx);
            }
            (Kind::Themes, Some(item)) => {
                themes::show(&item.text, cx);
                themes::remember(&item.text);
            }
            (_, None) => picker.cancel(cx),
        }
        cx.notify();
    }

    fn on_quick_open(&mut self, _: &QuickOpen, window: &mut Window, cx: &mut Context<Self>) {
        if self.target.is_some() {
            self.open_picker(Kind::Files, window, cx);
        }
    }

    fn on_find_in_files(&mut self, _: &FindInFiles, window: &mut Window, cx: &mut Context<Self>) {
        let seed = self.editor.selected_text(cx);
        self.view = View::Search;
        self.search.focus(seed, window, cx);
        cx.notify();
    }

    fn on_find(&mut self, _: &Find, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.find(window, cx);
        cx.notify();
    }


    fn shared(&self, cx: &Context<Self>) -> Shared {
        Shared { owner: cx.entity().downgrade(), selected: self.selected.clone(), lanes: self.lanes.clone(), now: self.now }
    }

    fn list(&self, id: &'static str, rows: Vec<Row>, cx: &mut Context<Self>) -> AnyElement {
        let rows = Rc::new(rows);
        let shared = self.shared(cx);
        let is_graph = id == "graph";
        let (count, more) = (rows.len(), self.more_commits && !self.loading_commits);
        let weak = cx.entity().downgrade();
        let list = uniform_list(id, rows.len(), move |range, _, cx| {
            if is_graph && more && range.end + LOAD_AHEAD >= count {
                let weak = weak.clone();
                cx.defer(move |cx| {
                    let _ = weak.update(cx, |workspace, cx| workspace.load_more_commits(cx));
                });
            }
            range.map(|index| rows::render(&rows[index], index, &rows, &shared, cx)).collect()
        })
        .flex_1()
        .min_h_0()
        .py(px(2.));
        if is_graph { list.track_scroll(&self.graph_scroll).into_any_element() } else { list.into_any_element() }
    }

    /// A section of the sidebar: a header, and its rows when it is open.
    fn pane(&self, id: &'static str, title: impl Into<SharedString>, actions: Option<AnyElement>, rows: Vec<Row>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let open = !self.closed_panes.contains(id);
        let header = rows::pane_header(id, title.into(), open, actions, cx.entity().downgrade(), window, cx);
        div()
            .flex()
            .flex_col()
            .min_h_0()
            .when(open, |this| this.flex_1())
            .child(header)
            .when(open, |this| this.child(self.list(id, rows, cx)))
            .into_any_element()
    }

    fn render_activity_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let status = self.status_value();
        let count = status.staged.len() + status.changes.len() + status.merge.len();
        div().flex_none().w(px(48.)).flex().flex_col().bg(theme.sidebar).border_r_1().border_color(theme.border).children(View::ALL.map(|view| {
            let active = self.view == view;
            div()
                .id(view.title())
                .relative()
                .h(px(48.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_color(if active { theme.foreground } else { theme.muted_foreground })
                .hover(|this| this.text_color(theme.foreground))
                .when(active, |this| this.child(div().absolute().left_0().top(px(12.)).bottom(px(12.)).w(px(2.)).rounded_r(px(2.)).bg(theme.foreground)))
                .child(Icon::new(view.icon()).size(px(22.)))
                .when(view == View::SourceControl && count > 0, |this| {
                    this.child(
                        div()
                            .absolute()
                            .right(px(8.))
                            .bottom(px(8.))
                            .min_w(px(16.))
                            .h(px(16.))
                            .px(px(4.))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(10.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .bg(theme.blue)
                            .text_color(theme.background)
                            .child(count.to_string()),
                    )
                })
                .on_click(cx.listener(move |workspace, _, _, cx| workspace.show_view(view, cx)))
        }))
    }

    fn render_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let content = match self.view {
            View::Explorer => {
                let listing = self.listing.as_ref().map(|held| held.value.clone()).unwrap_or_default();
                let rows = self.explorer.rows(&listing, &self.lazy, &self.expanded_dirs);
                self.pane("files", self.name.clone(), None, rows, window, cx)
            }
            View::SourceControl => {
                let (icon, tip) = if self.changes_tree { (IconName::List, "View as List") } else { (IconName::ListTree, "View as Tree") };
                let toggle = Button::new("changes-view")
                    .ghost()
                    .xsmall()
                    .icon(Icon::new(icon))
                    .tooltip(tip)
                    .on_click(cx.listener(|workspace, _, _, cx| workspace.toggle_changes_view(cx)))
                    .into_any_element();
                let options = ChangeOptions { tree: self.changes_tree, collapsed: &self.collapsed_groups, closed_dirs: &self.closed_change_dirs };
                let rows = scm::change_rows(&self.status_value(), &options);
                let changes = self.pane("changes", "Changes", Some(toggle), rows, window, cx);
                let rows = scm::graph_rows(&self.commits, &self.expanded_commits, &self.commit_changes);
                let graph = self.pane("graph", "Graph", None, rows, window, cx);
                div().flex().flex_col().flex_1().min_h_0().child(changes).child(graph).into_any_element()
            }
            View::Search => self.render_search(cx),
        };
        div()
            .flex_none()
            .w(self.sidebar_width)
            .flex()
            .flex_col()
            .bg(theme.sidebar)
            .text_color(theme.sidebar_foreground)
            .child(
                div()
                    .flex_none()
                    .h(px(35.))
                    .px(px(20.))
                    .flex()
                    .items_center()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.muted_foreground)
                    .child(self.view.title().to_uppercase()),
            )
            .child(div().flex_1().min_h_0().flex().flex_col().child(content))
    }

    fn render_search(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let toggle = |id: &'static str, icon: IconName, tip: &'static str, on: bool, which: Toggle, cx: &mut Context<Self>| {
            Button::new(id).ghost().xsmall().icon(Icon::new(icon)).tooltip(tip).selected(on).on_click(cx.listener(move |workspace, _, _, cx| {
                let agent = workspace.agent.clone();
                workspace.search.toggle(which, agent, cx);
            }))
        };
        let rows = self.search.rows();
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(
                div().flex_none().px(px(12.)).pb(px(6.)).child(
                    Input::new(&self.search.input).small().suffix(
                        div()
                            .flex()
                            .gap(px(1.))
                            .child(toggle("case", IconName::CaseSensitive, "Match Case", self.search.case, Toggle::Case, cx))
                            .child(toggle("word", IconName::WholeWord, "Match Whole Word", self.search.word, Toggle::Word, cx))
                            .child(toggle("regex", IconName::Regex, "Use Regular Expression", self.search.regex, Toggle::Regex, cx)),
                    ),
                ),
            )
            .when(!self.search.message.is_empty(), |this| {
                this.child(div().flex_none().px(px(20.)).pb(px(6.)).text_xs().text_color(theme.muted_foreground).child(self.search.message.clone()))
            })
            .child(self.list("search", rows, cx))
            .into_any_element()
    }

    /// The panel under the editor, where VS Code has its terminal and its ports.
    fn render_panel(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let most = (window.viewport_size().height - px(PANEL_LEAVES)).max(px(PANEL_MIN));
        let sash = div()
            .id("panel-sash")
            .absolute()
            .top(px(-2.))
            .left_0()
            .right_0()
            .h(px(4.))
            .cursor_row_resize()
            .hover(|this| this.bg(theme.ring))
            .on_mouse_down(MouseButton::Left, cx.listener(|workspace, _, _, cx| {
                workspace.resizing_panel = true;
                cx.stop_propagation();
            }));
        let close = Button::new("close-panel")
            .ghost()
            .xsmall()
            .icon(Icon::new(IconName::X))
            .tooltip("Hide Panel")
            .on_click(cx.listener(|workspace, _, _, cx| workspace.toggle_panel(cx)));
        div()
            .relative()
            .flex_none()
            .h(self.panel_height.min(most))
            .flex()
            .flex_col()
            .border_t_1()
            .border_color(theme.border)
            .bg(theme.background)
            .child(
                div()
                    .flex_none()
                    .h(px(32.))
                    .pl(px(12.))
                    .pr(px(8.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_xs()
                    .child(div().h_full().flex().items_center().border_b_1().border_color(theme.foreground).child("PORTS"))
                    .child(close),
            )
            .when_some(self.ports.message(), |this, message| {
                this.child(div().flex_none().px(px(12.)).pb(px(4.)).text_xs().text_color(theme.muted_foreground).child(message))
            })
            .child(self.list("ports", self.ports.rows(), cx))
            .child(sash)
            .into_any_element()
    }

    fn render_status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let status = self.status_value();
        let item = |id: &'static str| {
            div().id(id).flex().items_center().gap(px(4.)).h_full().px(px(6.)).rounded(px(3.)).hover(|this| this.bg(theme.list_hover))
        };
        let link = match (&self.target, self.connected) {
            (Some(target), true) => Some(
                item("remote").child(Icon::new(IconName::Monitor).xsmall()).child(match &target.distro {
                    Some(distro) => format!("WSL: {distro}"),
                    None => target.name().to_owned(),
                }),
            ),
            (Some(_), false) if self.agent.is_none() => Some(
                item("reconnect")
                    .cursor_pointer()
                    .text_color(theme.warning)
                    .child(Icon::new(IconName::Unplug).xsmall())
                    .child("Disconnected")
                    .on_click(cx.listener(|workspace, _, _, cx| workspace.connect(cx))),
            ),
            _ => None,
        };
        let dirty = format!("{}{}", if status.changes.is_empty() { "" } else { "*" }, if status.staged.is_empty() { "" } else { "+" });
        let branch = self.status.as_ref().map(|held| item("branch").child(Icon::new(IconName::GitBranch).xsmall()).child(format!("{}{dirty}", held.value.branch)));
        let language = self.editor.open.as_ref().filter(|open| !self.editor.as_image(open)).map(|open| label(language_of(&open.path)));
        let theme_item = item("theme")
            .cursor_pointer()
            .child(Icon::new(IconName::Palette).xsmall())
            .child(themes::current(cx))
            .on_click(cx.listener(|workspace, _, window, cx| workspace.open_picker(Kind::Themes, window, cx)));
        let ports = self.target.is_some().then(|| {
            item("ports-toggle")
                .cursor_pointer()
                .child(Icon::new(IconName::RadioTower).xsmall())
                .child("Ports")
                .on_click(cx.listener(|workspace, _, _, cx| workspace.toggle_panel(cx)))
        });
        div()
            .flex_none()
            .h(px(STATUS_BAR))
            .px(px(4.))
            .flex()
            .items_center()
            .justify_between()
            .text_xs()
            .bg(theme.status_bar)
            .text_color(theme.muted_foreground)
            .border_t_1()
            .border_color(theme.border)
            .child(div().flex().h_full().items_center().children(link).children(branch).children(ports))
            .child(div().flex().h_full().items_center().children(language.map(|language| item("language").child(language))).child(theme_item))
    }

    fn render_welcome(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let hint = if cfg!(windows) { "Type whatadiff inside a git repo in WSL to open it here." } else { "Type whatadiff inside a git repo to open it here." };
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(12.))
            .child(div().text_2xl().font_weight(FontWeight::SEMIBOLD).child("whatadiff"))
            .child(div().text_sm().text_color(theme.muted_foreground).child(hint))
            .when(!self.recent_repos.is_empty(), |this| {
                this.child(div().mt(px(16.)).text_sm().font_weight(FontWeight::SEMIBOLD).child("Recent")).child(
                    div().flex().flex_col().gap(px(2.)).children(self.recent_repos.iter().enumerate().map(|(index, target)| {
                        let place = match &target.distro {
                            Some(distro) => format!("{} · {distro}", target.repo),
                            None => target.repo.clone(),
                        };
                        let target = target.clone();
                        div()
                            .id(("recent", index))
                            .flex()
                            .items_baseline()
                            .gap(px(8.))
                            .px(px(8.))
                            .py(px(2.))
                            .rounded(px(4.))
                            .cursor_pointer()
                            .hover(|this| this.bg(theme.list_hover))
                            .child(div().text_sm().text_color(theme.link).child(target.name().to_owned()))
                            .child(div().text_xs().text_color(theme.muted_foreground).child(place))
                            .on_click(move |_, _, cx| {
                                crate::open_recent(&target);
                                cx.quit();
                            })
                    })),
                )
            })
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.resizing_panel {
            if event.pressed_button != Some(MouseButton::Left) {
                return self.end_resize();
            }
            let window_height = window.viewport_size().height;
            let most = (window_height - px(PANEL_LEAVES)).max(px(PANEL_MIN));
            self.panel_height = (window_height - px(STATUS_BAR) - event.position.y).clamp(px(PANEL_MIN), most);
            return cx.notify();
        }
        if !self.resizing {
            return;
        }
        if event.pressed_button != Some(MouseButton::Left) {
            self.resizing = false;
            return;
        }
        self.sidebar_width = (event.position.x - px(48.)).clamp(px(SIDEBAR_MIN), px(SIDEBAR_MAX));
        cx.notify();
    }

    fn end_resize(&mut self) {
        self.resizing = false;
        if std::mem::take(&mut self.resizing_panel) {
            self.remember_panel();
        }
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let root = div()
            .id("workspace")
            .key_context("Workspace")
            .track_focus(&self.focus)
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .font_family(theme.font_family.clone())
            .on_action(cx.listener(Self::on_quick_open))
            .on_action(cx.listener(Self::on_find_in_files))
            .on_action(cx.listener(Self::on_find))
            .on_action(cx.listener(|workspace, _: &TogglePanel, _, cx| {
                if workspace.target.is_some() {
                    workspace.toggle_panel(cx);
                }
            }))
            .on_action(cx.listener(|workspace, _: &ShowExplorer, _, cx| workspace.show_view(View::Explorer, cx)))
            .on_action(cx.listener(|workspace, _: &ShowSourceControl, _, cx| workspace.show_view(View::SourceControl, cx)))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(|workspace, _, _, _| workspace.end_resize()))
            .child({
                let workspace = cx.entity().downgrade();
                canvas(|_, _, _| (), move |_, _, window, _| {
                    window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| zoom_on_wheel(&workspace, event, phase, window, cx))
                })
                .absolute()
                .size_full()
            });
        if self.target.is_none() {
            return root.child(self.render_welcome(cx)).into_any_element();
        }
        if !self.marked_diff && self.loaded && !self.editor.is_loading() {
            self.marked_diff = true;
            window.on_next_frame(|_, _| crate::mark("diff_shown"));
        }
        if self.mark_change {
            self.mark_change = false;
            window.on_next_frame(|_, _| crate::mark("change_shown"));
        }
        let editor_area = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .bg(theme.background)
            .child(self.editor.render_chrome(window, cx))
            .child(div().flex_1().min_h_0().flex().flex_col().child(self.editor.render_body(window, cx)))
            .when(self.panel_open, |this| this.child(self.render_panel(window, cx)));
        let sash = div()
            .id("sash")
            .flex_none()
            .w(px(4.))
            .ml(px(-2.))
            .mr(px(-2.))
            .h_full()
            .cursor_col_resize()
            .hover(|this| this.bg(theme.ring))
            .on_mouse_down(MouseButton::Left, cx.listener(|workspace, _, _, cx| {
                workspace.resizing = true;
                cx.stop_propagation();
            }));
        let picker = self.picker.as_ref().map(|picker| picker.render(cx));
        root.when_some(self.banner.clone(), |this, banner| {
            this.child(
                div()
                    .flex_none()
                    .px(px(12.))
                    .py(px(6.))
                    .text_sm()
                    .bg(theme.warning.opacity(0.18))
                    .border_b_1()
                    .border_color(theme.warning.opacity(0.5))
                    .child(banner),
            )
        })
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .child(self.render_activity_bar(cx))
                .child(self.render_sidebar(window, cx))
                .child(div().flex_none().w(px(1.)).h_full().bg(theme.border))
                .child(sash)
                .child(editor_area),
        )
        .child(self.render_status_bar(cx))
        .children(picker)
        .into_any_element()
    }
}
