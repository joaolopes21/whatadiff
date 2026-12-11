//! The box over the window that picks one thing from a list by typing: Quick
//! Open (Ctrl+P), which finds a file by name, and the Theme picker.

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, FontWeight, HighlightStyle, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, SharedString, StyledText, Styled as _, Subscription, UniformListScrollHandle,
    Window, div, img, prelude::FluentBuilder as _, px, uniform_list,
};

use crate::editor::Place;
use crate::fuzzy::{fuzzy, rank_files};
use crate::icons::file_icon;
use crate::themes;
use crate::workspace::Workspace;

const MAX_ROWS: usize = 200;
const PAGE: usize = 10;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Files,
    Themes,
}

#[derive(Clone)]
pub struct Item {
    /// A file path or a Theme name.
    pub text: String,
    /// Where the letters of the query are, in chars of the name and of the folder.
    pub name: Vec<usize>,
    pub dir: Vec<usize>,
    pub group: Option<&'static str>,
}

/// Reads `name`, `name:12` and `name:12:5`.
pub fn parse(value: &str) -> (&str, Option<Place>) {
    let value = value.trim();
    let value = value.strip_suffix(':').unwrap_or(value);
    let number = |text: &str| if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) { None } else { text.parse::<u64>().ok() };
    let Some((rest, last)) = value.rsplit_once(':') else { return (value, None) };
    let Some(last) = number(last) else { return (value, None) };
    match rest.rsplit_once(':').and_then(|(query, middle)| Some((query, number(middle)?))) {
        Some((query, line)) => (query, Some(Place { line, column: last as usize, length: 0 })),
        None => (rest, Some(Place { line: last, column: 1, length: 0 })),
    }
}

pub struct Picker {
    pub kind: Kind,
    pub input: Entity<InputState>,
    pub items: Vec<Item>,
    pub focused: usize,
    /// The Theme to go back to when the user gives up.
    original: Option<String>,
    scroll: UniformListScrollHandle,
    _subscription: Subscription,
}

impl Picker {
    pub fn new(kind: Kind, window: &mut Window, cx: &mut Context<Workspace>) -> Picker {
        let placeholder = match kind {
            Kind::Files => "Search files by name (append : to go to line)",
            Kind::Themes => "Select Color Theme (Up/Down Keys to Preview)",
        };
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let subscription = cx.subscribe_in(&input, window, |workspace, _, event, window, cx| match event {
            InputEvent::Change => {
                workspace.update_picker(cx);
                if let Some(picker) = &workspace.picker {
                    picker.preview(cx);
                }
                cx.notify();
            }
            InputEvent::PressEnter { .. } => workspace.close_picker(true, window, cx),
            InputEvent::Blur => workspace.close_picker(false, window, cx),
            _ => {}
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        let original = (kind == Kind::Themes).then(|| themes::current(cx).to_string());
        Picker { kind, input, items: Vec::new(), focused: 0, original, scroll: UniformListScrollHandle::new(), _subscription: subscription }
    }

    pub fn value(&self, cx: &gpui_kit::App) -> String {
        self.input.read(cx).value().to_string()
    }

    /// Lists what matches the input again.
    pub fn update(&mut self, files: &[String], recent: &[String], cx: &gpui_kit::App) {
        let value = self.value(cx);
        self.items = match self.kind {
            Kind::Files => {
                let (query, _) = parse(&value);
                if query.is_empty() {
                    recent.iter().map(|path| Item { text: path.clone(), name: Vec::new(), dir: Vec::new(), group: Some("recently opened") }).collect()
                } else {
                    let paths = files.iter().map(String::as_str).filter(|path| !path.ends_with('/'));
                    rank_files(query, paths, MAX_ROWS)
                        .into_iter()
                        .map(|ranked| Item { text: ranked.path, name: ranked.name, dir: ranked.dir, group: Some("file results") })
                        .collect()
                }
            }
            Kind::Themes => {
                let mut found: Vec<(i32, Item)> = themes::names(cx)
                    .into_iter()
                    .filter_map(|name| {
                        let hit = fuzzy(&value, &name)?;
                        Some((hit.score, Item { text: name.to_string(), name: hit.positions, dir: Vec::new(), group: None }))
                    })
                    .collect();
                if !value.is_empty() {
                    found.sort_by(|a, b| b.0.cmp(&a.0));
                }
                found.into_iter().map(|(_, item)| item).collect()
            }
        };
        self.focused = match (&self.original, value.is_empty()) {
            (Some(original), true) => self.items.iter().position(|item| item.text == *original).unwrap_or(0),
            _ => 0,
        };
        self.scroll.scroll_to_item(self.focused, gpui_kit::ScrollStrategy::Top);
    }

    /// Shows the focused Theme while the user moves through the list.
    fn preview(&self, cx: &mut gpui_kit::App) {
        if self.kind == Kind::Themes {
            if let Some(item) = self.items.get(self.focused) {
                themes::show(&item.text, cx);
            }
        }
    }

    /// The user gave up: the Theme in use before the picker comes back.
    pub fn cancel(&self, cx: &mut gpui_kit::App) {
        if let Some(original) = &self.original {
            themes::show(original, cx);
        }
    }

    pub fn chosen(&self) -> Option<&Item> {
        self.items.get(self.focused)
    }

    /// Handles the keys that move through the list. True when the key was one of them.
    pub fn key(&mut self, key: &str, cx: &mut gpui_kit::App) -> bool {
        let count = self.items.len();
        if count == 0 {
            return matches!(key, "up" | "down" | "pageup" | "pagedown");
        }
        self.focused = match key {
            "down" => (self.focused + 1) % count,
            "up" => (self.focused + count - 1) % count,
            "pagedown" => (self.focused + PAGE).min(count - 1),
            "pageup" => self.focused.saturating_sub(PAGE),
            _ => return false,
        };
        self.scroll.scroll_to_item(self.focused, gpui_kit::ScrollStrategy::Center);
        self.preview(cx);
        true
    }

    pub fn render(&self, cx: &mut Context<Workspace>) -> AnyElement {
        let theme = cx.theme().clone();
        let items = self.items.clone();
        let focused = self.focused;
        let kind = self.kind;
        let highlight = HighlightStyle { color: Some(theme.blue), font_weight: Some(FontWeight::BOLD), ..Default::default() };
        let marked = move |text: &str, positions: &[usize]| -> StyledText {
            let mut ranges = Vec::new();
            let offsets: Vec<usize> = text.char_indices().map(|(at, _)| at).chain([text.len()]).collect();
            for &position in positions {
                if let (Some(&start), Some(&end)) = (offsets.get(position), offsets.get(position + 1)) {
                    ranges.push((start..end, highlight));
                }
            }
            StyledText::new(SharedString::from(text.to_owned())).with_highlights(ranges)
        };
        let height = (self.items.len().min(14) as f32) * 24.;
        let weak = cx.entity().downgrade();
        let list = uniform_list("picker-list", self.items.len(), move |range, _, cx| {
            let theme = cx.theme();
            range
                .map(|index| {
                    let item = &items[index];
                    let separator = item.group.filter(|group| index == 0 || items[index - 1].group != Some(group));
                    let weak = weak.clone();
                    let (dir, name) = match kind {
                        Kind::Files => item.text.rsplit_once('/').unwrap_or(("", &item.text)),
                        Kind::Themes => ("", item.text.as_str()),
                    };
                    div()
                        .id(index)
                        .h(px(24.))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .mx(px(4.))
                        .px(px(8.))
                        .rounded(px(4.))
                        .text_sm()
                        .cursor_pointer()
                        .when(index == focused, |this| this.bg(theme.list_active))
                        .when(index != focused, |this| this.hover(|this| this.bg(theme.list_hover)))
                        .on_mouse_down(gpui_kit::MouseButton::Left, move |_, window, cx| {
                            window.prevent_default();
                            let _ = weak.update(cx, |workspace, cx| {
                                if let Some(picker) = &mut workspace.picker {
                                    picker.focused = index;
                                }
                                workspace.close_picker(true, window, cx);
                            });
                        })
                        .when(kind == Kind::Files, |this| this.child(img(file_icon(name)).flex_none().size(px(16.))))
                        .child(div().flex_none().child(marked(name, &item.name)))
                        .when(!dir.is_empty(), |this| {
                            this.child(div().min_w_0().truncate().text_xs().text_color(theme.muted_foreground).child(marked(dir, &item.dir)))
                        })
                        .child(div().flex_1())
                        .when_some(separator, |this, group| this.child(div().flex_none().text_xs().text_color(theme.muted_foreground).child(group)))
                })
                .collect()
        })
        .track_scroll(&self.scroll)
        .h(px(height));
        div()
            .absolute()
            .top(px(8.))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(
                div()
                    .id("picker")
                    .w(px(600.))
                    .max_w_4_5()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .p(px(6.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.popover)
                    .shadow_lg()
                    .capture_key_down(cx.listener(|workspace, event: &KeyDownEvent, window, cx| {
                        let key = event.keystroke.key.as_str();
                        if key == "escape" {
                            cx.stop_propagation();
                            workspace.close_picker(false, window, cx);
                            return;
                        }
                        if let Some(picker) = &mut workspace.picker {
                            if picker.key(key, cx) {
                                cx.stop_propagation();
                                cx.notify();
                            }
                        }
                    }))
                    .child(Input::new(&self.input).small())
                    .when(!self.items.is_empty(), |this| this.child(list)),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_and_column_can_follow_the_name() {
        assert_eq!(parse("main.rs"), ("main.rs", None));
        assert_eq!(parse("main.rs:12"), ("main.rs", Some(Place { line: 12, column: 1, length: 0 })));
        assert_eq!(parse("main.rs:12:5"), ("main.rs", Some(Place { line: 12, column: 5, length: 0 })));
        assert_eq!(parse("main.rs:"), ("main.rs", None));
        assert_eq!(parse(" a:b "), ("a:b", None));
    }
}
