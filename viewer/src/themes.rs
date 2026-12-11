//! The Themes: those `gpui-component` ships, light and dark, and "Terminal
//! Pro", the default. The window remembers the one picked, and the size of the code.

use gpui_kit::component::{Theme, ThemeRegistry};
use gpui_kit::{px, App, SharedString};

#[derive(rust_embed::RustEmbed)]
#[folder = "assets/themes"]
#[include = "*.json"]
struct Files;

pub const DEFAULT: &str = "Terminal Pro";
const CODE_FONT: &str = "JetBrains Mono";

const CODE_SIZES: std::ops::RangeInclusive<f32> = 8.0..=32.0;

fn saved_file() -> std::path::PathBuf {
    crate::home().join("theme")
}

fn code_size_file() -> std::path::PathBuf {
    crate::home().join("code-size")
}

pub fn init(cx: &mut App) {
    let registry = ThemeRegistry::global_mut(cx);
    for name in Files::iter() {
        let file = Files::get(&name).expect("listed by iter");
        if let Err(error) = registry.load_themes_from_str(&String::from_utf8_lossy(&file.data)) {
            eprintln!("whatadiff: the theme file {name} is not valid: {error}");
        }
    }
    let saved = std::fs::read_to_string(saved_file()).unwrap_or_default();
    if !show(saved.trim(), cx) {
        show(DEFAULT, cx);
    }
    if let Some(size) = std::fs::read_to_string(code_size_file()).ok().and_then(|text| text.trim().parse::<f32>().ok()) {
        Theme::update(cx, |theme| theme.mono_font_size = px(size.clamp(*CODE_SIZES.start(), *CODE_SIZES.end())));
    }
}

/// Makes the code bigger or smaller by `steps` pixels, and remembers its size.
pub fn zoom(steps: f32, cx: &mut App) {
    let size = (f32::from(Theme::global(cx).mono_font_size) + steps).clamp(*CODE_SIZES.start(), *CODE_SIZES.end());
    Theme::update(cx, |theme| theme.mono_font_size = px(size));
    let _ = std::fs::create_dir_all(crate::home());
    let _ = std::fs::write(code_size_file(), size.to_string());
    cx.refresh_windows();
}

/// The names of the Themes, in the order the picker lists them.
pub fn names(cx: &App) -> Vec<SharedString> {
    ThemeRegistry::global(cx).sorted_themes().into_iter().map(|config| config.name.clone()).collect()
}

pub fn current(cx: &App) -> SharedString {
    Theme::global(cx).theme_name().clone()
}

/// Shows a Theme without remembering it, as the picker's preview does.
pub fn show(name: &str, cx: &mut App) -> bool {
    let Some(config) = ThemeRegistry::global(cx).themes().get(name).cloned() else { return false };
    Theme::update(cx, |theme| {
        let code_size = theme.mono_font_size;
        theme.apply_config(&config);
        theme.mono_font_family = CODE_FONT.into();
        theme.mono_font_size = code_size;
    });
    true
}

pub fn remember(name: &str) {
    let _ = std::fs::create_dir_all(crate::home());
    let _ = std::fs::write(saved_file(), name);
}
