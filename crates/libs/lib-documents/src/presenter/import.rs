//! The Import files Dialog: one typed path per line. Each path that can become a Document lands
//! in the Inbox; when none can, the Dialog stays open and says why each failed, until the paths
//! change.

use lib_toast::{Notice, ToastKind};
use lib_viper::dialog::{DialogInput, DialogKeys, DialogRouter};
use lib_viper::keymap::{BACK, SUBMIT};
use lib_viper::presenter::{DialogPresenter, Presenter};
use lib_viper::text_field::{TextEdit, TextField};
use lib_viper::view::{DialogFrame, Hint, TextFieldView, count};

use super::DialogPorts;
use crate::interactor::ImportDocuments;
use crate::protocols::DocumentsOutcome;
use crate::{ImportOutcome, Source, msg};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportEvent {
    /// A Dialog keymap command or a typed key: `select` (`Enter`) types a new line, `submit`
    /// imports, a typed character or a text edit edits the paths, and `Tab` has nowhere to go.
    Input(DialogInput),
    /// `Enter`: a new line at the caret, unless the caret's line is blank already, so no path is
    /// followed by two.
    Newline,
    Confirm,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportViewModel {
    pub frame: DialogFrame,
    /// The multi-line box, a path a line, always focused.
    pub paths: TextFieldView,
    /// Why each path of the last attempt, which imported none, failed.
    pub notes: Vec<String>,
    pub note: String,
    /// The status line's hints while the Dialog is open.
    pub hints: Vec<Hint>,
}

pub struct ImportPresenter {
    /// The Dialog keymap's chords, which its hints show.
    keys: DialogKeys,
    ports: DialogPorts,
    paths: TextField,
    notes: Vec<String>,
}

impl ImportPresenter {
    /// The Dialog with no paths typed. `keys` are the Dialog keymap's chords, which its hints show.
    pub fn new(ports: DialogPorts, keys: DialogKeys) -> Self {
        Self {
            keys,
            ports,
            paths: TextField::multi_line(""),
            notes: Vec::new(),
        }
    }

    /// The status line's hints, their chords the Dialog keys': `Enter` types a new line, so `submit` imports.
    fn hints(&self) -> Vec<Hint> {
        let key = |command| self.keys.chord(command).to_string();
        vec![
            Hint::new(key(BACK), msg::documents_dialog_hint_cancel()),
            Hint::new(key(SUBMIT), msg::documents_dialog_hint_confirm()),
        ]
    }

    /// The non-blank typed lines.
    fn lines(&self) -> Vec<String> {
        self.paths
            .text()
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect()
    }

    /// Whether the line the caret is on holds nothing, as an empty box's one line does.
    fn caret_line_is_blank(&self) -> bool {
        let text = self.paths.text();
        let caret = self.paths.view(String::new(), String::new(), true).caret;
        let start = text[..caret].rfind('\n').map_or(0, |at| at + 1);
        let end = text[caret..].find('\n').map_or(text.len(), |at| caret + at);
        text[start..end].trim().is_empty()
    }

    fn confirm(&mut self, router: &mut dyn DialogRouter<DocumentsOutcome>) {
        let typed = self.lines();
        if typed.is_empty() {
            return;
        }
        let outcomes = ImportDocuments {
            typed,
            today: self.ports.today,
            source: Source::Import,
        }
        .run(&*self.ports.files, &mut *self.ports.documents.borrow_mut());
        let imported = outcomes
            .iter()
            .filter(|outcome| matches!(outcome, ImportOutcome::Imported(_)))
            .count();
        let notes = import_notes(&outcomes);
        if imported == 0 {
            self.notes = notes;
            return;
        }
        let toast = if notes.is_empty() {
            msg::documents_toast_imported(count(imported))
        } else {
            msg::documents_toast_import_partial(&imported.to_string(), &notes.len().to_string())
        };
        router.notify(Notice::Toast(ToastKind::Success, toast));
        router.close(Some(DocumentsOutcome::Imported));
    }
}

/// Why each line of an import that didn't land didn't.
fn import_notes(outcomes: &[ImportOutcome]) -> Vec<String> {
    outcomes
        .iter()
        .filter_map(|outcome| match outcome {
            ImportOutcome::Imported(_) => None,
            ImportOutcome::NotFound(path) => Some(msg::documents_dialog_error_path_missing(path)),
            ImportOutcome::Unsupported(path) => Some(format!(
                "{path}: {}",
                msg::documents_dialog_error_unsupported()
            )),
            ImportOutcome::Already(title) => Some(msg::documents_dialog_error_already(title)),
        })
        .collect()
}

impl Presenter for ImportPresenter {
    type Event = ImportEvent;
    type ViewModel = ImportViewModel;
    type Router<'r> = dyn DialogRouter<DocumentsOutcome> + 'r;

    fn handle(&mut self, event: ImportEvent, router: &mut Self::Router<'_>) {
        match event {
            ImportEvent::Input(input) => match input {
                DialogInput::Select => self.handle(ImportEvent::Newline, router),
                DialogInput::Submit => self.confirm(router),
                // A typed control character, `\n` included, is no path's: only `Enter` breaks
                // a line, through `Newline`'s rule.
                DialogInput::Text(TextEdit::Insert(ch)) if ch.is_control() => {}
                input => {
                    if let DialogInput::Text(edit) = input {
                        let before = self.paths.text().to_owned();
                        self.paths.edit(edit);
                        if self.paths.text() != before {
                            self.notes.clear();
                        }
                    }
                }
            },
            ImportEvent::Newline => {
                if !self.caret_line_is_blank() {
                    self.paths.edit(TextEdit::Insert('\n'));
                }
            }
            ImportEvent::Confirm => self.confirm(router),
            ImportEvent::Cancel => router.close(None),
        }
    }

    fn view_model(&self) -> ImportViewModel {
        ImportViewModel {
            hints: self.hints(),
            frame: DialogFrame {
                title: msg::documents_dialog_import_title(),
                submit: msg::documents_dialog_import_submit(),
                can_confirm: !self.lines().is_empty(),
                destructive: false,
                hints: Vec::new(),
            },
            paths: self.paths_view(),
            notes: self.notes.clone(),
            note: msg::documents_dialog_import_note(),
        }
    }
}

impl DialogPresenter for ImportPresenter {
    type Outcome = DocumentsOutcome;

    fn input_event(input: DialogInput) -> ImportEvent {
        ImportEvent::Input(input)
    }

    fn confirm_event() -> ImportEvent {
        ImportEvent::Confirm
    }

    fn cancel_event() -> ImportEvent {
        ImportEvent::Cancel
    }

    fn can_confirm(&self) -> bool {
        !self.lines().is_empty()
    }

    /// The paths, the Dialog's only field and always focused.
    fn text_field(&self) -> Option<TextFieldView> {
        Some(self.paths_view())
    }
}

impl ImportPresenter {
    fn paths_view(&self) -> TextFieldView {
        self.paths.view(
            msg::documents_dialog_field_paths(),
            msg::documents_dialog_field_paths_placeholder(),
            true,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::dialog_ports;
    use super::*;
    use crate::fake::{DocumentsCall, InMemoryFiles, RecordingDocumentsRouter};
    use lib_viper::text_field::TextEdit;

    fn import() -> (ImportPresenter, DialogPorts, RecordingDocumentsRouter) {
        let ports = dialog_ports(
            InMemoryFiles::default()
                .with("/tmp/a.pdf", 10)
                .with("/tmp/b.png", 10),
        );
        (
            ImportPresenter::new(ports.clone(), DialogKeys::default()),
            ports,
            RecordingDocumentsRouter::default(),
        )
    }

    /// Types `text` over the paths as a person does: select all, then a character at a time, `Enter`
    /// for each line break.
    fn type_paths(
        presenter: &mut ImportPresenter,
        router: &mut RecordingDocumentsRouter,
        text: &str,
    ) {
        presenter.handle(
            ImportEvent::Input(DialogInput::Text(TextEdit::SelectAll)),
            router,
        );
        for (at, line) in text.split('\n').enumerate() {
            if at > 0 {
                presenter.handle(ImportEvent::Newline, router);
            }
            for edit in lib_viper::typed(line) {
                presenter.handle(ImportEvent::Input(DialogInput::Text(edit)), router);
            }
        }
    }

    #[test]
    fn enter_types_a_new_line_and_only_typed_paths_can_confirm() {
        let (mut presenter, _, mut router) = import();
        assert!(!presenter.view_model().frame.can_confirm);
        presenter.handle(ImportEvent::Newline, &mut router);
        assert_eq!(presenter.view_model().paths.text, "", "no line to end yet");

        type_paths(&mut presenter, &mut router, "/tmp/a.pdf");
        presenter.handle(ImportEvent::Newline, &mut router);
        presenter.handle(ImportEvent::Newline, &mut router);
        assert_eq!(presenter.view_model().paths.text, "/tmp/a.pdf\n");
        assert!(presenter.view_model().frame.can_confirm);
    }

    #[test]
    fn its_text_field_is_the_paths_as_typed() {
        let (mut presenter, _, mut router) = import();
        let field = presenter.text_field().expect("the paths are focused");
        assert_eq!(field.label, "File paths, one per line");
        assert!(field.focused && field.multi_line);
        type_paths(&mut presenter, &mut router, "/tmp/a.pdf");
        assert_eq!(
            presenter.text_field().map(|field| field.text).as_deref(),
            Some("/tmp/a.pdf")
        );
    }

    #[test]
    fn an_import_that_takes_nothing_stays_open_and_says_why_each_failed() {
        let (mut presenter, ports, mut router) = import();
        let before = ports.documents.borrow().documents();
        type_paths(
            &mut presenter,
            &mut router,
            "/tmp/missing.pdf\n/tmp/notes.txt",
        );

        presenter.handle(ImportEvent::Confirm, &mut router);

        assert!(router.take().is_empty(), "the Dialog stays open");
        assert_eq!(
            presenter.view_model().notes,
            [
                "There is no file at /tmp/missing.pdf.",
                "/tmp/notes.txt: Only PDF, JPG and PNG files can be Documents.",
            ]
        );
        assert_eq!(ports.documents.borrow().documents(), before);

        type_paths(&mut presenter, &mut router, "/tmp/a.pdf");
        assert!(
            presenter.view_model().notes.is_empty(),
            "a change clears them"
        );
    }

    #[test]
    fn an_import_lands_in_the_inbox_and_counts_what_it_left() {
        let (mut presenter, ports, mut router) = import();
        let before = crate::inbox_count(&ports.documents.borrow().documents());
        type_paths(
            &mut presenter,
            &mut router,
            "/tmp/a.pdf\n/tmp/b.png\n/tmp/missing.pdf",
        );

        presenter.handle(ImportEvent::Confirm, &mut router);

        assert_eq!(
            crate::inbox_count(&ports.documents.borrow().documents()),
            before + 2
        );
        assert_eq!(
            router.take(),
            [
                DocumentsCall::Notice(Notice::Toast(
                    ToastKind::Success,
                    "2 imported, 1 not imported.".to_string()
                )),
                DocumentsCall::CloseDialog(Some(DocumentsOutcome::Imported)),
            ]
        );
    }

    #[test]
    fn a_pasted_list_of_paths_keeps_its_lines() {
        let (mut presenter, _, mut router) = import();
        presenter.handle(
            ImportEvent::Input(DialogInput::Text(TextEdit::Paste(
                "/tmp/a.pdf\r\n/tmp/b.png\n".to_string(),
            ))),
            &mut router,
        );

        let paths = presenter.view_model().paths;
        assert_eq!(paths.text, "/tmp/a.pdf\n/tmp/b.png\n");
        assert!(paths.multi_line);
        assert_eq!(paths.caret, paths.text.len());
        assert!(presenter.view_model().frame.can_confirm);
    }

    #[test]
    fn up_and_down_move_through_the_paths_keeping_the_column() {
        let (mut presenter, _, mut router) = import();
        let edit =
            |presenter: &mut ImportPresenter, router: &mut RecordingDocumentsRouter, edit| {
                presenter.handle(ImportEvent::Input(DialogInput::Text(edit)), router);
            };
        type_paths(&mut presenter, &mut router, "/tmp/a.pdf\n/b\n/tmp/c.pdf");
        edit(
            &mut presenter,
            &mut router,
            TextEdit::LineStart { extend: false },
        );
        for _ in 0..6 {
            edit(
                &mut presenter,
                &mut router,
                TextEdit::Right { extend: false },
            );
        }
        assert_eq!(presenter.view_model().paths.caret, 20, "/tmp/c|.pdf");

        edit(
            &mut presenter,
            &mut router,
            TextEdit::LineUp { extend: false },
        );
        assert_eq!(
            presenter.view_model().paths.caret,
            13,
            "the short line's end"
        );
        edit(
            &mut presenter,
            &mut router,
            TextEdit::LineUp { extend: false },
        );
        assert_eq!(
            presenter.view_model().paths.caret,
            6,
            "/tmp/a|.pdf, the column kept"
        );
        edit(
            &mut presenter,
            &mut router,
            TextEdit::LineUp { extend: false },
        );
        assert_eq!(
            presenter.view_model().paths.caret,
            0,
            "up from the first line"
        );

        edit(
            &mut presenter,
            &mut router,
            TextEdit::LineDown { extend: true },
        );
        let paths = presenter.view_model().paths;
        assert_eq!(
            paths.selection(),
            Some(0..13),
            "shift extends, the column still kept"
        );
    }

    #[test]
    fn enter_adds_a_line_at_the_caret_unless_its_line_is_blank() {
        let (mut presenter, _, mut router) = import();
        type_paths(&mut presenter, &mut router, "/tmp/a.pdf/tmp/b.png");
        for _ in 0.."/tmp/b.png".len() {
            presenter.handle(
                ImportEvent::Input(DialogInput::Text(TextEdit::Left { extend: false })),
                &mut router,
            );
        }
        presenter.handle(ImportEvent::Input(DialogInput::Select), &mut router);
        let paths = presenter.view_model().paths;
        assert_eq!(paths.text, "/tmp/a.pdf\n/tmp/b.png");
        assert_eq!(paths.caret, 11, "the caret on the new line");

        presenter.handle(
            ImportEvent::Input(DialogInput::Text(TextEdit::TextEnd { extend: false })),
            &mut router,
        );
        presenter.handle(ImportEvent::Input(DialogInput::Select), &mut router);
        presenter.handle(ImportEvent::Input(DialogInput::Select), &mut router);
        assert_eq!(
            presenter.view_model().paths.text,
            "/tmp/a.pdf\n/tmp/b.png\n",
            "a blank last line takes no other"
        );
        assert!(router.take().is_empty(), "Enter never imports");
    }

    fn type_into(
        presenter: &mut ImportPresenter,
        router: &mut RecordingDocumentsRouter,
        text: &str,
    ) {
        for ch in text.chars() {
            presenter.handle(
                ImportEvent::Input(DialogInput::Text(TextEdit::Insert(ch))),
                router,
            );
        }
    }

    #[test]
    fn typing_builds_the_paths_select_adds_a_line_and_control_characters_are_ignored() {
        let (mut presenter, _, mut router) = import();
        type_into(&mut presenter, &mut router, "/tmp/a.pdf");
        presenter.handle(
            ImportEvent::Input(DialogInput::Text(TextEdit::Insert('\n'))),
            &mut router,
        );
        presenter.handle(ImportEvent::Input(DialogInput::Select), &mut router);
        type_into(&mut presenter, &mut router, "/tmp/b.pngx");
        presenter.handle(
            ImportEvent::Input(DialogInput::Text(TextEdit::Backspace)),
            &mut router,
        );
        presenter.handle(ImportEvent::Input(DialogInput::NextField), &mut router);

        assert_eq!(presenter.view_model().paths.text, "/tmp/a.pdf\n/tmp/b.png");
        assert!(
            router.take().is_empty(),
            "select types a line, it never imports"
        );
    }

    #[test]
    fn submit_imports_the_typed_paths_and_closes() {
        let (mut presenter, _, mut router) = import();
        presenter.handle(ImportEvent::Input(DialogInput::Submit), &mut router);
        assert!(router.take().is_empty(), "nothing typed");

        type_into(&mut presenter, &mut router, "/tmp/a.pdf");
        presenter.handle(ImportEvent::Input(DialogInput::Submit), &mut router);

        let calls = router.take();
        assert!(
            calls.contains(&DocumentsCall::CloseDialog(Some(
                DocumentsOutcome::Imported
            ))),
            "{calls:?}"
        );
    }
}
