//! What the integration tests read back of the command palette, kept apart from `shell.rs` so
//! the snapshot shape and its accessor sit together.

use lib_shell::{PaletteRow, Unavailable};

use crate::shell::router::Root;

/// What a test can see of an open command palette.
#[doc(hidden)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteSnapshot {
    pub input: String,
    /// The input's caret, a byte offset into it.
    pub input_caret: usize,
    /// The input's selected range, `None` with nothing selected.
    pub input_selection: Option<std::ops::Range<usize>>,
    pub matches: Vec<&'static str>,
    /// Each match's key column, as drawn (`—` while unbound).
    pub keys: Vec<String>,
    pub selected: Option<&'static str>,
    /// The row the pointer rests on, `None` while it rests on none; the bar's description and the
    /// row's shade both follow it.
    pub hovered: Option<&'static str>,
    /// Each match's signature in full, its name then its Arguments' placeholders.
    pub signatures: Vec<String>,
    /// The resolved Argument, while the input names a Command taking any.
    pub argument: Option<String>,
    /// Each match's reason it can't run now, `None` while it can.
    pub unavailable: Vec<Option<Unavailable>>,
    /// How many Commands are below the rows in view.
    pub more_below: usize,
    /// Whether the scroll bar's thumb is drawn: only while the rows overflow.
    pub thumb: bool,
    /// What the description bar reads: the hovered row's description, else the selected row's.
    pub description: Option<String>,
}

/// What an open palette draws at the window's width: each match in view's signature as drawn,
/// its `:` first and cut with `…` where wider than the name column, and the status line.
#[doc(hidden)]
#[derive(Debug, Clone, PartialEq)]
pub struct PaletteDrawnSnapshot {
    /// The name column's width in pixels.
    pub name_column: f32,
    pub signatures: Vec<String>,
    /// What the status line shows in place of the keys, `None` while it shows the keys.
    pub status: Option<String>,
    pub hints: String,
    /// What the description bar reads, `None` while it is blank.
    pub description: Option<String>,
    /// The drawn signature of the visible entry row the Client shades for the hover, `None` while
    /// it shades none: the row the pointer rests on, unless that row is selected (it keeps its own
    /// shade). Read from the rows drawn, so a test sees the shade a user sees.
    pub hovered: Option<String>,
}

impl Root {
    /// The command palette's state for a test: `None` while it is closed.
    #[doc(hidden)]
    pub fn palette_snapshot(&self) -> Option<PaletteSnapshot> {
        // Every match, in view or not, so a test can find a Command scrolled out of view.
        let model = self.presenter.palette_every_row()?;
        let description = model.description().map(str::to_owned);
        let entries: Vec<_> = model
            .rows
            .into_iter()
            .filter_map(|row| match row {
                PaletteRow::Entry(entry) => Some(entry),
                PaletteRow::Header(_) => None,
            })
            .collect();
        Some(PaletteSnapshot {
            input_caret: model.input.caret,
            input_selection: model.input.selection(),
            input: model.input.text,
            matches: entries.iter().map(|entry| entry.name).collect(),
            keys: entries.iter().map(|entry| entry.key.clone()).collect(),
            selected: entries
                .iter()
                .find(|entry| entry.selected)
                .map(|entry| entry.name),
            hovered: entries
                .iter()
                .find(|entry| entry.hovered)
                .map(|entry| entry.name),
            signatures: entries
                .iter()
                .map(|entry| entry.signature.clone())
                .collect(),
            unavailable: entries.iter().map(|entry| entry.unavailable).collect(),
            more_below: model.more_below,
            thumb: model.thumb.is_some(),
            argument: model.argument,
            description,
        })
    }

    /// The palette as `window` draws it: `None` while it is closed.
    #[doc(hidden)]
    pub fn palette_drawn_snapshot(&self, window: &gpui::Window) -> Option<PaletteDrawnSnapshot> {
        use crate::shell::view::palette::{footer, layout};
        let model = self.presenter.palette()?;
        let layout = layout(&model, window.viewport_size().width, window);
        let footer = footer(&model, &layout);
        let hovered = model
            .visible_rows()
            .iter()
            .zip(&layout.signatures)
            .find_map(|(row, drawn)| match row {
                PaletteRow::Entry(entry) if entry.shaded() => {
                    drawn.as_ref().map(|drawn| drawn.text.clone())
                }
                _ => None,
            });
        Some(PaletteDrawnSnapshot {
            name_column: f32::from(layout.name_column),
            signatures: layout
                .signatures
                .into_iter()
                .flatten()
                .map(|drawn| drawn.text)
                .collect(),
            status: footer.status,
            hints: footer.hints,
            description: model.description().map(str::to_string),
            hovered,
        })
    }
}
