//! The Search view (Ctrl+Shift+F): text search over the repo's files.

use std::collections::HashSet;
use std::time::Duration;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{AppContext as _, Context, Entity, Subscription, Task, Window};
use whatadiff_protocol::{Ask, Found, Match, Query};

use crate::editor::{Place, byte_at};
use crate::icons::file_icon;
use crate::rows::{Content, Key, Row};
use crate::workspace::Workspace;

const TYPING_PAUSE: Duration = Duration::from_millis(250);
/// VS Code shows at most this much of a line before the match.
const BEFORE_MATCH: usize = 26;
/// The most matches one line shows.
const MATCHES_PER_LINE: usize = 50;

#[derive(Clone, Copy, PartialEq)]
pub enum Toggle {
    Case,
    Word,
    Regex,
}

/// One match, as a row of the results shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub place: Place,
    pub text: String,
    /// Where the match is in `text`, in bytes.
    pub span: std::ops::Range<usize>,
}

pub struct FileHits {
    pub path: String,
    pub hits: Vec<Hit>,
}

pub struct Search {
    pub input: Entity<InputState>,
    pub case: bool,
    pub word: bool,
    pub regex: bool,
    pub files: Vec<FileHits>,
    pub message: String,
    pub collapsed: HashSet<String>,
    sequence: usize,
    task: Task<()>,
    _subscription: Subscription,
}

impl Search {
    pub fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Search {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Search"));
        let subscription = cx.subscribe_in(&input, window, |workspace, _, event, _, cx| match event {
            InputEvent::Change => workspace.search.run(TYPING_PAUSE, workspace.agent.clone(), cx),
            InputEvent::PressEnter { .. } => workspace.search.run(Duration::ZERO, workspace.agent.clone(), cx),
            _ => {}
        });
        Search {
            input,
            case: false,
            word: false,
            regex: false,
            files: Vec::new(),
            message: String::new(),
            collapsed: HashSet::new(),
            sequence: 0,
            task: Task::ready(()),
            _subscription: subscription,
        }
    }

    pub fn toggle(&mut self, which: Toggle, agent: Option<std::rc::Rc<crate::agent::Agent>>, cx: &mut Context<Workspace>) {
        let flag = match which {
            Toggle::Case => &mut self.case,
            Toggle::Word => &mut self.word,
            Toggle::Regex => &mut self.regex,
        };
        *flag = !*flag;
        self.run(Duration::ZERO, agent, cx);
    }

    /// Puts the cursor in the input, and searches for `seed` when there is one.
    pub fn focus(&mut self, seed: Option<String>, window: &mut Window, cx: &mut Context<Workspace>) {
        self.input.update(cx, |input, cx| {
            if let Some(seed) = seed {
                input.set_value(seed, window, cx);
            }
            input.focus(window, cx);
            input.select_all(window, cx);
        });
    }

    fn query(&self, cx: &Context<Workspace>) -> Query {
        Query { query: self.input.read(cx).value().to_string(), regex: self.regex, case: self.case, word: self.word }
    }

    pub fn run(&mut self, pause: Duration, agent: Option<std::rc::Rc<crate::agent::Agent>>, cx: &mut Context<Workspace>) {
        self.sequence += 1;
        let sequence = self.sequence;
        let query = self.query(cx);
        if query.query.is_empty() {
            self.files.clear();
            self.message.clear();
            self.collapsed.clear();
            self.task = Task::ready(());
            cx.notify();
            return;
        }
        let Some(agent) = agent else { return };
        self.task = cx.spawn(async move |this, cx| {
            if !pause.is_zero() {
                cx.background_executor().timer(pause).await;
            }
            let Ok(asked) = this.update(cx, |workspace, _| {
                (workspace.search.sequence == sequence).then(|| agent.ask::<Found>(Ask::Search(query.clone())))
            }) else {
                return;
            };
            let Some(asked) = asked else { return };
            let found = asked.await;
            let _ = this.update(cx, |workspace, cx| {
                let search = &mut workspace.search;
                if search.sequence != sequence {
                    return;
                }
                search.collapsed.clear();
                match found {
                    Ok(found) if found.cancelled => return,
                    Ok(found) => {
                        let finder = matcher(&query);
                        search.files = found
                            .files
                            .into_iter()
                            .map(|file| FileHits { hits: file.matches.iter().flat_map(|m| hits_of(m, &query, finder.as_ref())).collect(), path: file.path })
                            .collect();
                        search.message = message(&search.files, found.truncated);
                    }
                    Err(error) => {
                        search.files.clear();
                        search.message = error;
                    }
                }
                cx.notify();
            });
        });
    }

    pub fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        for file in &self.files {
            let open = !self.collapsed.contains(&file.path);
            let (dir, name) = file.path.rsplit_once('/').unwrap_or(("", &file.path));
            rows.push(Row::item(Key::SearchFile(file.path.clone()), 1, Some(file_icon(name)), name.to_owned()).twistie(open).description(dir.to_owned()).count(file.hits.len()));
            if !open {
                continue;
            }
            for (index, hit) in file.hits.iter().enumerate() {
                let mut row = Row::item(Key::Match(file.path.clone(), index), 2, None, "").leaf();
                row.content = Content::Match {
                    before: cut_left(&hit.text[..hit.span.start]).into(),
                    found: hit.text[hit.span.clone()].to_owned().into(),
                    after: hit.text[hit.span.end..].to_owned().into(),
                };
                rows.push(row);
            }
        }
        rows
    }

    pub fn hit(&self, path: &str, index: usize) -> Option<&Hit> {
        self.files.iter().find(|file| file.path == path)?.hits.get(index)
    }
}

fn message(files: &[FileHits], truncated: bool) -> String {
    let count: usize = files.iter().map(|file| file.hits.len()).sum();
    if count == 0 {
        return "No results found.".into();
    }
    let plural = |n: usize, word: &str| format!("{n} {word}{}", if n == 1 { "" } else { "s" });
    let mut text = format!("{} in {}", plural(count, "result"), plural(files.len(), "file"));
    if truncated {
        text.push_str(". The result set only contains a subset of all matches. Be more specific in your search to narrow down the results.");
    }
    text
}

/// The query as a regex, to find every match in a line.
fn matcher(query: &Query) -> Option<regex::Regex> {
    let source = if query.regex { query.query.clone() } else { regex::escape(&query.query) };
    let source = if query.word { format!(r"\b(?:{source})\b") } else { source };
    regex::RegexBuilder::new(&source).case_insensitive(!query.case).build().ok()
}

fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// git reports one match per line. VS Code shows one row per match, so the rest are found here.
fn hits_of(found: &Match, query: &Query, finder: Option<&regex::Regex>) -> Vec<Hit> {
    let at = byte_at(&found.text, found.at);
    let mut spans: Vec<std::ops::Range<usize>> = Vec::new();
    if let Some(finder) = finder {
        let mut start = at;
        while spans.len() < MATCHES_PER_LINE && start <= found.text.len() {
            let Some(hit) = finder.find_at(&found.text, start) else { break };
            if hit.is_empty() {
                start = hit.end() + found.text[hit.end()..].chars().next().map_or(1, char::len_utf8);
                continue;
            }
            spans.push(hit.range());
            start = hit.end();
        }
    }
    // When the two engines disagree, git's place for the first match is the one shown.
    if spans.first().is_none_or(|span| span.start != at) {
        let length = if query.regex { found.text[at..].chars().next().map_or(0, char::len_utf8) } else { query.query.len() };
        spans = vec![at..(at + length).min(found.text.len())];
    }
    spans
        .into_iter()
        .map(|span| Hit {
            place: Place {
                line: found.line,
                column: found.column + utf16_len(&found.text[..span.start]) - found.at,
                length: utf16_len(&found.text[span.clone()]),
            },
            text: found.text.clone(),
            span,
        })
        .collect()
}

/// VS Code's `lcut`: keeps the end of the text, cut at a word boundary.
fn cut_left(text: &str) -> String {
    let trimmed = text.trim_start();
    if trimmed.chars().count() < BEFORE_MATCH {
        return trimmed.to_owned();
    }
    let boundaries = regex::Regex::new(r"\b").expect("a valid pattern");
    let mut start = 0;
    for boundary in boundaries.find_iter(trimmed) {
        if trimmed[boundary.start()..].chars().count() < BEFORE_MATCH {
            break;
        }
        start = boundary.start();
    }
    if start == 0 { trimmed.to_owned() } else { format!("…{}", trimmed[start..].trim_start()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(text: &str) -> Query {
        Query { query: text.into(), regex: false, case: false, word: false }
    }

    #[test]
    fn every_match_in_a_line_gets_a_row() {
        let found = Match { line: 3, column: 5, text: "let foo = foo + FOO;".into(), at: 4 };
        let hits = hits_of(&found, &query("foo"), matcher(&query("foo")).as_ref());
        let columns: Vec<usize> = hits.iter().map(|hit| hit.place.column).collect();
        assert_eq!(columns, [5, 11, 17]);
        assert_eq!(hits[2].span, 16..19);
    }

    #[test]
    fn columns_count_utf16_units() {
        let found = Match { line: 1, column: 5, text: "é😀 ab ab".into(), at: 4 };
        let hits = hits_of(&found, &query("ab"), matcher(&query("ab")).as_ref());
        assert_eq!(hits.iter().map(|hit| hit.place.column).collect::<Vec<_>>(), [5, 8]);
    }

    #[test]
    fn a_long_start_is_cut_at_a_word() {
        assert_eq!(cut_left("   short "), "short ");
        assert_eq!(cut_left("the quick brown fox jumps over the lazy dog and "), "…jumps over the lazy dog and ");
    }

    #[test]
    fn the_message_counts_results_and_files() {
        let file = FileHits { path: "a".into(), hits: vec![Hit { place: Place { line: 1, column: 1, length: 1 }, text: "a".into(), span: 0..1 }] };
        assert_eq!(message(&[file], false), "1 result in 1 file");
        assert_eq!(message(&[], false), "No results found.");
    }
}
