//! The Source Control view: the groups of Changes and the Graph, as rows.

use std::collections::{BTreeMap, HashMap, HashSet};

use whatadiff_protocol::{Change, Commit, Status};

use crate::explorer::natural_cmp;
use crate::icons::{file_icon, folder_icon};
use crate::rows::{Content, Decoration, Group, Key, Row};

pub fn group_list(status: &Status, group: Group) -> &[Change] {
    match group {
        Group::Merge => &status.merge,
        Group::Staged => &status.staged,
        Group::Changes => &status.changes,
    }
}

/// A group's Changes in the order its List view shows them.
pub fn by_path(list: &[Change]) -> Vec<&Change> {
    let mut sorted: Vec<&Change> = list.iter().collect();
    sorted.sort_by(|a, b| a.path.cmp(&b.path));
    sorted
}

fn split(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}

/// Where a renamed file came from, as short as it can be said.
fn renamed_from(change: &Change, from: &str) -> String {
    let (dir, _) = split(&change.path);
    let (from_dir, from_name) = split(from);
    let from = if from_dir == dir { from_name } else { from };
    if dir.is_empty() { format!("← {from}") } else { format!("{dir} ← {from}") }
}

fn change_row(key: Key, change: &Change, depth: usize, description: String) -> Row {
    let (_, name) = split(&change.path);
    Row::item(key, depth, Some(file_icon(name)), name.to_owned()).description(description).decoration(Decoration::Letter(change.status))
}

pub struct ChangeOptions<'a> {
    pub tree: bool,
    pub collapsed: &'a HashSet<Group>,
    /// The folders closed in the Tree view. They start open, as in VS Code.
    pub closed_dirs: &'a HashSet<(Group, String)>,
}

pub fn change_rows(status: &Status, options: &ChangeOptions) -> Vec<Row> {
    let mut rows = Vec::new();
    for group in Group::ALL {
        let list = group_list(status, group);
        if list.is_empty() {
            continue;
        }
        let open = !options.collapsed.contains(&group);
        let mut group_rows = vec![Row {
            key: Key::Group(group),
            depth: 1,
            twistie: Some(open),
            leaf_space: false,
            content: Content::Group { group, count: list.len() },
            wash: None,
            through: None,
        }];
        if open && options.tree {
            tree_rows(group, list, options.closed_dirs, &mut group_rows);
        } else if open {
            for change in by_path(list) {
                let description = match &change.from {
                    Some(from) => renamed_from(change, from),
                    None => split(&change.path).0.to_owned(),
                };
                group_rows.push(change_row(Key::Change(group, change.path.clone()), change, 2, description));
            }
        }
        for row in &mut group_rows {
            row.wash = Some(group);
        }
        rows.extend(group_rows);
    }
    rows
}

#[derive(Default)]
struct Folder<'a> {
    dirs: BTreeMap<&'a str, Folder<'a>>,
    files: Vec<&'a Change>,
}

/// The Changes of a group nested under their folders, as VS Code's "View as Tree" lists them.
fn tree_rows(group: Group, list: &[Change], closed: &HashSet<(Group, String)>, rows: &mut Vec<Row>) {
    let mut root = Folder::default();
    for change in list {
        let mut node = &mut root;
        let (dir, _) = split(&change.path);
        for part in dir.split('/').filter(|part| !part.is_empty()) {
            node = node.dirs.entry(part).or_default();
        }
        node.files.push(change);
    }
    push_tree(group, &root, "", 2, closed, rows);
}

fn push_tree(group: Group, node: &Folder, prefix: &str, depth: usize, closed: &HashSet<(Group, String)>, rows: &mut Vec<Row>) {
    let mut dirs: Vec<&&str> = node.dirs.keys().collect();
    dirs.sort_by(|a, b| natural_cmp(a, b));
    for first in dirs {
        // A folder whose only child is another folder shares one row with it.
        let mut names = vec![*first];
        let mut dir = &node.dirs[first];
        while dir.files.is_empty() && dir.dirs.len() == 1 {
            let (only, inner) = dir.dirs.iter().next().expect("one folder");
            names.push(only);
            dir = inner;
        }
        let path = format!("{prefix}{}", names.join("/"));
        let open = !closed.contains(&(group, path.clone()));
        let last = names.last().expect("one name");
        rows.push(Row::item(Key::ChangeDir(group, path.clone()), depth, Some(folder_icon(last, open)), names.join(" / ")).twistie(open));
        if open {
            push_tree(group, dir, &format!("{path}/"), depth + 1, closed, rows);
        }
    }
    let mut files = node.files.clone();
    files.sort_by(|a, b| natural_cmp(split(&a.path).1, split(&b.path).1));
    for change in files {
        let description = change.from.as_ref().map(|from| format!("← {from}")).unwrap_or_default();
        rows.push(change_row(Key::Change(group, change.path.clone()), change, depth, description).leaf());
    }
}

pub fn graph_rows(commits: &[Commit], expanded: &HashSet<String>, commit_changes: &HashMap<String, Vec<Change>>) -> Vec<Row> {
    let mut rows = Vec::new();
    for (index, commit) in commits.iter().enumerate() {
        rows.push(Row {
            key: Key::Commit(commit.id.clone()),
            depth: 0,
            twistie: None,
            leaf_space: false,
            content: Content::Commit {
                lanes: index,
                subject: commit.subject.clone().into(),
                author: commit.author.clone().into(),
                refs: commit.refs.clone(),
                time: commit.time,
            },
            wash: None,
            through: None,
        });
        if !expanded.contains(&commit.id) {
            continue;
        }
        match commit_changes.get(&commit.id) {
            Some(changes) => {
                for change in changes {
                    let description = match &change.from {
                        Some(from) => renamed_from(change, from),
                        None => split(&change.path).0.to_owned(),
                    };
                    let mut row = change_row(Key::CommitFile(commit.id.clone(), change.path.clone()), change, 1, description);
                    row.through = Some(index);
                    rows.push(row);
                }
            }
            None => rows.push(Row {
                key: Key::Commit(format!("{}:loading", commit.id)),
                depth: 1,
                twistie: None,
                leaf_space: false,
                content: Content::Loading,
                wash: None,
                through: Some(index),
            }),
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(path: &str, status: char) -> Change {
        Change { path: path.into(), status, from: None, submodule: false }
    }

    fn keys(rows: &[Row]) -> Vec<String> {
        rows.iter()
            .map(|row| match &row.key {
                Key::Group(group) => format!("[{}]", group.title()),
                Key::Change(_, path) => path.clone(),
                Key::ChangeDir(_, path) => format!("{path}/"),
                other => format!("{other:?}"),
            })
            .collect()
    }

    #[test]
    fn groups_list_their_changes_by_path_and_skip_empty_groups() {
        let status = Status { staged: vec![change("b.rs", 'M'), change("a/x.rs", 'A')], ..Status::default() };
        let options = ChangeOptions { tree: false, collapsed: &HashSet::new(), closed_dirs: &HashSet::new() };
        assert_eq!(keys(&change_rows(&status, &options)), ["[Staged Changes]", "a/x.rs", "b.rs"]);
    }

    #[test]
    fn the_tree_view_nests_files_under_shared_folder_rows() {
        let status = Status { changes: vec![change("src/ui/a.rs", 'M'), change("src/ui/b.rs", 'M'), change("top.rs", 'U')], ..Status::default() };
        let options = ChangeOptions { tree: true, collapsed: &HashSet::new(), closed_dirs: &HashSet::new() };
        assert_eq!(keys(&change_rows(&status, &options)), ["[Changes]", "src/ui/", "src/ui/a.rs", "src/ui/b.rs", "top.rs"]);
    }

    #[test]
    fn a_rename_says_where_it_came_from() {
        let renamed = Change { path: "src/new.rs".into(), status: 'R', from: Some("src/old.rs".into()), submodule: false };
        assert_eq!(renamed_from(&renamed, "src/old.rs"), "src ← old.rs");
        assert_eq!(renamed_from(&renamed, "lib/old.rs"), "src ← lib/old.rs");
    }
}
