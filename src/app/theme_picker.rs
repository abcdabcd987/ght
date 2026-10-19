//! Brightness-scoped preview; catalog indices remain stable for persistence.
use super::App;
use crate::theme::Theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeSection {
    Light,
    Dark,
}
impl ThemeSection {
    pub const ALL: [Self; 2] = [Self::Light, Self::Dark];

    pub fn of(theme: &Theme) -> Self {
        if theme.appearance == "light" {
            Self::Light
        } else {
            Self::Dark
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::Light => 0,
            Self::Dark => 1,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }
}

pub struct ThemePicker {
    pub initial: usize,
    pub selected: usize,
    remembered: [Option<usize>; 2],
    offsets: [usize; 2],
}
impl ThemePicker {
    pub fn new(themes: &[Theme], initial: usize) -> Self {
        let mut remembered = [None; 2];
        remembered[ThemeSection::of(&themes[initial]).index()] = Some(initial);
        Self {
            initial,
            selected: initial,
            remembered,
            offsets: [0; 2],
        }
    }

    pub fn section(&self, themes: &[Theme]) -> ThemeSection {
        ThemeSection::of(&themes[self.selected])
    }

    pub fn indices(&self, themes: &[Theme]) -> Vec<usize> {
        let section = self.section(themes);
        themes
            .iter()
            .enumerate()
            .filter_map(|(i, theme)| (ThemeSection::of(theme) == section).then_some(i))
            .collect()
    }

    pub fn offset(&self, section: ThemeSection) -> usize {
        self.offsets[section.index()]
    }

    pub fn remember_offset(&mut self, section: ThemeSection, offset: usize) {
        self.offsets[section.index()] = offset;
    }

    fn select(&mut self, themes: &[Theme], index: usize) {
        self.selected = index;
        self.remembered[self.section(themes).index()] = Some(index);
    }

    pub fn move_by(&mut self, themes: &[Theme], delta: isize) {
        let indices = self.indices(themes);
        let position = indices.iter().position(|i| *i == self.selected).unwrap();
        let next = (position as isize + delta).rem_euclid(indices.len() as isize) as usize;
        self.select(themes, indices[next]);
    }

    pub fn edge(&mut self, themes: &[Theme], end: bool) {
        let indices = self.indices(themes);
        self.select(themes, indices[if end { indices.len() - 1 } else { 0 }]);
    }

    pub fn switch(&mut self, themes: &[Theme], section: ThemeSection) {
        if let Some(index) = self.remembered[section.index()].or_else(|| {
            themes
                .iter()
                .position(|theme| ThemeSection::of(theme) == section)
        }) {
            self.select(themes, index);
        }
    }
}

impl App {
    /// A row click previews only the currently displayed brightness section.
    pub(crate) fn preview_theme(&mut self, index: usize) {
        if let Some(picker) = &mut self.theme_picker
            && self
                .themes
                .get(index)
                .is_some_and(|t| ThemeSection::of(t) == picker.section(&self.themes))
        {
            picker.select(&self.themes, index);
            self.theme_index = picker.selected;
            self.rebuild_rows();
        }
    }
}
