//! The editor area: the Preview tab with a Diff, a file, or the pictures of an
//! image, read from the Agent.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::diff::{Diff, DiffDecoration, DiffFile, DiffLineRange, DiffHunkSeparator, DiffLinePosition, DiffMode, DiffSide, DiffSpanHighlight, DiffState};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon, Selectable as _, Sizable as _};
use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, FontWeight, Image, ImageFormat, InteractiveElement as _, IntoElement, KeyDownEvent,
    ObjectFit, ParentElement as _, Pixels, SharedString, Size, StatefulInteractiveElement as _, Styled as _, StyledImage as _,
    Subscription, Task, Window, canvas, div, img, prelude::FluentBuilder as _, px,
};
use whatadiff_protocol::{Ask, Content, Rev};

use crate::agent::{Agent, Held};
use crate::icons::file_icon;
use crate::languages::{grammar, language_of};
use crate::rows::{Group, status_color};
use crate::workspace::Workspace;

/// Below this width the Diff shows Inline, whatever the user picked.
const SIDE_BY_SIDE_MIN_WIDTH: f32 = 720.;
/// Lines of context around each change when Hidden lines is on.
const CONTEXT: usize = 3;

/// A place in a file to show and mark: where a search found something.
#[derive(Clone, PartialEq, Debug)]
pub struct Place {
    pub line: u64,
    /// In UTF-16 units from 1, as the Agent and Quick Open count them.
    pub column: usize,
    pub length: usize,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Source {
    /// A file of the working tree.
    File(Option<Place>),
    Staged,
    Changes,
    Commit { id: String, parent: Option<String> },
}

#[derive(Clone, PartialEq, Debug)]
pub struct Document {
    pub path: String,
    /// The old path of a rename.
    pub from: Option<String>,
    pub status: Option<char>,
    pub submodule: bool,
    pub source: Source,
    /// Load a file the Agent held back for its size.
    pub force: bool,
}

impl Document {
    pub fn file(path: String, status: Option<char>, place: Option<Place>) -> Document {
        Document { path, from: None, status, submodule: false, source: Source::File(place), force: false }
    }

    pub fn is_diff(&self) -> bool {
        !matches!(self.source, Source::File(_))
    }

    /// Whether `other` shows the same thing, whatever its options.
    fn same_as(&self, other: &Document) -> bool {
        self.path == other.path
            && match (&self.source, &other.source) {
                (Source::File(_), Source::File(_)) => true,
                (a, b) => a == b,
            }
    }

    /// The versions the document compares, old then new. A file has one.
    fn sides(&self) -> Vec<Option<(String, Rev)>> {
        let old = self.from.clone().unwrap_or_else(|| self.path.clone());
        let path = self.path.clone();
        match &self.source {
            Source::File(_) => vec![Some((path, Rev::Worktree))],
            Source::Staged => vec![Some((old, Rev::Commit("HEAD".into()))), Some((path, Rev::Index))],
            Source::Changes => vec![Some((old, Rev::Index)), Some((path, Rev::Worktree))],
            Source::Commit { id, parent } => vec![parent.clone().map(|parent| (old, Rev::Commit(parent))), Some((path, Rev::Commit(id.clone())))],
        }
    }

    fn title(&self) -> String {
        let name = self.path.rsplit('/').next().unwrap_or(&self.path);
        match &self.source {
            Source::File(_) => name.to_owned(),
            Source::Commit { id, .. } => format!("{name} ({})", &id[..id.len().min(7)]),
            Source::Staged | Source::Changes => {
                let suffix = match self.status {
                    Some('U') => "Untracked",
                    Some('D') => "Deleted",
                    _ if self.source == Source::Staged => "Index",
                    _ => "Working Tree",
                };
                format!("{name} ({suffix})")
            }
        }
    }
}

pub fn group_source(group: Group) -> Source {
    match group {
        Group::Staged => Source::Staged,
        _ => Source::Changes,
    }
}

fn image_format(path: &str) -> Option<ImageFormat> {
    let extension = path.rsplit_once('.')?.1.to_lowercase();
    Some(match extension.as_str() {
        "png" => ImageFormat::Png,
        "jpg" | "jpeg" => ImageFormat::Jpeg,
        "gif" => ImageFormat::Gif,
        "webp" => ImageFormat::Webp,
        "bmp" => ImageFormat::Bmp,
        "ico" => ImageFormat::Ico,
        "svg" => ImageFormat::Svg,
        _ => return None,
    })
}

fn size(bytes: Option<u64>) -> String {
    match bytes {
        None => "none".into(),
        Some(b) if b < 1024 => format!("{b} B"),
        Some(b) if b < 1 << 20 => format!("{:.1} KB", b as f64 / 1024.),
        Some(b) => format!("{:.1} MB", b as f64 / (1 << 20) as f64),
    }
}

/// One version of an image, with what is known of it.
struct Picture {
    label: SharedString,
    image: Option<Arc<Image>>,
    dimensions: Option<(u32, u32)>,
    bytes: u64,
}

fn dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    let found = imagesize::blob_size(bytes).ok()?;
    Some((found.width as u32, found.height as u32))
}

/// Reads an SVG without opening the files it links to, and says whether it links
/// to any. GPUI would open them to draw it, and on Windows a network path in one
/// sends the user's credentials to that host.
fn read_svg(bytes: &[u8]) -> (Option<(u32, u32)>, bool) {
    let links = Arc::new(AtomicBool::new(false));
    let seen = links.clone();
    let options = usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: usvg::ImageHrefResolver::default_data_resolver(),
            resolve_string: Box::new(move |_, _| {
                seen.store(true, Ordering::Relaxed);
                None
            }),
        },
        ..Default::default()
    };
    let size = usvg::Tree::from_data(bytes, &options)
        .ok()
        .map(|tree| (tree.size().width().round() as u32, tree.size().height().round() as u32));
    (size, links.load(Ordering::Relaxed))
}

enum Shown {
    Nothing,
    Loading,
    Text,
    Pictures(Vec<Option<Picture>>),
    Notice { text: SharedString, load_anyway: bool },
}

/// The Find box over the open document (Ctrl+F).
struct Find {
    input: Entity<InputState>,
    hits: Vec<DiffSpanHighlight>,
    positions: Vec<DiffLinePosition>,
    current: usize,
    _subscription: Subscription,
}

pub struct Editor {
    pub open: Option<Document>,
    pub inline: bool,
    pub hidden_lines: bool,
    /// Follow mode: the Change modified last opens by itself, scrolled to the edit.
    pub follow: bool,
    /// An SVG shows as text instead of as a picture.
    pub svg_source: bool,
    diff: Entity<DiffState>,
    held: Vec<Option<Rc<Held<Content>>>>,
    shown: Shown,
    /// The place to mark in the open file.
    mark: Option<DiffSpanHighlight>,
    /// The lines added on the modified side, from one, as start and end.
    added: Vec<(usize, usize)>,
    find: Option<Find>,
    /// How much the pictures are scaled. None fits them in their space.
    picture_zoom: Option<f32>,
    /// The space a picture has, from the last frame, to know the scale that fits it.
    picture_space: Rc<Cell<Size<Pixels>>>,
    generation: usize,
    task: Task<()>,
    /// Files opened in this window, newest first. Quick Open lists them.
    pub recent: Vec<String>,
}

impl Editor {
    pub fn new(cx: &mut Context<Workspace>) -> Editor {
        let diff = cx.new(|cx| DiffState::new([], cx).with_mode(DiffMode::Split).with_context_lines(None));
        Editor {
            open: None,
            inline: false,
            hidden_lines: false,
            follow: false,
            svg_source: false,
            diff,
            held: Vec::new(),
            shown: Shown::Nothing,
            mark: None,
            added: Vec::new(),
            find: None,
            picture_zoom: None,
            picture_space: Rc::default(),
            generation: 0,
            task: Task::ready(()),
            recent: Vec::new(),
        }
    }

    pub fn is_loading(&self) -> bool {
        matches!(self.shown, Shown::Loading)
    }

    pub fn as_image(&self, document: &Document) -> bool {
        image_format(&document.path).is_some_and(|format| !(format == ImageFormat::Svg && self.svg_source))
    }

    /// Opens a document in the Preview tab.
    pub fn open(&mut self, document: Document, agent: &Agent, cx: &mut Context<Workspace>) {
        let same = self.open.as_ref().is_some_and(|open| open.same_as(&document));
        if !matches!(document.source, Source::Commit { .. }) && document.status != Some('D') {
            self.recent.retain(|path| *path != document.path);
            self.recent.insert(0, document.path.clone());
            self.recent.truncate(20);
        }
        if !same {
            self.held.clear();
            self.shown = Shown::Loading;
            self.find = None;
            self.picture_zoom = None;
            self.diff.update(cx, |state, cx| state.set_files([], cx));
        }
        self.open = Some(document);
        self.read(agent, false, cx);
    }

    /// Reads the open document again, after the repo changed.
    pub fn refresh(&mut self, agent: &Agent, cx: &mut Context<Workspace>) {
        if self.open.as_ref().is_some_and(|open| !matches!(open.source, Source::Commit { .. })) {
            self.read(agent, true, cx);
        }
    }

    /// Scales the pictures by `steps` of a quarter, starting from the scale that fits them. False when no picture is shown.
    pub fn zoom_pictures(&mut self, steps: f32) -> bool {
        let Shown::Pictures(pictures) = &self.shown else { return false };
        let space = self.picture_space.get();
        let fit = pictures
            .iter()
            .flatten()
            .filter_map(|picture| picture.dimensions)
            .filter(|_| space.width > px(0.) && space.height > px(0.))
            .map(|(w, h)| (f32::from(space.width) / w as f32).min(f32::from(space.height) / h as f32).min(1.))
            .fold(1., f32::min);
        let scale = self.picture_zoom.unwrap_or(fit);
        self.picture_zoom = Some((scale * 1.25_f32.powf(steps)).clamp(0.05, 32.));
        true
    }

    pub fn close(&mut self, cx: &mut Context<Workspace>) {
        self.open = None;
        self.held.clear();
        self.shown = Shown::Nothing;
        self.mark = None;
        self.find = None;
        self.generation += 1;
        self.task = Task::ready(());
        self.diff.update(cx, |state, cx| state.set_files([], cx));
    }

    fn read(&mut self, agent: &Agent, again: bool, cx: &mut Context<Workspace>) {
        let Some(document) = self.open.clone() else { return };
        self.generation += 1;
        let generation = self.generation;
        let raw = self.as_image(&document);
        let reads: Vec<_> = document
            .sides()
            .into_iter()
            .enumerate()
            .map(|(index, side)| {
                side.map(|(path, rev)| {
                    let held = self.held.get(index).cloned().flatten();
                    agent.ask_again::<Content>(Ask::Read { path, rev, force: document.force, raw }, held.as_deref())
                })
            })
            .collect();
        self.task = cx.spawn(async move |this, cx| {
            let mut answers = Vec::new();
            for read in reads {
                answers.push(match read {
                    Some(read) => Some(read.await),
                    None => None,
                });
            }
            let _ = this.update(cx, |workspace, cx| {
                let editor = &mut workspace.editor;
                if editor.generation != generation {
                    return;
                }
                let mut held = Vec::new();
                for answer in answers {
                    match answer {
                        None => held.push(None),
                        Some(Ok(answer)) => held.push(Some(Rc::new(answer))),
                        Some(Err(message)) => {
                            editor.shown = Shown::Notice { text: message.into(), load_anyway: false };
                            cx.notify();
                            return;
                        }
                    }
                }
                let unchanged = again
                    && held.len() == editor.held.len()
                    && held.iter().zip(&editor.held).all(|(new, old)| match (new, old) {
                        (Some(new), Some(old)) => Rc::ptr_eq(&new.value, &old.value),
                        (None, None) => true,
                        _ => false,
                    });
                if unchanged {
                    return;
                }
                // A file that is gone from the working tree closes.
                if matches!(document.source, Source::File(_)) && again && matches!(held[0].as_ref().map(|h| &*h.value), Some(Content::Missing(_))) {
                    editor.close(cx);
                    cx.notify();
                    return;
                }
                let before = std::mem::replace(&mut editor.held, held);
                editor.display(&document, again, before.last().cloned().flatten(), cx);
                cx.notify();
            });
        });
    }

    fn contents(&self) -> Vec<Option<&Content>> {
        self.held.iter().map(|held| held.as_ref().map(|held| &*held.value)).collect()
    }

    /// Shows what was read. `before` is the modified side as it was shown, when it is read again.
    fn display(&mut self, document: &Document, again: bool, before: Option<Rc<Held<Content>>>, cx: &mut Context<Workspace>) {
        let contents = self.contents();
        if document.submodule {
            self.shown = Shown::Notice { text: "This Change is a submodule. Its content is not shown.".into(), load_anyway: false };
            return;
        }
        if contents.iter().flatten().any(|content| matches!(content, Content::Binary(_))) {
            let sizes: Vec<String> = contents
                .iter()
                .map(|content| size(match content {
                    Some(Content::Binary(bytes)) => Some(*bytes),
                    Some(Content::Text(text)) => Some(text.len() as u64),
                    _ => None,
                }))
                .collect();
            self.shown = Shown::Notice { text: format!("Binary file. {}", sizes.join(" → ")).into(), load_anyway: false };
            return;
        }
        if let Some(Content::Large(bytes)) = contents.iter().flatten().find(|content| matches!(content, Content::Large(_))) {
            self.shown = Shown::Notice { text: format!("This file is large ({}), so it was not loaded.", size(Some(*bytes))).into(), load_anyway: true };
            return;
        }
        if self.as_image(document) {
            let format = image_format(&document.path).expect("an image has a format");
            let pictures = document
                .sides()
                .iter()
                .zip(&contents)
                .map(|(side, content)| {
                    let (_, rev) = side.as_ref()?;
                    let Some(Content::Bytes(encoded)) = content else { return None };
                    let bytes = whatadiff_protocol::unbase64(encoded)?;
                    let label = match rev {
                        Rev::Worktree => "Working Tree".to_owned(),
                        Rev::Index => "Index".to_owned(),
                        Rev::Commit(id) if id == "HEAD" => "HEAD".to_owned(),
                        Rev::Commit(id) => id[..id.len().min(7)].to_owned(),
                    };
                    let (dimensions, links_out) = match format {
                        ImageFormat::Svg => read_svg(&bytes),
                        _ => (dimensions(&bytes), false),
                    };
                    Some(Picture {
                        label: if links_out { format!("{label}, not drawn: it links to files outside it") } else { label }.into(),
                        dimensions,
                        bytes: bytes.len() as u64,
                        image: (!links_out).then(|| Arc::new(Image::from_bytes(format, bytes))),
                    })
                })
                .collect();
            self.shown = Shown::Pictures(pictures);
            return;
        }
        let texts: Vec<&str> = contents
            .iter()
            .map(|content| match content {
                Some(Content::Text(text)) => text.as_str(),
                _ => "",
            })
            .collect();
        let (file, added) = match &document.source {
            Source::File(_) => (DiffFile::unchanged(document.path.clone(), texts[0]), Vec::new()),
            _ => {
                let old_exists = matches!(contents[0], Some(Content::Text(_)));
                let new_exists = matches!(contents[1], Some(Content::Text(_)));
                patch_file(document, texts[0], texts[1], old_exists, new_exists)
            }
        };
        let file = match grammar(language_of(&document.path)) {
            Some(grammar) => file.with_language(grammar),
            None => file,
        };
        let path = document.path.clone();
        let place = match &document.source {
            Source::File(place) => place.clone(),
            _ => None,
        };
        // Follow mode shows the edit: the first line that differs from the version shown before or, on opening, from the old side.
        let edit = (self.follow && document.is_diff())
            .then(|| match (again, before.as_deref().map(|held| &*held.value)) {
                (false, _) => first_difference(texts[0], texts[1]),
                (true, Some(Content::Text(before))) => first_difference(before, texts[1]),
                (true, _) => None,
            })
            .flatten();
        self.mark = place.as_ref().and_then(|place| {
            let line = texts[0].lines().nth(place.line.checked_sub(1)? as usize)?;
            let start = byte_at(line, place.column.saturating_sub(1));
            let end = byte_at(line, place.column.saturating_sub(1) + place.length);
            Some(DiffSpanHighlight::new(DiffLinePosition::new(path.clone(), DiffSide::Modified, place.line as usize), start..end.max(start)))
        });
        self.diff.update(cx, |state, cx| {
            let top = again.then(|| state.top_visible_line(DiffSide::Modified).or_else(|| state.top_visible_line(DiffSide::Original))).flatten();
            state.set_files([file], cx);
            let edit = edit
                .map(|line| DiffLinePosition::new(path.clone(), DiffSide::Modified, line.saturating_sub(CONTEXT).max(1)))
                .filter(|position| state.has_line(position));
            if let Some(edit) = edit {
                state.scroll_to_line(edit, cx);
            } else if let Some(top) = top {
                state.scroll_to_line(top, cx);
            } else if let Some(place) = &place {
                state.scroll_to_line(DiffLinePosition::new(path, DiffSide::Modified, place.line as usize), cx);
            }
        });
        if let Some(find) = &self.find {
            let query = find.input.read(cx).value().to_string();
            self.search(&query, again, cx);
        }
        self.added = added;
        self.shown = Shown::Text;
    }

    pub fn load_anyway(&mut self, agent: &Agent, cx: &mut Context<Workspace>) {
        if let Some(mut document) = self.open.clone() {
            document.force = true;
            self.open(document, agent, cx);
        }
    }

    pub fn toggle_svg_source(&mut self, agent: &Agent, cx: &mut Context<Workspace>) {
        self.svg_source = !self.svg_source;
        if let Some(document) = self.open.clone() {
            self.held.clear();
            self.open(document, agent, cx);
        }
    }

    pub fn toggle_hidden_lines(&mut self, cx: &mut Context<Workspace>) {
        self.hidden_lines = !self.hidden_lines;
        let context = self.hidden_lines.then_some(CONTEXT);
        self.diff.update(cx, |state, cx| state.set_context_lines(context, cx));
    }

    pub fn next_change(&mut self, forward: bool, cx: &mut Context<Workspace>) {
        self.diff.update(cx, |state, cx| if forward { state.next_change(cx) } else { state.previous_change(cx) });
    }

    /// The text selected in the open document, when it is on one line.
    pub fn selected_text(&self, cx: &gpui_kit::App) -> Option<String> {
        let text = self.diff.read(cx).selected_text(cx);
        (!text.is_empty() && !text.trim_end_matches('\n').contains('\n')).then(|| text.trim_end_matches('\n').to_owned())
    }

    /// Opens the Find box on the open document.
    pub fn find(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        if !matches!(self.shown, Shown::Text) {
            return;
        }
        let seed = self.selected_text(cx);
        if self.find.is_none() {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder("Find"));
            let subscription = cx.subscribe_in(&input, window, |workspace, input, event, _, cx| match event {
                InputEvent::Change => {
                    let query = input.read(cx).value().to_string();
                    workspace.editor.search(&query, false, cx);
                    cx.notify();
                }
                InputEvent::PressEnter { secondary, .. } => {
                    workspace.editor.step_find(!secondary, cx);
                    cx.notify();
                }
                _ => {}
            });
            self.find = Some(Find { input, hits: Vec::new(), positions: Vec::new(), current: 0, _subscription: subscription });
        }
        let find = self.find.as_ref().expect("made above");
        let input = find.input.clone();
        input.update(cx, |state, cx| {
            if let Some(seed) = &seed {
                state.set_value(seed.clone(), window, cx);
            }
            state.focus(window, cx);
            state.select_all(window, cx);
        });
        let query = input.read(cx).value().to_string();
        self.search(&query, false, cx);
    }

    pub fn close_find(&mut self) -> bool {
        self.find.take().is_some()
    }

    /// Finds `query` in the open document. `again` keeps the current hit and the scroll, for a document read again.
    fn search(&mut self, query: &str, again: bool, cx: &mut Context<Workspace>) {
        let Some(find) = &mut self.find else { return };
        let previous = find.current;
        find.hits.clear();
        find.positions.clear();
        find.current = 0;
        if query.is_empty() {
            return;
        }
        let lower = query.to_lowercase();
        for file in self.diff.read(cx).files() {
            for (position, text) in file.source_lines() {
                let text_lower = text.to_lowercase();
                // Lowercasing can change byte lengths; such lines are matched as they are.
                let haystack = if text_lower.len() == text.len() { text_lower.as_str() } else { text.as_ref() };
                for (start, _) in haystack.match_indices(&lower) {
                    find.hits.push(DiffSpanHighlight::new(position.clone(), start..start + lower.len()));
                    find.positions.push(position.clone());
                }
            }
        }
        if again {
            find.current = previous.min(find.positions.len().saturating_sub(1));
            return;
        }
        self.step_find_to(0, cx);
    }

    fn step_find(&mut self, forward: bool, cx: &mut Context<Workspace>) {
        let Some(find) = &self.find else { return };
        let count = find.positions.len();
        if count == 0 {
            return;
        }
        let next = if forward { (find.current + 1) % count } else { (find.current + count - 1) % count };
        self.step_find_to(next, cx);
    }

    fn step_find_to(&mut self, index: usize, cx: &mut Context<Workspace>) {
        let Some(find) = &mut self.find else { return };
        let Some(position) = find.positions.get(index).cloned() else { return };
        find.current = index;
        self.diff.update(cx, |state, cx| state.scroll_to_line(position, cx));
    }

    /// The tab, its breadcrumbs and the actions at its right.
    pub fn render_chrome(&self, window: &Window, cx: &mut Context<Workspace>) -> AnyElement {
        let theme = cx.theme();
        let action = |id: &'static str, icon: IconName, tip: &'static str, on: bool| {
            Button::new(id).ghost().xsmall().icon(Icon::new(icon)).tooltip(tip).selected(on)
        };
        let follow = action("follow", IconName::Eye, "Follow Mode", self.follow).on_click(cx.listener(|workspace, _, _, cx| {
            workspace.toggle_follow(cx);
        }));
        // With no tab open, the bar still holds the Follow mode toggle in its corner.
        let Some(document) = &self.open else {
            return div().flex().flex_none().items_center().justify_end().h(px(35.)).pr(px(8.)).bg(theme.tab_bar).child(follow).into_any_element();
        };
        let name = document.path.rsplit('/').next().unwrap_or(&document.path).to_owned();
        let is_text_diff = document.is_diff() && !self.as_image(document);
        let is_svg = image_format(&document.path) == Some(ImageFormat::Svg);
        let narrow = self.is_narrow(window);
        let tab = div()
            .flex()
            .items_center()
            .h(px(35.))
            .px(px(10.))
            .gap(px(6.))
            .border_t_2()
            .border_color(theme.ring)
            .bg(theme.tab_active)
            .text_sm()
            .text_color(theme.tab_active_foreground)
            .child(img(file_icon(&name)).size(px(16.)))
            .child(document.title())
            .when_some(document.status, |this, status| {
                this.child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(status_color(status, cx)).child(status.to_string()))
            })
            .child(action("close", IconName::X, "Close", false).on_click(cx.listener(|workspace, _, _, cx| {
                workspace.editor.close(cx);
                cx.notify();
            })));
        let actions = div()
            .flex()
            .items_center()
            .gap(px(2.))
            .pr(px(8.))
            .when(is_svg, |this| {
                let (icon, tip) = if self.svg_source { (IconName::Image, "Show Image") } else { (IconName::Code, "Show Source") };
                this.child(action("source", icon, tip, false).on_click(cx.listener(|workspace, _, _, cx| {
                    if let Some(agent) = workspace.agent.clone() {
                        workspace.editor.toggle_svg_source(&agent, cx);
                    }
                    cx.notify();
                })))
            })
            .when(is_text_diff, |this| {
                this.child(action("previous", IconName::ArrowUp, "Previous Change", false).on_click(cx.listener(|workspace, _, _, cx| {
                    workspace.editor.next_change(false, cx);
                })))
                .child(action("next", IconName::ArrowDown, "Next Change", false).on_click(cx.listener(|workspace, _, _, cx| {
                    workspace.editor.next_change(true, cx);
                })))
                .child(action("hidden", IconName::FoldVertical, "Collapse Unchanged Regions", self.hidden_lines).on_click(cx.listener(
                    |workspace, _, _, cx| {
                        workspace.editor.toggle_hidden_lines(cx);
                        cx.notify();
                    },
                )))
                .child(
                    action(
                        "inline",
                        if self.inline || narrow { IconName::Rows2 } else { IconName::Columns2 },
                        if self.inline { "Side by Side View" } else { "Inline View" },
                        false,
                    )
                    .on_click(cx.listener(|workspace, _, _, cx| {
                        workspace.editor.inline = !workspace.editor.inline;
                        cx.notify();
                    })),
                )
            })
            .child(follow);
        let parts: Vec<&str> = document.path.split('/').collect();
        let crumbs = div()
            .flex()
            .items_center()
            .h(px(22.))
            .pl(px(16.))
            .gap(px(2.))
            .text_xs()
            .text_color(theme.muted_foreground)
            .overflow_hidden()
            .children(parts.iter().enumerate().map(|(i, part)| {
                let last = i + 1 == parts.len();
                div()
                    .flex()
                    .items_center()
                    .flex_none()
                    .gap(px(2.))
                    .when(last, |this| this.child(img(file_icon(part)).size(px(14.))))
                    .child((*part).to_owned())
                    .when(!last, |this| this.child(Icon::new(IconName::ChevronRight).xsmall()))
            }));
        div()
            .flex()
            .flex_col()
            .flex_none()
            .child(div().flex().items_center().justify_between().bg(theme.tab_bar).child(tab).child(actions))
            .child(crumbs)
            .into_any_element()
    }

    fn is_narrow(&self, window: &Window) -> bool {
        // The sidebar and the Activity bar take about 350px of the window.
        window.viewport_size().width < px(SIDE_BY_SIDE_MIN_WIDTH + 350.)
    }

    pub fn render_body(&mut self, window: &mut Window, cx: &mut Context<Workspace>) -> AnyElement {
        let theme = cx.theme().clone();
        let mode = if self.inline || self.is_narrow(window) { DiffMode::Unified } else { DiffMode::Split };
        if self.diff.read(cx).mode() != mode {
            let diff = self.diff.clone();
            cx.defer(move |cx| diff.update(cx, |state, cx| state.set_mode(mode, cx)));
        }
        match &self.shown {
            Shown::Nothing | Shown::Loading => div().flex_1().into_any_element(),
            Shown::Notice { text, load_anyway } => div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(12.))
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(text.clone())
                .when(*load_anyway, |this| {
                    this.child(Button::new("load-anyway").label("Load Anyway").small().on_click(cx.listener(|workspace, _, _, cx| {
                        if let Some(agent) = workspace.agent.clone() {
                            workspace.editor.load_anyway(&agent, cx);
                        }
                        cx.notify();
                    })))
                })
                .into_any_element(),
            Shown::Pictures(pictures) => div()
                .flex_1()
                .flex()
                .gap(px(16.))
                .p(px(16.))
                .children(pictures.iter().enumerate().map(|(i, picture)| match picture {
                    None => div()
                        .flex_1()
                        .h_full()
                        .rounded(px(6.))
                        .border_1()
                        .border_dashed()
                        .border_color(theme.border)
                        .bg(theme.muted)
                        .into_any_element(),
                    Some(picture) => div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(
                            div()
                                .id(("picture", i))
                                .relative()
                                .flex_1()
                                .min_h_0()
                                .flex()
                                .map(|this| match self.picture_zoom {
                                    Some(_) => this.overflow_scroll(),
                                    None => this.items_center().justify_center(),
                                })
                                .rounded(px(6.))
                                .border_1()
                                .border_color(theme.border)
                                .child({
                                    let space = self.picture_space.clone();
                                    canvas(move |bounds, _, _| space.set(bounds.size), |_, _, _, _| ()).absolute().size_full()
                                })
                                .children(picture.image.clone().map(|image| {
                                    let shown = img(image).with_fallback(|| div().child("This image could not be shown.").into_any_element());
                                    match (self.picture_zoom, picture.dimensions) {
                                        (Some(zoom), Some((w, h))) => {
                                            shown.flex_none().m_auto().w(px(w as f32 * zoom)).h(px(h as f32 * zoom)).into_any_element()
                                        }
                                        _ => shown.max_w_full().max_h_full().object_fit(ObjectFit::ScaleDown).into_any_element(),
                                    }
                                })),
                        )
                        .child(
                            div()
                                .flex()
                                .justify_center()
                                .gap(px(12.))
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(picture.label.clone())
                                .children(picture.dimensions.map(|(w, h)| format!("{w}x{h}")))
                                .child(size(Some(picture.bytes)))
                                .children(self.picture_zoom.map(|zoom| format!("{:.0}%", zoom * 100.))),
                        )
                        .into_any_element(),
                }))
                .into_any_element(),
            Shown::Text => {
                let mut spans: Vec<DiffSpanHighlight> = self.mark.iter().cloned().collect();
                let mut find_bar = None;
                if let Some(find) = &self.find {
                    spans.extend(find.hits.iter().enumerate().map(|(i, hit)| {
                        let strength = if i == find.current { 0.55 } else { 0.25 };
                        hit.clone().with_background(theme.warning.opacity(strength))
                    }));
                    let count = if find.hits.is_empty() { "No results".to_owned() } else { format!("{} of {}", find.current + 1, find.hits.len()) };
                    find_bar = Some(
                        div()
                            .absolute()
                            .top(px(4.))
                            .right(px(20.))
                            .w(px(320.))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .p(px(4.))
                            .rounded(px(6.))
                            .border_1()
                            .border_color(theme.border)
                            .bg(theme.popover)
                            .shadow_md()
                            .capture_key_down(cx.listener(|workspace, event: &KeyDownEvent, window, cx| {
                                if event.keystroke.key == "escape" && workspace.editor.close_find() {
                                    cx.stop_propagation();
                                    workspace.focus_self(window, cx);
                                }
                            }))
                            .child(div().flex_1().child(Input::new(&find.input).small()))
                            .child(div().flex_none().text_xs().text_color(theme.muted_foreground).child(count)),
                    );
                }
                // The Diff tints added lines too faintly to see on a black background, so they get a second coat.
                let added: Vec<DiffDecoration> = match &self.open {
                    Some(document) => self
                        .added
                        .iter()
                        .map(|&(start, end)| {
                            DiffDecoration::new(DiffLineRange::new(document.path.clone(), DiffSide::Modified, start, end))
                                .with_background(theme.success.opacity(0.14))
                        })
                        .collect(),
                    None => Vec::new(),
                };
                div()
                    .id("document")
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        Diff::new(&self.diff)
                            .header_visible(false)
                            .sticky_header(false)
                            .hunk_separator(DiffHunkSeparator::LineInfo)
                            .span_highlights(spans)
                            .decorations(added)
                            .size_full(),
                    )
                    .children(find_bar)
                    .into_any_element()
            }
        }
    }
}

/// The byte where a line's `units`-th UTF-16 unit starts.
pub fn byte_at(line: &str, units: usize) -> usize {
    let mut counted = 0;
    for (byte, c) in line.char_indices() {
        if counted >= units {
            return byte;
        }
        counted += c.len_utf16();
    }
    line.len()
}

/// The longest the window waits for an exact diff. After it, the diff is coarser.
const DIFF_TIME: Duration = Duration::from_millis(300);

/// The whole of both versions as one patch, so the Diff can show every line, and
/// the lines added on the new side, from one, as start and end.
/// The first line of `new`, from one, that is not as it was in `old`. None when they are the same.
fn first_difference(old: &str, new: &str) -> Option<usize> {
    if old == new {
        return None;
    }
    let same = new.split_inclusive('\n').zip(old.split_inclusive('\n')).take_while(|(new, old)| new == old).count();
    // A cut at the end leaves no line after it, so the last line shows it.
    Some((same + 1).min(new.split_inclusive('\n').count().max(1)))
}

fn patch_file(document: &Document, old: &str, new: &str, old_exists: bool, new_exists: bool) -> (DiffFile, Vec<(usize, usize)>) {
    let new_path = document.path.as_str();
    let old_path = document.from.as_deref().unwrap_or(new_path);
    if old_exists && new_exists && old == new {
        return (DiffFile::unchanged(new_path.to_owned(), new), Vec::new());
    }
    // Lines end at '\n' only, as the Diff reads them. similar would also end one at a lone '\r'.
    let old_lines: Vec<&str> = old.split_inclusive('\n').collect();
    let new_lines: Vec<&str> = new.split_inclusive('\n').collect();
    let diff = similar::TextDiff::configure().timeout(DIFF_TIME).diff_slices(&old_lines, &new_lines);
    let added = diff
        .ops()
        .iter()
        .filter(|op| matches!(op.tag(), similar::DiffTag::Insert | similar::DiffTag::Replace))
        .map(|op| (op.new_range().start + 1, op.new_range().end))
        .collect();
    let from = if old_exists { format!("a/{old_path}") } else { "/dev/null".to_owned() };
    let to = if new_exists { format!("b/{new_path}") } else { "/dev/null".to_owned() };
    let mut patch = format!("diff --git a/{old_path} b/{new_path}\n");
    if old_path != new_path {
        patch.push_str(&format!("rename from {old_path}\nrename to {new_path}\n"));
    }
    // One hunk that holds every line of both versions.
    let range = |count: usize| format!("{},{count}", usize::from(count > 0));
    patch.push_str(&format!("--- {from}\n+++ {to}\n@@ -{} +{} @@\n", range(old_lines.len()), range(new_lines.len())));
    for change in diff.iter_all_changes() {
        let sign = match change.tag() {
            similar::ChangeTag::Equal => ' ',
            similar::ChangeTag::Delete => '-',
            similar::ChangeTag::Insert => '+',
        };
        let line = change.value();
        patch.push(sign);
        patch.push_str(line);
        if !line.ends_with('\n') {
            patch.push_str("\n\\ No newline at end of file\n");
        }
    }
    match DiffFile::parse(&patch) {
        Ok(mut files) if !files.is_empty() => (files.remove(0), added),
        _ => (DiffFile::unchanged(new_path.to_owned(), new), Vec::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn changes(path: &str) -> Document {
        Document { path: path.into(), from: None, status: Some('M'), submodule: false, source: Source::Changes, force: false }
    }

    #[test]
    fn follow_mode_finds_the_first_edited_line() {
        assert_eq!(first_difference("a\nb\nc\n", "a\nb\nc\n"), None);
        assert_eq!(first_difference("a\nb\nc\n", "a\nB\nc\n"), Some(2));
        assert_eq!(first_difference("a\nb\n", "a\nb\nc\n"), Some(3));
        // Lines cut from the end: the last line left is the place.
        assert_eq!(first_difference("a\nb\nc\n", "a\n"), Some(1));
        assert_eq!(first_difference("", "a\n"), Some(1));
        assert_eq!(first_difference("a\n", ""), Some(1));
    }

    #[test]
    fn a_patch_carries_every_line_of_both_versions() {
        let old = "one\ntwo\nthree\nfour\nfive\nsix\nseven\n";
        let new = "one\ntwo\nTHREE\nfour\nfive\nsix\nseven\neight\n";
        let (file, _) = patch_file(&changes("a.txt"), old, new, true, true);
        assert_eq!((file.additions(), file.deletions()), (2, 1));
        let lines: Vec<String> = file.source_lines().map(|(_, text)| text.to_string()).collect();
        assert!(lines.iter().any(|line| line.trim_end() == "one") && lines.iter().any(|line| line.trim_end() == "seven"));
    }

    #[test]
    fn added_lines_count_from_one_on_the_new_side() {
        let added = |old, new| patch_file(&changes("a.txt"), old, new, true, true).1;
        assert_eq!(added("a\nb\nc\n", "a\nB\nc\nd\n"), [(2, 2), (4, 4)]);
        assert_eq!(added("", "x\ny\n"), [(1, 2)]);
        assert!(added("a\nb\n", "a\n").is_empty());
        assert_eq!(added("a\nb", "a\nb\n"), [(2, 2)]);
    }

    #[test]
    fn a_lone_carriage_return_stays_inside_its_line() {
        let (file, added) = patch_file(&changes("cr.txt"), "one\rtwo\nthree\n", "one\rTWO\nthree\n", true, true);
        assert_eq!((file.additions(), file.deletions()), (1, 1));
        assert_eq!(added, [(1, 1)]);
    }

    #[test]
    fn an_svg_that_links_out_is_not_drawn() {
        let linked = br#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="2"><image href="//host/share/x.png" width="4" height="2"/></svg>"#;
        assert_eq!(read_svg(linked), (Some((4, 2)), true));
        let plain = br#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="2"><rect width="4" height="2"/></svg>"#;
        assert_eq!(read_svg(plain), (Some((4, 2)), false));
    }

    #[test]
    fn a_new_file_is_all_added() {
        let (file, _) = patch_file(&changes("n.txt"), "", "a\nb\n", false, true);
        assert_eq!((file.additions(), file.deletions()), (2, 0));
    }

    #[test]
    fn identical_versions_show_the_file() {
        let (file, _) = patch_file(&changes("same.txt"), "x\n", "x\n", true, true);
        assert_eq!(file.additions() + file.deletions(), 0);
        assert_eq!(file.source_lines().count(), 1);
    }

    #[test]
    fn columns_count_utf16_units() {
        assert_eq!(byte_at("é😀 x", 0), 0);
        assert_eq!(byte_at("é😀 x", 1), 2);
        assert_eq!(byte_at("é😀 x", 3), 6);
        assert_eq!(byte_at("ab", 9), 2);
    }

    #[test]
    fn titles_say_which_version() {
        assert_eq!(changes("src/a.rs").title(), "a.rs (Working Tree)");
        let mut staged = changes("a.rs");
        staged.source = Source::Staged;
        assert_eq!(staged.title(), "a.rs (Index)");
        staged.status = Some('U');
        assert_eq!(staged.title(), "a.rs (Untracked)");
    }
}
