//! A movable reading projection. Background Git uses the same document builder.
use crate::{
    document::{self, DocRow},
    domain::PullRequest,
    preferences::Preferences,
    syntax::Syntax,
    theme::Theme,
};

pub struct ViewSpec {
    pub generation: u64,
    pub selected: usize,
    pub prefs: Preferences,
    /// Available content width, before the prose reading-measure cap.
    pub width: usize,
    pub theme: Theme,
    pub folded: std::collections::BTreeSet<String>,
}
pub struct PreparedView {
    pub generation: u64,
    pub rows: Vec<DocRow>,
    pub syntax: Syntax,
    pub source_width: usize,
    pub band_width: usize,
}
impl PreparedView {
    pub fn build(pr: &PullRequest, spec: ViewSpec) -> Self {
        let mut syntax = Syntax::default();
        let rows = document::build_folded(
            pr,
            spec.selected,
            &spec.prefs,
            spec.width,
            &spec.theme,
            &mut syntax,
            &spec.folded,
        );
        let (source_width, band_width) = widths(&rows, spec.prefs.layout);
        Self {
            generation: spec.generation,
            rows,
            syntax,
            source_width,
            band_width,
        }
    }
}
pub fn widths(rows: &[DocRow], layout: crate::preferences::DiffLayout) -> (usize, usize) {
    let mut source = 0;
    let mut band = 0;
    for row in rows {
        let width = row.width(layout);
        // Both source cells and right-only comments use a column-sized window.
        // This is a display extent, not a source/publication classification.
        if row.left.is_some() || row.right.is_some() || row.is_split_right(layout) {
            source = source.max(width);
        } else {
            band = band.max(width);
        }
    }
    (source, band)
}
