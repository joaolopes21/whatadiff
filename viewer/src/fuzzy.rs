//! Finds the letters of a query, in order, inside file names and paths, and
//! ranks the files, for Quick Open. Positions count chars.

const MAX_QUERY: usize = 64;
const MAX_TARGET: usize = 512;
const CONSECUTIVE: i32 = 5;

fn letter_score(query: &[char], target: &[char], i: usize, j: usize) -> i32 {
    let mut score = if query[i] == target[j] { 2 } else { 1 };
    if j == 0 {
        return score + 8;
    }
    let before = target[j - 1];
    if before == '/' || before == '\\' {
        score += 5;
    } else if "_-. :'\"".contains(before) {
        score += 4;
    } else if target[j].is_uppercase() && before.is_lowercase() {
        score += 2;
    }
    score
}

pub struct Found {
    pub score: i32,
    pub positions: Vec<usize>,
}

/// Scores `query` against `target`, or nothing when its letters are not all
/// there in order.
pub fn fuzzy(query: &str, target: &str) -> Option<Found> {
    let query: Vec<char> = query.chars().take(MAX_QUERY).collect();
    let target: Vec<char> = target.chars().take(MAX_TARGET).collect();
    let lower = |chars: &[char]| -> Vec<char> { chars.iter().map(|c| c.to_lowercase().next().unwrap_or(*c)).collect() };
    let (query_lower, target_lower) = (lower(&query), lower(&target));
    let (n, m) = (query.len(), target.len());
    if n == 0 {
        return Some(Found { score: 0, positions: Vec::new() });
    }
    let mut from = 0;
    for letter in &query_lower {
        from = target_lower[from..].iter().position(|c| c == letter)? + from + 1;
    }
    // scores[i][j] is the best score with letter i of the query found at j.
    let mut scores = vec![-1i32; n * m];
    let mut came_from = vec![0usize; n * m];
    for i in 0..n {
        let (mut best, mut best_at) = (-1, 0);
        for j in i..m {
            let cell = i * m + j;
            // The best place for the letter before this one, anywhere to the left.
            if i > 0 && j > 1 && scores[cell - m - 2] > best {
                best = scores[cell - m - 2];
                best_at = j - 2;
            }
            if query_lower[i] != target_lower[j] {
                continue;
            }
            let (previous, from) = if i == 0 {
                (0, 0)
            } else {
                let beside = if j > 0 { scores[cell - m - 1] } else { -1 };
                if beside != -1 && beside + CONSECUTIVE >= best {
                    (beside + CONSECUTIVE, j - 1)
                } else if best != -1 {
                    (best, best_at)
                } else {
                    continue;
                }
            };
            scores[cell] = previous + letter_score(&query, &target, i, j);
            came_from[cell] = from;
        }
    }
    let end = (n - 1..m).filter(|&j| scores[(n - 1) * m + j] >= 0).max_by_key(|&j| (scores[(n - 1) * m + j], std::cmp::Reverse(j)))?;
    let mut positions = vec![0; n];
    let mut j = end;
    for i in (0..n).rev() {
        positions[i] = j;
        j = came_from[i * m + j];
    }
    Some(Found { score: scores[(n - 1) * m + end], positions })
}

pub struct Ranked {
    pub path: String,
    score: i32,
    /// Where the letters were found in the file name and in its folder.
    pub name: Vec<usize>,
    pub dir: Vec<usize>,
}

/// Ranks file paths for a query. A match inside the file name beats a match
/// spread over the path, as in VS Code.
pub fn rank_files<'a>(query: &str, paths: impl Iterator<Item = &'a str>, limit: usize) -> Vec<Ranked> {
    let wants_path = query.contains('/');
    let lower = query.to_lowercase();
    let mut found = Vec::new();
    for path in paths {
        let slash = path.rfind('/');
        let name = slash.map_or(path, |s| &path[s + 1..]);
        if !wants_path {
            if let Some(in_name) = fuzzy(query, name) {
                let name_lower = name.to_lowercase();
                let stem = name_lower.rsplit_once('.').map_or(name_lower.as_str(), |(stem, _)| stem);
                // The whole name, with or without its extension, comes first. Then a name that starts with the query.
                let bonus = if name_lower == lower || stem == lower {
                    3 << 16
                } else if name_lower.starts_with(&lower) {
                    2 << 16
                } else {
                    1 << 16
                };
                found.push(Ranked { path: path.to_owned(), score: in_name.score + bonus, name: in_name.positions, dir: Vec::new() });
                continue;
            }
        }
        let Some(in_path) = fuzzy(query, path) else { continue };
        let slash_chars = slash.map(|s| path[..s].chars().count());
        let (dir, name) = match slash_chars {
            Some(s) => (
                in_path.positions.iter().copied().filter(|&p| p < s).collect(),
                in_path.positions.iter().copied().filter(|&p| p > s).map(|p| p - s - 1).collect(),
            ),
            None => (Vec::new(), in_path.positions),
        };
        found.push(Ranked { path: path.to_owned(), score: in_path.score, name, dir });
    }
    found.sort_by(|a, b| b.score.cmp(&a.score).then(a.path.len().cmp(&b.path.len())).then(a.path.cmp(&b.path)));
    found.truncate(limit);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_must_come_in_order() {
        assert!(fuzzy("mnrs", "main.rs").is_some());
        assert!(fuzzy("srm", "main.rs").is_none());
        assert_eq!(fuzzy("main", "src/main.rs").unwrap().positions, [4, 5, 6, 7]);
    }

    #[test]
    fn a_word_start_beats_a_letter_inside_a_word() {
        let start = fuzzy("r", "a/rust").unwrap().score;
        let inside = fuzzy("r", "a/brust").unwrap().score;
        assert!(start > inside);
    }

    #[test]
    fn the_whole_name_ranks_first() {
        let paths = ["src/mainframe.rs", "docs/main.md", "src/main.rs", "lib/remain.rs"];
        let ranked = rank_files("main.rs", paths.into_iter(), 10);
        assert_eq!(ranked[0].path, "src/main.rs");
        let ranked = rank_files("main", paths.into_iter(), 10);
        let first_two: Vec<&str> = ranked[..2].iter().map(|r| r.path.as_str()).collect();
        assert_eq!(first_two, ["src/main.rs", "docs/main.md"]);
    }

    #[test]
    fn a_query_with_a_slash_matches_the_path() {
        let ranked = rank_files("src/ma", ["src/main.rs", "docs/main.md"].into_iter(), 10);
        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0].path, "src/main.rs");
        assert_eq!(ranked[0].dir, [0, 1, 2]);
        assert_eq!(ranked[0].name, [0, 1]);
    }
}
