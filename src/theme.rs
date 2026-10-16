//! Imported RGB palettes, owned by the application. See licenses/hunk-MIT.txt.
use anyhow::{Context, Result};
use ratatui::style::Color;
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
pub struct Theme {
    pub id: String,
    pub appearance: String,
    pub bg: [u8; 3],
    pub fg: [u8; 3],
    pub muted: [u8; 3],
    pub accent: [u8; 3],
    pub selection: [u8; 3],
    pub border: [u8; 3],
    pub panel: [u8; 3],
    pub added: [u8; 3],
    pub removed: [u8; 3],
    pub added_bg: [u8; 3],
    pub removed_bg: [u8; 3],
    pub gap: [u8; 3],
    pub added_emphasis: [u8; 3],
    pub removed_emphasis: [u8; 3],
    pub focus: [u8; 3],
}
pub fn rgb(c: [u8; 3]) -> Color {
    Color::Rgb(c[0], c[1], c[2])
}
pub fn catalog() -> Vec<Theme> {
    serde_json::from_str(include_str!("../assets/hunk-themes.json"))
        .expect("validated bundled themes")
}
pub fn resolve(themes: &[Theme], id: &str) -> Result<usize> {
    let id = match id {
        "graphite" => "github-dark-default",
        "midnight" => "github-dark-dimmed",
        "paper" => "github-light-default",
        "ember" => "dark-plus",
        "zenburn" => "everforest-dark",
        id => id,
    };
    themes
        .iter()
        .position(|t| t.id == id)
        .with_context(|| format!("unknown theme {id}; use --list-themes"))
}
#[cfg(test)]
#[path = "../tests/unit/theme.rs"]
mod tests;
