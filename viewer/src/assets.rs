//! What the Viewer carries inside its executable: the file icons, the code
//! font and the interface icons of `gpui-kit`.

use std::borrow::Cow;

use gpui_kit::{App, AssetSource, Result, SharedString};

/// The file and folder icons of Atom Material Icons, served as `file-icons/…`.
#[derive(rust_embed::RustEmbed)]
#[folder = "assets/icons"]
#[prefix = "file-icons/"]
#[include = "*.svg"]
#[include = "map.txt"]
struct FileIcons;

#[derive(rust_embed::RustEmbed)]
#[folder = "assets/fonts"]
#[include = "*.ttf"]
struct Fonts;

gpui_kit::assets::icon_assets!(AppIcons, [
    ArrowDown, ArrowUp, CaseSensitive, Check, ChevronDown, ChevronRight, Cloud, Code, Columns2, Container, Database, Eye, Files, FoldVertical, GitBranch,
    Image, List, ListTree, Monitor, Palette, Pencil, RadioTower, Regex, Rows2, Search, SquareTerminal, Tag, Target, TriangleAlert, Unplug, WholeWord, X,
]);

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path.starts_with("file-icons/") {
            return Ok(FileIcons::get(path).map(|file| file.data));
        }
        if let Some(icon) = AppIcons.load(path)? {
            return Ok(Some(icon));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut names: Vec<SharedString> =
            FileIcons::iter().filter(|name| name.starts_with(path)).map(|name| name.to_string().into()).collect();
        names.extend(AppIcons.list(path)?);
        names.extend(gpui_kit::assets::Assets.list(path)?);
        Ok(names)
    }
}

/// The text of the icon theme's mapping, which `icons` searches.
pub fn icon_map() -> Cow<'static, [u8]> {
    FileIcons::get("file-icons/map.txt").expect("map.txt is embedded").data
}

/// Makes JetBrains Mono available to the text system.
pub fn load_fonts(cx: &mut App) {
    let fonts = Fonts::iter().filter_map(|name| Fonts::get(&name)).map(|file| file.data).collect();
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        eprintln!("whatadiff: could not load the code font: {error}");
    }
}
