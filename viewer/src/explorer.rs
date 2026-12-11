//! The Explorer: the repo's files as a tree.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use whatadiff_protocol::{Entry, Listing, Status};

use crate::icons::{file_icon, folder_icon};
use crate::rows::{Decoration, Key, Row};

/// VS Code sorts names without regard to case and reads digits as numbers.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let number = |chars: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut digits = String::new();
                    while let Some(c) = chars.next_if(char::is_ascii_digit) {
                        digits.push(c);
                    }
                    digits
                };
                let (x, y) = (number(&mut a), number(&mut b));
                let (x, y) = (x.trim_start_matches('0'), y.trim_start_matches('0'));
                let order = x.len().cmp(&y.len()).then_with(|| x.cmp(y));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(x), Some(y)) => {
                let order = x.to_lowercase().cmp(y.to_lowercase());
                if order != Ordering::Equal {
                    return order;
                }
                a.next();
                b.next();
            }
        }
    }
}

/// Which status a folder shows when its files have different ones. Same order as VS Code's git extension.
fn weight(status: char) -> u8 {
    match status {
        '!' => 9,
        'U' => 7,
        'A' | 'R' | 'C' => 5,
        'D' => 4,
        _ => 2,
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Flag {
    Ignored,
    Nested,
}

#[derive(Default)]
struct Node {
    dirs: HashMap<String, Node>,
    files: Vec<(String, Option<Flag>)>,
    flag: Option<Flag>,
    /// The path of a folder the Agent does not expand.
    lazy: Option<String>,
}

impl Node {
    fn reach(&mut self, parts: &[&str], flag: Option<Flag>) -> &mut Node {
        let mut node = self;
        for part in parts {
            let inherited = node.flag;
            node = node.dirs.entry((*part).to_owned()).or_insert_with(|| Node { flag: inherited, ..Node::default() });
        }
        if flag.is_some() {
            node.flag = flag;
        }
        node
    }

    /// Fills a folder the Agent does not expand with what was loaded for it.
    fn fill_lazy(&mut self, path: &str, lazy: &HashMap<String, Vec<Entry>>) {
        self.lazy = Some(path.to_owned());
        for entry in lazy.get(path).into_iter().flatten() {
            if entry.dir {
                self.reach(&[&entry.name], None).fill_lazy(&format!("{path}/{}", entry.name), lazy);
            } else {
                self.files.push((entry.name.clone(), self.flag));
            }
        }
    }
}

#[derive(Default)]
pub struct Explorer {
    tree: Option<Node>,
    file_status: HashMap<String, char>,
    folder_status: HashMap<String, char>,
}

impl Explorer {
    /// Call when the file list or the content of a closed folder changed.
    pub fn files_changed(&mut self) {
        self.tree = None;
    }

    /// Call when the Changes changed.
    pub fn status_changed(&mut self, status: &Status) {
        self.file_status.clear();
        self.folder_status.clear();
        for change in status.staged.iter().chain(&status.changes).chain(&status.merge) {
            self.file_status.insert(change.path.clone(), change.status);
            // A deleted file has no row, and VS Code does not mark its folders.
            if change.status == 'D' {
                continue;
            }
            for (slash, _) in change.path.match_indices('/') {
                let dir = &change.path[..slash];
                let stronger = self.folder_status.get(dir).is_none_or(|best| weight(change.status) > weight(*best));
                if stronger {
                    self.folder_status.insert(dir.to_owned(), change.status);
                }
            }
        }
    }

    pub fn status_of(&self, path: &str) -> Option<char> {
        self.file_status.get(path).copied()
    }

    fn tree(&mut self, listing: &Listing, lazy: &HashMap<String, Vec<Entry>>) -> &Node {
        self.tree.get_or_insert_with(|| {
            let mut root = Node::default();
            let mut add = |path: &str, flag: Option<Flag>| {
                let parts: Vec<&str> = path.split('/').collect();
                if let Some(folder) = path.strip_suffix('/') {
                    let node = root.reach(&parts[..parts.len() - 1], flag);
                    if flag.is_some() {
                        node.fill_lazy(folder, lazy);
                    }
                } else {
                    let (name, dirs) = parts.split_last().expect("split gives one part");
                    root.reach(dirs, None).files.push(((*name).to_owned(), flag));
                }
            };
            for path in &listing.files {
                add(path, None);
            }
            for path in &listing.ignored {
                add(path, Some(Flag::Ignored));
            }
            for path in &listing.nested {
                add(path, Some(Flag::Nested));
            }
            root
        })
    }

    /// Whether `path` is a closed folder whose content has to be asked for.
    pub fn is_lazy(&mut self, path: &str, listing: &Listing, lazy: &HashMap<String, Vec<Entry>>) -> bool {
        let mut node = Some(self.tree(listing, lazy));
        for part in path.split('/') {
            node = node.and_then(|n| n.dirs.get(part));
        }
        node.is_some_and(|n| n.lazy.is_some()) && !lazy.contains_key(path)
    }

    pub fn rows(&mut self, listing: &Listing, lazy: &HashMap<String, Vec<Entry>>, expanded: &HashSet<String>) -> Vec<Row> {
        let mut rows = Vec::new();
        self.tree(listing, lazy);
        let tree = self.tree.as_ref().expect("built above");
        push_rows(tree, "", 1, expanded, &self.file_status, &self.folder_status, &mut rows);
        rows
    }
}

fn push_rows(
    node: &Node,
    prefix: &str,
    depth: usize,
    expanded: &HashSet<String>,
    file_status: &HashMap<String, char>,
    folder_status: &HashMap<String, char>,
    rows: &mut Vec<Row>,
) {
    let mut dirs: Vec<&String> = node.dirs.keys().collect();
    dirs.sort_by(|a, b| natural_cmp(a, b));
    for first in dirs {
        // A folder whose only child is another folder shares one row with it, as in VS Code.
        let mut names = vec![first.as_str()];
        let mut dir = &node.dirs[first];
        while dir.files.is_empty() && dir.dirs.len() == 1 && dir.lazy.is_none() {
            let (only, inner) = dir.dirs.iter().next().expect("one folder");
            names.push(only);
            dir = inner;
        }
        let path = format!("{prefix}{}", names.join("/"));
        let open = expanded.contains(&path);
        let decoration = if dir.flag == Some(Flag::Ignored) {
            Decoration::Ignored
        } else {
            folder_status.get(&path).map_or(Decoration::None, |status| Decoration::Dot(*status))
        };
        let last = names.last().expect("one name");
        rows.push(Row::item(Key::Dir(path.clone()), depth, Some(folder_icon(last, open)), names.join(" / ")).twistie(open).decoration(decoration));
        if open {
            push_rows(dir, &format!("{path}/"), depth + 1, expanded, file_status, folder_status, rows);
        }
    }
    let mut files: Vec<&(String, Option<Flag>)> = node.files.iter().collect();
    files.sort_by(|a, b| natural_cmp(&a.0, &b.0));
    for (name, flag) in files {
        let path = format!("{prefix}{name}");
        let decoration = if *flag == Some(Flag::Ignored) {
            Decoration::Ignored
        } else {
            file_status.get(&path).map_or(Decoration::None, |status| Decoration::Letter(*status))
        };
        rows.push(Row::item(Key::File(path), depth, Some(file_icon(name)), name.clone()).leaf().decoration(decoration));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use whatadiff_protocol::Change;

    fn names(rows: &[Row]) -> Vec<String> {
        rows.iter()
            .map(|row| match (&row.key, &row.content) {
                (Key::Dir(path) | Key::File(path), crate::rows::Content::Item { .. }) => format!("{}{path}", "  ".repeat(row.depth - 1)),
                _ => String::new(),
            })
            .collect()
    }

    #[test]
    fn names_sort_as_vs_code_sorts_them() {
        let mut list = vec!["b10", "B2", "a", "b1"];
        list.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(list, ["a", "b1", "B2", "b10"]);
    }

    #[test]
    fn folders_come_first_and_a_lone_folder_shares_its_row() {
        let listing = Listing {
            files: vec!["src/deep/only/main.rs".into(), "README.md".into(), "docs/a.md".into(), "docs/b.md".into()],
            ..Listing::default()
        };
        let mut explorer = Explorer::default();
        let expanded: HashSet<String> = ["src/deep/only".into(), "docs".into()].into();
        let rows = explorer.rows(&listing, &HashMap::new(), &expanded);
        assert_eq!(names(&rows), ["docs", "  docs/a.md", "  docs/b.md", "src/deep/only", "  src/deep/only/main.rs", "README.md"]);
    }

    #[test]
    fn a_folder_shows_the_strongest_status_inside_it() {
        let mut explorer = Explorer::default();
        let change = |path: &str, status| Change { path: path.into(), status, from: None, submodule: false };
        explorer.status_changed(&Status {
            changes: vec![change("src/a.rs", 'M'), change("src/b.rs", 'U'), change("gone/c.rs", 'D')],
            ..Status::default()
        });
        assert_eq!(explorer.folder_status.get("src"), Some(&'U'));
        assert_eq!(explorer.folder_status.get("gone"), None);
        assert_eq!(explorer.status_of("src/a.rs"), Some('M'));
    }
}
