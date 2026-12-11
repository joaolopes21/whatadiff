//! Text search over the repo's files, run by `git grep` so that ignored files
//! stay out, as they do in VS Code.

use std::io::{BufRead, BufReader};
use std::process::{Child, Stdio};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::git::{text, Repo};

/// The search stops here and says it was cut short.
const MAX_MATCHES: usize = 2000;
/// A longer line is cut around its match.
const MAX_LINE: usize = 240;
const BEFORE_MATCH: usize = 40;

#[derive(Deserialize)]
pub struct Query {
    pub query: String,
    #[serde(default)]
    pub regex: bool,
    #[serde(default)]
    pub case: bool,
    #[serde(default)]
    pub word: bool,
}

#[derive(Serialize)]
pub struct Match {
    pub line: u64,
    /// Where the match starts in the line, counted as the editor counts columns.
    pub column: usize,
    pub text: String,
    /// Where the match starts in `text`, counted the same way from 0. A long
    /// line is cut, so this is not always `column - 1`.
    pub at: usize,
}

#[derive(Serialize)]
pub struct FileMatches {
    pub path: String,
    pub matches: Vec<Match>,
}

#[derive(Serialize, Default)]
pub struct Found {
    pub files: Vec<FileMatches>,
    pub count: usize,
    pub truncated: bool,
    /// A newer search replaced this one before it finished.
    pub cancelled: bool,
}

/// The `git grep` of the search in progress. A new search stops it, because
/// the Viewer searches again at every keystroke.
static RUNNING: Mutex<Option<(u64, Child)>> = Mutex::new(None);

pub fn search(repo: &Repo, id: u64, query: &Query) -> Result<Found, String> {
    let mut command = repo.git();
    command.args(["grep", "--untracked", "-n", "--column", "-I", "-z", "--no-color"]);
    if !query.case {
        command.arg("-i");
    }
    if query.word {
        command.arg("-w");
    }
    command.arg(if query.regex { "-P" } else { "-F" }).arg("-e").arg(&query.query).arg("--");
    let mut child = command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("git: {e}"))?;
    let stdout = child.stdout.take().expect("piped");
    let mut stderr = child.stderr.take().expect("piped");
    if let Some((_, mut previous)) = RUNNING.lock().unwrap().replace((id, child)) {
        let _ = previous.kill();
        let _ = previous.wait();
    }

    let mut found = Found::default();
    let mut reader = BufReader::new(stdout);
    let mut record = Vec::new();
    while found.count < MAX_MATCHES {
        record.clear();
        if reader.read_until(b'\n', &mut record).map_err(|e| e.to_string())? == 0 {
            break;
        }
        // "path NUL line NUL column NUL text"
        let mut fields = record.strip_suffix(b"\n").unwrap_or(&record).splitn(4, |&b| b == 0);
        let (Some(path), Some(line), Some(column), Some(line_text)) = (fields.next(), fields.next(), fields.next(), fields.next()) else {
            continue;
        };
        let (Ok(line), Ok(column)) = (text(line).parse::<u64>(), text(column).parse::<usize>()) else { continue };
        let path = text(path);
        if found.files.last().is_none_or(|f| f.path != path) {
            found.files.push(FileMatches { path, matches: Vec::new() });
        }
        found.files.last_mut().expect("pushed").matches.push(cut_around(line, column, line_text));
        found.count += 1;
    }
    found.truncated = found.count == MAX_MATCHES;

    // Whoever still owns the slot stops its own git. A newer search took it otherwise.
    let own = RUNNING.lock().unwrap().take_if(|(owner, _)| *owner == id);
    let Some((_, mut child)) = own else {
        found.cancelled = true;
        return Ok(found);
    };
    let _ = child.kill();
    let status = child.wait().map_err(|e| e.to_string())?;
    // git grep ends with 1 when nothing matched, and with more on a bad pattern.
    if found.count == 0 && status.code().is_some_and(|code| code > 1) {
        let mut message = String::new();
        let _ = std::io::Read::read_to_string(&mut stderr, &mut message);
        return Err(message.trim().trim_start_matches("fatal: ").to_owned());
    }
    Ok(found)
}

/// `byte_column` is where git found the match, counted in bytes from 1.
fn cut_around(line: u64, byte_column: usize, bytes: &[u8]) -> Match {
    let split = byte_column.saturating_sub(1).min(bytes.len());
    let before: Vec<char> = text(&bytes[..split]).chars().collect();
    let width = |chars: &[char]| chars.iter().map(|c| c.len_utf16()).sum::<usize>();
    let after = text(&bytes[split..]);
    let total = before.len() + after.chars().count();
    let cut = if total > MAX_LINE { before.len().saturating_sub(BEFORE_MATCH) } else { 0 };
    let text: String = before[cut..].iter().copied().chain(after.chars()).take(MAX_LINE).collect();
    Match { line, column: width(&before) + 1, text, at: width(&before[cut..]) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_line_is_kept_whole() {
        let found = cut_around(3, 5, "let needle = 1;".as_bytes());
        assert_eq!((found.column, found.at, found.text.as_str()), (5, 4, "let needle = 1;"));
    }

    #[test]
    fn columns_count_what_the_editor_counts() {
        // "é" is two bytes and one column; "😀" is four bytes and two columns.
        let found = cut_around(1, 8, "é😀 needle".as_bytes());
        assert_eq!((found.column, found.at), (5, 4));
    }

    #[test]
    fn a_long_line_is_cut_around_its_match() {
        let line = format!("{}needle{}", "a".repeat(500), "b".repeat(500));
        let found = cut_around(1, 501, line.as_bytes());
        assert_eq!((found.column, found.at), (501, BEFORE_MATCH));
        assert_eq!(found.text.len(), MAX_LINE);
        assert_eq!(&found.text[BEFORE_MATCH..BEFORE_MATCH + 6], "needle");
    }
}
