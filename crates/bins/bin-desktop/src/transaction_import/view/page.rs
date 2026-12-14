//! The Import step's View: `lib-transaction-import`'s step Presenter's [`PageView`], which the
//! generic `ModulePage` hosts in place of the Transactions list while the step is open (ADR-0056).
//! The step's state, open or closed, its keymaps (the open select's while one is open) and every
//! event are the Presenter's; it draws the view model (`super`).
//!
//! What stays here is gpui's: the rows' scroll, which follows the selected row in
//! [`PageView::after`] and starts afresh as the step opens or closes. An open select's window of
//! options is the select element's own (`crate::form::select_field`).

use gpui::{AnyElement, Context, ScrollHandle, Window, prelude::*};
use lib_database::Domain;
use lib_transaction_import::presenter::{ImportEvent, ImportStepPresenter, ImportStepViewModel};
use lib_viper::presenter::Presenter as _;

use crate::shell::view::module_page::{ModulePage, PageCue, PageDraw, PageLayout, PageView};
use crate::shell::view::page_router::page_router;
use crate::shell::view::statusline::PageStatus;
use crate::view::event::ViewEvent;

/// The Import step: its Presenter in the generic page.
pub type ImportPage = ModulePage<ImportStepPresenter>;

/// The step's scroll.
#[derive(Default)]
pub struct ImportWidgets {
    scroll: ScrollHandle,
}

/// What a handle is compared against: whether the step was open, and whether the event moves the
/// selection.
#[derive(Default)]
pub struct ImportBefore {
    open: bool,
    moves: bool,
}

impl PageView for ImportStepPresenter {
    type Setup = ();
    type Widgets = ImportWidgets;
    type Before = ImportBefore;

    /// The step reads the Payees and Categories as it opens, and nothing changes them under it.
    const REPAINTS: &'static [Domain] = &[];

    /// The step keeps the Transactions table's width, which it shows in place of.
    fn layout() -> PageLayout {
        PageLayout {
            min_width: Some(crate::transactions::view::table::min_width()),
            ..PageLayout::default()
        }
    }

    page_router!();

    fn before(&mut self, event: &ImportEvent, _widgets: &ImportWidgets) -> ImportBefore {
        ImportBefore {
            open: self.is_open(),
            moves: matches!(event, ImportEvent::Move(_)),
        }
    }

    /// A step opened or closed starts at the top; an open one keeps its selected row in view.
    fn after(
        &self,
        before: ImportBefore,
        _setup: &Self::Setup,
        widgets: &mut ImportWidgets,
    ) -> Option<ViewEvent> {
        if self.is_open() != before.open {
            *widgets = ImportWidgets::default();
            return None;
        }
        let view = self.view_model().step?;
        if before.moves {
            widgets.scroll.scroll_to_item(view.selected);
        }
        None
    }

    /// A step left open when Transactions was left doesn't come back with it.
    fn cued(cue: PageCue) -> Option<ImportEvent> {
        matches!(cue, PageCue::Arrived(_)).then_some(ImportEvent::Leave)
    }

    fn render(
        view: &ImportStepViewModel,
        page: PageDraw<'_, Self>,
        _window: &mut Window,
        cx: &mut Context<'_, ImportPage>,
    ) -> AnyElement {
        let Some(step) = &view.step else {
            return gpui::Empty.into_any_element();
        };
        super::render(
            step,
            view.continue_chord.clone(),
            &page.widgets.scroll,
            page.clicks,
            cx,
        )
    }

    /// The legend for the keymap in use, and whether rows still need review.
    fn status(view: &ImportStepViewModel) -> PageStatus {
        PageStatus {
            hints: view.hints.clone(),
            right: view
                .step
                .as_ref()
                .map(|step| step.status.clone())
                .unwrap_or_default()
                .into(),
        }
    }

    /// `esc`: closes an open select, else leaves the step for the Transactions list.
    fn escape(view: &ImportStepViewModel) -> Option<ImportEvent> {
        view.step.as_ref().map(|_| ImportEvent::Cancel)
    }
}
