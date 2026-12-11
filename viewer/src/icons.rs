//! The icon of a file or folder name, from the icon theme Atom Material Icons.
//! `tools/collect-icons.mjs` wrote the theme's mapping as text: a line with the
//! default file, folder and open folder images, then four sections split by
//! form feeds (file names, extensions, folder names, language ids), each a
//! line per key with the key, a tab and the image.

use std::collections::HashMap;
use std::sync::OnceLock;

use gpui_kit::SharedString;

use crate::languages::language_of;

struct Map {
    file: SharedString,
    folder: (SharedString, SharedString),
    names: HashMap<String, SharedString>,
    extensions: HashMap<String, SharedString>,
    folders: HashMap<String, (SharedString, SharedString)>,
    languages: HashMap<String, SharedString>,
}

fn image(path: &str) -> SharedString {
    format!("file-icons/{path}").into()
}

fn map() -> &'static Map {
    static MAP: OnceLock<Map> = OnceLock::new();
    MAP.get_or_init(|| {
        let text = String::from_utf8_lossy(&crate::assets::icon_map()).into_owned();
        let mut parts = text.split('\x0c');
        let defaults: Vec<&str> = parts.next().unwrap_or_default().split('\t').collect();
        let mut section = || -> Vec<Vec<&str>> {
            parts.next().unwrap_or_default().lines().filter(|line| !line.is_empty()).map(|line| line.split('\t').collect()).collect()
        };
        let pairs = |lines: Vec<Vec<&str>>| -> HashMap<String, SharedString> {
            lines.into_iter().filter(|fields| fields.len() == 2).map(|fields| (fields[0].to_owned(), image(fields[1]))).collect()
        };
        let names = pairs(section());
        let extensions = pairs(section());
        let folders = section()
            .into_iter()
            .filter(|fields| fields.len() == 3)
            .map(|fields| (fields[0].to_owned(), (image(fields[1]), image(fields[2]))))
            .collect();
        let languages = pairs(section());
        Map {
            file: image(defaults.first().copied().unwrap_or_default()),
            folder: (image(defaults.get(1).copied().unwrap_or_default()), image(defaults.get(2).copied().unwrap_or_default())),
            names,
            extensions,
            folders,
            languages,
        }
    })
}

/// VS Code's order: the whole name, then each extension from the longest,
/// then the language of the file.
pub fn file_icon(name: &str) -> SharedString {
    let map = map();
    let lower = name.to_lowercase();
    if let Some(found) = map.names.get(&lower) {
        return found.clone();
    }
    for (dot, _) in lower.match_indices('.') {
        if let Some(found) = map.extensions.get(&lower[dot + 1..]) {
            return found.clone();
        }
    }
    map.languages.get(language_of(name)).cloned().unwrap_or_else(|| map.file.clone())
}

pub fn folder_icon(name: &str, open: bool) -> SharedString {
    let map = map();
    let (closed, opened) = map.folders.get(&name.to_lowercase()).unwrap_or(&map.folder);
    if open { opened.clone() } else { closed.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_resolve_to_embedded_images() {
        let rust = file_icon("main.rs");
        assert!(rust.ends_with(".svg"), "{rust}");
        assert!(gpui_kit::AssetSource::load(&crate::assets::Assets, &rust).unwrap().is_some(), "{rust}");
        assert_ne!(file_icon("Cargo.toml"), map().file);
        // As in VS Code, a file of no known kind is plain text.
        assert_eq!(file_icon("no-such-kind.qqq"), file_icon("notes.txt"));
        assert_ne!(folder_icon("src", true), folder_icon("src", false));
    }
}
