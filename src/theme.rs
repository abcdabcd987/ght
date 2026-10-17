//! Application-owned UI palettes and cached, painted-surface syntax contrast.
//! UI data: licenses/hunk-MIT.txt; named syntax data is imported by syntax.rs.
use anyhow::{Context, Result};
use ratatui::style::Color;
use serde::Deserialize;
use std::collections::HashMap;

/// UI-owned memoization. Raw syntax spans are never rewritten for a cursor or
/// diff background; only visible terminal spans consult this cache.
#[derive(Default)]
pub struct PaintColors {
    palette: String,
    colors: HashMap<([u8; 3], [u8; 3]), Color>,
}
impl PaintColors {
    pub fn foreground(&mut self, theme: &Theme, foreground: Color, background: Color) -> Color {
        if self.palette != theme.id {
            self.palette = theme.id.clone();
            self.colors.clear();
        }
        if let (Color::Rgb(r, g, b), Color::Rgb(br, bg, bb)) = (foreground, background) {
            *self
                .colors
                .entry(([r, g, b], [br, bg, bb]))
                .or_insert_with(|| theme.readable_syntax([r, g, b], [br, bg, bb]))
        } else {
            foreground
        }
    }
}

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
pub fn blend(background: [u8; 3], foreground: [u8; 3], percent: u16) -> [u8; 3] {
    std::array::from_fn(|i| {
        ((background[i] as u16 * (100 - percent) + foreground[i] as u16 * percent + 50) / 100) as u8
    })
}
impl Theme {
    /// Selection retains the source surface's meaning (neutral, added or removed).
    pub fn cursor(&self, background: [u8; 3]) -> [u8; 3] {
        blend(background, self.fg, 20)
    }
    pub fn separator(&self) -> [u8; 3] {
        blend(self.bg, self.fg, 38)
    }
    pub fn active_panel(&self) -> [u8; 3] {
        blend(self.panel, self.accent, 14)
    }
    /// Colored syntax retains its palette hue unless the *painted* surface
    /// needs correction. Plain UI/source text uses the palette foreground.
    /// 3:1 is a syntax-color floor, not a WCAG normal-text conformance claim.
    pub fn readable_syntax(&self, color: [u8; 3], background: [u8; 3]) -> Color {
        for step in 0..=10 {
            let candidate = blend(color, self.fg, step * 10);
            if contrast(candidate, background) >= 3.0 {
                return rgb(candidate);
            }
        }
        rgb(self.fg)
    }
}
pub fn contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
    fn luminance(color: [u8; 3]) -> f64 {
        color
            .into_iter()
            .zip([0.2126, 0.7152, 0.0722])
            .map(|(v, w)| {
                let v = v as f64 / 255.;
                w * if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            })
            .sum()
    }
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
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
