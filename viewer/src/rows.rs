//! The rows of the sidebar's trees and lists, as data, and how one row is
//! drawn. Every row is 22px high, so a pane is a uniform list of them.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::{
    AnyElement, App, ElementId, FontWeight, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, WeakEntity, Window, div, img, prelude::FluentBuilder as _, px,
};
use whatadiff_protocol::{ListenerKind, Ref, RefKind};

use crate::graph::{self, RowLanes};
use crate::workspace::Workspace;

pub const ROW_HEIGHT: f32 = 22.;

/// The groups of the Source Control view, in the order they are shown.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Group {
    Merge,
    Staged,
    Changes,
}

impl Group {
    pub const ALL: [Group; 3] = [Group::Merge, Group::Staged, Group::Changes];

    pub fn title(self) -> &'static str {
        match self {
            Group::Merge => "Merge Changes",
            Group::Staged => "Staged Changes",
            Group::Changes => "Changes",
        }
    }
}

/// The groups of the Ports panel, in the order they are shown.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PortGroup {
    Here,
    Others,
    Stopped,
}

impl PortGroup {
    pub const ALL: [PortGroup; 3] = [PortGroup::Here, PortGroup::Others, PortGroup::Stopped];

    pub fn title(self) -> &'static str {
        match self {
            PortGroup::Here => "This repo",
            PortGroup::Others => "Others",
            PortGroup::Stopped => "Stopped",
        }
    }
}

/// What a row stands for. Selection and clicks are by key.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Key {
    Dir(String),
    File(String),
    Group(Group),
    Change(Group, String),
    ChangeDir(Group, String),
    Commit(String),
    CommitFile(String, String),
    SearchFile(String),
    Match(String, usize),
    PortGroup(PortGroup),
    /// A port, and the name of what listens on it.
    Port(Option<u16>, String),
}

impl Key {
    fn element_id(&self) -> ElementId {
        SharedString::from(format!("{self:?}")).into()
    }
}

/// The mark at the right end of a row.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Decoration {
    None,
    /// The status letter of a file.
    Letter(char),
    /// A dot in the color of the strongest status inside a folder.
    Dot(char),
    /// Dims the row, for a file git ignores.
    Ignored,
}

pub enum Content {
    Item { icon: Option<SharedString>, name: SharedString, description: Option<SharedString>, decoration: Decoration, count: Option<usize> },
    Group { group: Group, count: usize },
    Commit { lanes: usize, subject: SharedString, author: SharedString, refs: Vec<Ref>, time: i64 },
    Match { before: SharedString, found: SharedString, after: SharedString },
    Port { port: SharedString, kind: ListenerKind, name: SharedString, place: SharedString, state: SharedString, web: bool, running: bool },
    Loading,
}

pub struct Row {
    pub key: Key,
    pub depth: usize,
    /// `Some(open)` for a row that opens and closes.
    pub twistie: Option<bool>,
    /// A leaf of a tree keeps the space of the twistie its folders have.
    pub leaf_space: bool,
    pub content: Content,
    /// The group whose background this row sits on.
    pub wash: Option<Group>,
    /// The Graph row whose lines pass beside this row, for a commit's files.
    pub through: Option<usize>,
}

impl Row {
    pub fn item(key: Key, depth: usize, icon: Option<SharedString>, name: impl Into<SharedString>) -> Row {
        Row {
            key,
            depth,
            twistie: None,
            leaf_space: false,
            content: Content::Item { icon, name: name.into(), description: None, decoration: Decoration::None, count: None },
            wash: None,
            through: None,
        }
    }

    pub fn twistie(mut self, open: bool) -> Row {
        self.twistie = Some(open);
        self
    }

    pub fn leaf(mut self) -> Row {
        self.leaf_space = true;
        self
    }

    pub fn description(mut self, text: impl Into<SharedString>) -> Row {
        let text = text.into();
        if let Content::Item { description, .. } = &mut self.content {
            *description = (!text.is_empty()).then_some(text);
        }
        self
    }

    pub fn decoration(mut self, mark: Decoration) -> Row {
        if let Content::Item { decoration, .. } = &mut self.content {
            *decoration = mark;
        }
        self
    }

    pub fn count(mut self, n: usize) -> Row {
        if let Content::Item { count, .. } = &mut self.content {
            *count = Some(n);
        }
        self
    }
}

/// The color git decorations use for a status letter.
pub fn status_color(status: char, cx: &App) -> Hsla {
    let theme = cx.theme();
    match status {
        'A' | 'C' => theme.green,
        'U' => theme.green_light,
        'D' => theme.red,
        'R' => theme.cyan,
        '!' => theme.magenta,
        _ => theme.yellow,
    }
}

pub fn group_color(group: Group, cx: &App) -> Hsla {
    match group {
        Group::Merge => status_color('!', cx),
        Group::Staged => status_color('A', cx),
        Group::Changes => status_color('M', cx),
    }
}

fn group_icon(group: Group) -> IconName {
    match group {
        Group::Merge => IconName::TriangleAlert,
        Group::Staged => IconName::Check,
        Group::Changes => IconName::Pencil,
    }
}

/// The icon and color that tell a program, a container and a database apart. A stopped one keeps a faint color.
fn listener_icon(kind: ListenerKind, running: bool, cx: &App) -> Icon {
    let theme = cx.theme();
    let (icon, color) = match kind {
        ListenerKind::Process => (IconName::SquareTerminal, theme.green),
        ListenerKind::Container => (IconName::Container, theme.blue),
        ListenerKind::Database => (IconName::Database, theme.yellow),
    };
    Icon::new(icon).small().text_color(if running { color } else { color.opacity(0.5) })
}

fn ref_icon(kind: RefKind) -> IconName {
    match kind {
        RefKind::Head => IconName::Target,
        RefKind::Branch => IconName::GitBranch,
        RefKind::Remote => IconName::Cloud,
        RefKind::Tag => IconName::Tag,
    }
}

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// How long ago something was, in VS Code's short words: "now", "5 mins", "2 wks".
pub fn time_since(time: i64, now: i64) -> String {
    const SPANS: [(i64, &str); 6] = [(365 * DAY, "yr"), (30 * DAY, "mo"), (7 * DAY, "wk"), (DAY, "day"), (HOUR, "hr"), (MINUTE, "min")];
    let seconds = (now - time).max(0);
    match SPANS.iter().find(|(length, _)| seconds >= *length) {
        None => "now".into(),
        Some((length, unit)) => {
            let count = seconds / length;
            format!("{count} {unit}{}", if count == 1 { "" } else { "s" })
        }
    }
}

/// What every row of one list needs besides itself.
#[derive(Clone)]
pub struct Shared {
    pub owner: WeakEntity<Workspace>,
    pub selected: Option<Key>,
    pub lanes: Rc<Vec<RowLanes>>,
    pub now: i64,
}

pub fn render(row: &Row, index: usize, rows: &[Row], shared: &Shared, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let selected = shared.selected.as_ref() == Some(&row.key);
    let key = row.key.clone();
    let owner = shared.owner.clone();
    let mut element = div()
        .id(row.key.element_id())
        .w_full()
        .h(px(ROW_HEIGHT))
        .flex()
        .items_center()
        .pr(px(4.))
        .rounded(px(4.))
        .text_sm()
        .whitespace_nowrap()
        .overflow_hidden()
        .cursor_pointer()
        .when(selected, |this| this.bg(theme.list_active))
        .when(!selected, |this| this.hover(|this| this.bg(theme.list_hover)))
        .on_click(move |_, window, cx| {
            let key = key.clone();
            let _ = owner.update(cx, |workspace, cx| workspace.click_row(key, window, cx));
        });

    if let Some(group) = row.wash {
        // The group's rows share one rounded block on a light wash of its color.
        let first = matches!(row.content, Content::Group { .. });
        let last = rows.get(index + 1).is_none_or(|next| next.wash != Some(group));
        element = element.bg(group_color(group, cx).opacity(if selected { 0.22 } else { 0.07 })).rounded(px(0.));
        if first {
            element = element.rounded_t(px(6.));
        }
        if last {
            element = element.rounded_b(px(6.));
        }
    }

    if let Some(through) = row.through.and_then(|i| shared.lanes.get(i)) {
        element = element.child(graph::through_element(through, cx));
    }
    let indent = px(row.depth as f32 * 8.);
    element = match row.twistie {
        Some(open) => element.child(
            div()
                .flex_none()
                .pl(indent)
                .w(indent + px(20.))
                .flex()
                .items_center()
                .child(Icon::new(if open { IconName::ChevronDown } else { IconName::ChevronRight }).small().text_color(theme.muted_foreground)),
        ),
        None => element.child(div().flex_none().w(indent + if row.leaf_space { px(20.) } else { px(0.) })),
    };

    let drawn = match &row.content {
        Content::Item { icon, name, description, decoration, count } => {
            let ignored = *decoration == Decoration::Ignored;
            let name_color = if ignored { theme.muted_foreground } else { theme.sidebar_foreground };
            element
                .when_some(icon.clone(), |this, icon| this.child(img(icon).flex_none().size(px(16.)).mr(px(6.))))
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .gap(px(6.))
                        .child(div().flex_none().text_color(name_color).child(name.clone()))
                        .when_some(description.clone(), |this, text| {
                            this.child(div().min_w_0().truncate().text_xs().text_color(theme.muted_foreground).child(text))
                        }),
                )
                .when_some(*count, |this, count| {
                    this.child(
                        div()
                            .flex_none()
                            .ml(px(6.))
                            .px(px(6.))
                            .rounded_full()
                            .text_xs()
                            .bg(theme.secondary)
                            .text_color(theme.secondary_foreground)
                            .child(count.to_string()),
                    )
                })
                .map(|this| match decoration {
                    Decoration::Letter(status) => this.child(
                        div()
                            .flex_none()
                            .w(px(16.))
                            .ml(px(4.))
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(status_color(*status, cx))
                            .child(status.to_string()),
                    ),
                    Decoration::Dot(status) => this.child(
                        div().flex_none().mx(px(6.)).size(px(6.)).rounded_full().bg(status_color(*status, cx).opacity(0.8)),
                    ),
                    _ => this,
                })
                .into_any_element()
        }
        Content::Group { group, count } => element
            .child(Icon::new(group_icon(*group)).small().text_color(group_color(*group, cx)).mr(px(6.)))
            .child(div().flex_1().font_weight(FontWeight::SEMIBOLD).text_color(group_color(*group, cx)).child(group.title()))
            .child(div().flex_none().mx(px(6.)).text_xs().font_weight(FontWeight::BOLD).text_color(theme.foreground).child(count.to_string()))
            .into_any_element(),
        Content::Commit { lanes, subject, author, refs, time } => {
            let head = *lanes == 0;
            let lanes_element = shared.lanes.get(*lanes).map(|row_lanes| graph::row_element(row_lanes, head, cx));
            element
                .pl(px(0.))
                .children(lanes_element)
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .gap(px(6.))
                        .child(div().min_w_0().truncate().when(head, |this| this.font_weight(FontWeight::SEMIBOLD)).child(subject.clone()))
                        .child(div().min_w_0().flex_shrink_0().max_w(px(120.)).truncate().text_xs().text_color(theme.muted_foreground).child(author.clone())),
                )
                .children(refs.iter().enumerate().map(|(i, reference)| {
                    let (background, foreground) = match reference.kind {
                        RefKind::Head => (theme.blue, theme.background),
                        RefKind::Remote => (theme.magenta, theme.background),
                        RefKind::Branch | RefKind::Tag => (theme.secondary, theme.secondary_foreground),
                    };
                    // As in VS Code, the first ref shows its name and the others only their icon.
                    div()
                        .flex()
                        .items_center()
                        .flex_none()
                        .ml(px(4.))
                        .h(px(18.))
                        .px(px(4.))
                        .gap(px(2.))
                        .rounded_full()
                        .text_xs()
                        .bg(background)
                        .text_color(foreground)
                        .child(Icon::new(ref_icon(reference.kind)).xsmall())
                        .when(i == 0, |this| this.max_w(px(140.)).overflow_hidden().child(div().truncate().child(reference.name.clone())))
                }))
                .child(
                    div()
                        .flex_none()
                        .mx(px(6.))
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(time_since(*time, shared.now)),
                )
                .into_any_element()
        }
        Content::Match { before, found, after } => element
            .child(
                div()
                    .flex()
                    .min_w_0()
                    .overflow_hidden()
                    .child(div().flex_none().child(before.clone()))
                    .child(div().flex_none().bg(theme.warning.opacity(0.35)).rounded(px(2.)).child(found.clone()))
                    .child(div().min_w_0().truncate().child(after.clone())),
            )
            .into_any_element(),
        Content::Port { port, kind, name, place, state, web, running } => element
            .child(div().flex_none().w(px(52.)).text_color(if *web { theme.link } else { theme.muted_foreground }).child(port.clone()))
            .child(listener_icon(*kind, *running, cx).mr(px(6.)))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .gap(px(6.))
                    .child(div().flex_none().text_color(if *running { theme.sidebar_foreground } else { theme.muted_foreground }).child(name.clone()))
                    .child(div().min_w_0().truncate().text_xs().text_color(theme.muted_foreground).child(place.clone())),
            )
            .child(div().flex_none().mx(px(6.)).text_xs().text_color(theme.muted_foreground).child(state.clone()))
            .into_any_element(),
        Content::Loading => element.child(div().text_color(theme.muted_foreground).child("Loading…")).into_any_element(),
    };
    div().w_full().px(px(4.)).child(drawn).into_any_element()
}

/// A section of the sidebar with a header that opens and closes it.
pub fn pane_header(
    id: &'static str,
    title: SharedString,
    open: bool,
    actions: Option<AnyElement>,
    owner: WeakEntity<Workspace>,
    _window: &mut Window,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme();
    div()
        .id(id)
        .flex_none()
        .h(px(28.))
        .mx(px(4.))
        .pl(px(4.))
        .flex()
        .items_center()
        .gap(px(4.))
        .rounded(px(4.))
        .cursor_pointer()
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .hover(|this| this.bg(theme.list_hover))
        .on_click(move |_, _, cx| {
            let _ = owner.update(cx, |workspace, cx| workspace.toggle_pane(id, cx));
        })
        .child(Icon::new(if open { IconName::ChevronDown } else { IconName::ChevronRight }).small().text_color(theme.muted_foreground))
        .child(div().flex_1().min_w_0().truncate().child(title.to_uppercase()))
        .children(actions)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ages_use_the_largest_whole_unit() {
        assert_eq!(time_since(100, 130), "now");
        assert_eq!(time_since(0, 5 * MINUTE), "5 mins");
        assert_eq!(time_since(0, HOUR), "1 hr");
        assert_eq!(time_since(0, 15 * DAY), "2 wks");
        assert_eq!(time_since(0, 400 * DAY), "1 yr");
        assert_eq!(time_since(10, 0), "now");
    }
}
