//! Keystroke dispatch of `Root`: the steps of the one key route (`crate::input::route_key`) over
//! the Shell's state, and the handlers they reach. An `impl Root` block for the concern.

use std::time::Duration;

use gpui::{App, ClipboardItem, Context, KeyDownEvent, Keystroke};
use lib_shell::{
    ClientCommand, DialogCommand, ExplorerOutcome, ShellCommand, ShellInput, ShellKey, Unavailable,
};
use lib_toast::ToastKind;
use lib_viper::keymap::Palette;
use lib_viper::text_field::TextEdit;
use lib_viper::view::{SecretView, TextFieldView};

use super::Root;
use crate::input::{self, KeyRoute, Offered};
use crate::navigation::active_view::ActiveView;
use crate::navigation::chord::{chord, dialog_chord};
use crate::navigation::command;
use crate::shell::view::dialog_entity::DialogHandle;
use crate::shell::view::page_handle::{PageHandle, PageKey};
use crate::{
    navigation::nav::{FocusZone, InputMode},
    shell::view::dialog_entity::DialogKey,
    shell::view::window_size::WindowSize,
};
use lib_shell::NavInput;

/// The handoff's own "Jumps" timeout: a `g` with no completing key within this window is
/// abandoned rather than left waiting indefinitely.
pub const PENDING_G_TIMEOUT: Duration = Duration::from_millis(1000);

impl Root {
    /// The status line's own COMMAND-mode echo (`crate::shell::view::statusline::StatusLine`'s
    /// `command_echo`): the palette's live input while it's open, or -- once `:open` or `:new` has
    /// been confirmed and the palette has closed in its favour -- the file explorer's frozen
    /// `"open"`, `"new"` or `"data"` echo, each read from its Presenter and paired with its own
    /// hint text under the key `back` is bound to now: "esc closes ...", or the folder picker's
    /// keys, naming the folder its Use picks (DESKTOP-187).
    /// `palette` is this frame's palette view model, built once by the caller.
    pub(super) fn command_echo(
        &self,
        palette: Option<&lib_shell::PaletteViewModel>,
    ) -> Option<(String, String)> {
        if let Some(palette) = palette {
            Some((
                palette.input.text.clone(),
                crate::msg::desktop_status_close_command_window(&palette.keys.close),
            ))
        } else if let Some(explorer) = self.presenter.explorer() {
            let hint = match explorer.mode {
                lib_shell::ExplorerMode::PickFolder => crate::msg::desktop_status_pick_folder(
                    &lib_shell::explorer::display_name(&explorer.folder),
                    &explorer.close_key,
                ),
                lib_shell::ExplorerMode::Open | lib_shell::ExplorerMode::New => {
                    crate::msg::desktop_status_close_file_explorer(&explorer.close_key)
                }
            };
            Some((explorer.mode.command().to_string(), hint))
        } else {
            None
        }
    }

    /// Offers a keystroke to each step of the key route in turn (`crate::input`). Returns `false`
    /// for a keystroke that changed nothing (nothing to redraw). Every key first clears the status
    /// message, before any step handles it, so a message the key sets answers it alone.
    pub(super) fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        window_size: WindowSize,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        let keystroke = &event.keystroke;
        crate::form::caret::hold(cx);
        let cleared = self.presenter.keypress();
        // The top bar's History list is a mouse affordance; Esc closes it and nothing else.
        if self.state.undo_menu_open && keystroke.key == "escape" {
            self.close_undo_menu();
            return true;
        }
        let redraw = input::route_key(&mut Keys {
            shell: self,
            keystroke,
            window_size,
            fallback: None,
            cx,
        });
        redraw || cleared
    }

    /// `Esc` in a mode, once the View has kept nothing open: closes the palette, the file explorer
    /// and any Dialog without applying it, and leaves the mode.
    fn close_popups_and_exit_mode(&mut self) {
        self.presenter.close_palette();
        self.presenter.close_explorer();
        // The README's own Dialog lifecycle table: "`esc` closes any dialog without saving" --
        // discards whatever was typed, same as Cancel.
        self.close_dialog();
        self.navigate(NavInput::ExitMode);
    }

    /// Starts the timer that ends a waiting prefix with [`ShellInput::PrefixExpired`]. The
    /// executor's timer, not `Timer::after`, so headless tests can advance it.
    fn start_prefix_timer(&mut self, cx: &mut Context<'_, Self>) {
        self.prefix_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PENDING_G_TIMEOUT).await;
            // `Err` only once the window, and with it the Shell, has gone.
            this.update(cx, |shell, cx| {
                shell.prefix_timer = None;
                shell.send_shell(ShellInput::PrefixExpired, cx);
            })
            .ok();
        }));
    }

    /// The title of the "not yet built" Dialog `chord` opens on the active page, `None` while the
    /// page's binding for it runs a Command the Desktop has built (or it has none): its binding's
    /// mark, else the same `command::unavailable` as the palette's entries.
    /// A listed binding reads the palette's entry for its effect (`ShellPresenter::listed_not_yet_built`). The Dialog is titled with the
    /// Command's palette name, or the key itself for a binding the palette doesn't list. It reads
    /// only the active page's keys, since it runs on every module key; on Settings that is the open
    /// page's, as the Settings View's own keys hold every page's.
    fn module_key_not_yet_built(&self, chord: &str, cx: &App) -> Option<String> {
        let view = self.active_view(cx);
        let settings = self.settings.read(cx);
        let page: &dyn PageHandle = match view {
            ActiveView::Settings(section) => settings.pages().get(section)?,
            _ => self.active_page(cx)?,
        };
        let binding = page
            .keys(cx)
            .into_iter()
            .find(|binding| binding.chord == chord)?;
        let effect = ClientCommand::Module {
            page: view,
            command: binding.command,
        }
        .palette_effect();
        // The palette's entry is the one answer; a binding it doesn't list reads its own mark,
        // else the structural answer.
        let listed = self.presenter.listed_not_yet_built(&effect);
        let not_yet_built = listed.is_some()
            || (matches!(binding.palette, Palette::Hidden)
                && (binding.not_yet_built
                    || command::unavailable(&effect, self.ledger_open())
                        == Some(Unavailable::NotYetBuilt)));
        not_yet_built.then(|| match binding.palette {
            Palette::Listed { name, .. } => listed.unwrap_or(name).to_string(),
            Palette::Hidden => binding.chord,
        })
    }

    /// Whether the View zone has keyboard focus in `Normal` mode, so the focused View reads keys.
    fn view_has_keys(&self) -> bool {
        self.nav().focus() == FocusZone::View && self.nav().mode() == InputMode::Normal
    }

    /// A key while the palette is open that its input left (the key route's text field step), as
    /// one input: its Presenter resolves the key through the Dialog keymap and its own
    /// `history_back`, running the Command it closes on through the root Router, and a key
    /// neither binds types into the input. The palette takes every key, so a key it gives no
    /// meaning to goes no further.
    fn handle_palette_key(
        &mut self,
        keystroke: &Keystroke,
        window_size: WindowSize,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        let chord = chord(keystroke).unwrap_or_default();
        let typed = typed_char(keystroke);
        self.send_with_router(window_size, cx, |presenter, router| {
            presenter.palette_key(&chord, router)
                || typed.is_some_and(|ch| presenter.text_edit(TextEdit::Insert(ch), router))
        })
    }

    /// The focused text field a key is offered to first, with the host its edits go to: an open
    /// Dialog's focused field, otherwise the open palette's input or the `:new` explorer's File
    /// name, otherwise the field the page's own mode edits. `None` when the host that would read
    /// the key has no field focused, so the key goes on to that host as it would with none.
    fn focused_text_field<'a>(&'a self, cx: &App) -> Option<(TextHost<'a>, TextFieldView)> {
        if let Some(dialog) = self.hosted_dialog() {
            let field = dialog.text_field(cx)?;
            return Some((TextHost::Dialog(dialog.clone()), field));
        }
        if self.nav().mode() == InputMode::Normal {
            return None;
        }
        if self.presenter.palette_open() || self.presenter.explorer_open() {
            return Some((TextHost::Shell, self.presenter.text_field()?));
        }
        if !self.view_owns_mode() {
            return None;
        }
        let page = self.active_page(cx)?;
        Some((TextHost::Page(page), page.text_field(cx)?))
    }

    /// Edits to the Shell's own text field, from its keys or the mouse on its box, as one input.
    /// On Linux and FreeBSD a new, non-empty selection is written to the primary selection, as a
    /// Dialog's field does. Whether any edit was sent: a copy sends none.
    pub(super) fn shell_text_edits(
        &mut self,
        edits: Vec<TextEdit>,
        window_size: WindowSize,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        if edits.is_empty() {
            return false;
        }
        crate::form::text_box::with_primary(
            self,
            cx,
            |this| this.presenter.text_field(),
            |this, cx| {
                this.send_with_router(window_size, cx, |presenter, router| {
                    // Every edit goes, so a press's placing and selecting both land.
                    let mut changed = false;
                    for edit in edits {
                        changed |= presenter.text_edit(edit, router);
                    }
                    changed
                })
            },
        )
    }

    /// A key while the file explorer is open that `:new`'s File name left (the key route's text
    /// field step), as one input: its Presenter resolves the key through the Dialog keymap, `back`
    /// closing it, and in `:new` a key the keymap doesn't bind types into the File name, select
    /// creating the file through the root Router, as Create does. `:open`'s explorer picks a file
    /// by mouse alone; `:data`'s walks folders by key and picks with submit, the root Router
    /// writing the Data folder. The explorer takes every key, so a key it gives no meaning to goes
    /// no further.
    fn handle_explorer_key(
        &mut self,
        keystroke: &Keystroke,
        window_size: WindowSize,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        let chord = chord(keystroke).unwrap_or_default();
        let typed = typed_char(keystroke);
        self.send_with_router(window_size, cx, |presenter, router| {
            match presenter.explorer_key(&chord, router) {
                ExplorerOutcome::Ignored => {
                    typed.is_some_and(|ch| presenter.text_edit(TextEdit::Insert(ch), router))
                }
                _ => true,
            }
        })
    }

    /// A key while a module's Dialog is open that its focused field left (the key route's text
    /// field step), as one input: resolved through the Dialog keymap, with `back` the host's own
    /// (an open select closes first, otherwise the Dialog's `back_event`, which closes it unless a
    /// staged Dialog steps back a stage), and any key the keymap doesn't bind typed into the
    /// focused field.
    fn handle_hosted_dialog_key(
        &mut self,
        dialog: &DialogHandle,
        keystroke: &Keystroke,
        cx: &mut Context<'_, Self>,
    ) {
        let command =
            dialog_chord(keystroke).and_then(|chord| self.presenter.dialog_keymap().event(&chord));
        input::send(cx, |cx| match command {
            Some(DialogCommand::Back) => {
                if !dialog.close_open_select(cx) && dialog.back(cx) {
                    self.close_dialog();
                }
            }
            // A folder step and a text command type, and so does a list step outside a Dialog
            // stepping a list: it is a letter.
            Some(command)
                if !(command.is_folder_step()
                    || command.is_text_command()
                    || (command.is_list_step() && !dialog.steps_list(cx))) =>
            {
                dialog.command(command, cx);
            }
            _ => dialog.typed(dialog_key(keystroke), cx),
        });
    }
}

/// Where the focused text field's edits go: the module Dialog's Presenter, the Shell's own (the
/// palette's input or `:new`'s File name) or the active page's.
enum TextHost<'a> {
    Dialog(DialogHandle),
    Shell,
    Page(&'a dyn PageHandle),
}

/// What a focused text field made of a key: it passed it on along the key route, or took it with
/// at most one edit for its host (none for a copy, or a paste of an empty clipboard).
#[derive(Debug, PartialEq)]
enum TextKey {
    Passed,
    Taken(Option<TextEdit>),
}

/// A key while a text field held on a `TextField` has focus (ADR-0063): the clipboard commands
/// and select all, then the fixed caret keys, each before the key could type. The bin alone
/// touches the clipboard: a paste sends the clipboard's text, a copy writes the selected text
/// with no Presenter round trip, and a cut copies, then deletes. Copy and cut with nothing
/// selected do nothing. A hidden field's view holds no text to copy, so a copy or cut of one
/// sends the cut its field refuses, and the Presenter says why on the status line. The edits
/// the field takes for the key, for the key route's first step to send to the field's host;
/// [`TextKey::Passed`] for a key it doesn't take, which goes on along the key route.
fn text_key(
    field: &TextFieldView,
    command: Option<DialogCommand>,
    keystroke: &Keystroke,
    cx: &mut App,
) -> TextKey {
    let hidden = matches!(field.secret, Some(SecretView::Hidden { .. }));
    // A multi-line box's line keys are its own whatever the Dialog keymap binds them to, as
    // `up` and `down` step a select everywhere else.
    if field.multi_line
        && let Some(edit) = line_edit(keystroke)
    {
        return TextKey::Taken(Some(edit));
    }
    let edit = match command {
        Some(DialogCommand::Paste) => cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .map(TextEdit::Paste),
        Some(command @ (DialogCommand::Copy | DialogCommand::Cut)) => {
            if field.selection().is_none() {
                None
            } else if hidden {
                Some(TextEdit::Cut)
            } else if let Some(text) = field.selected_text() {
                cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
                (command == DialogCommand::Cut).then_some(TextEdit::Cut)
            } else {
                None
            }
        }
        Some(DialogCommand::SelectAll) => Some(TextEdit::SelectAll),
        // A key the Dialog keymap binds to anything else is that command's, even a caret key.
        Some(command) if !(command.is_folder_step() || command.is_list_step()) => {
            return TextKey::Passed;
        }
        _ => {
            let Some(edit) = caret_edit(keystroke) else {
                return TextKey::Passed;
            };
            Some(edit)
        }
    };
    TextKey::Taken(edit)
}

/// The fixed caret keys a focused text field takes: ←/→ and Home/End, Shift extending, Backspace
/// and Delete, and the word chords, Ctrl on Linux and Windows and Alt on macOS. Not rebindable,
/// so the universal text grammar always works.
fn caret_edit(keystroke: &Keystroke) -> Option<TextEdit> {
    let modifiers = &keystroke.modifiers;
    let (word_key, other_key) = if cfg!(target_os = "macos") {
        (modifiers.alt, modifiers.control)
    } else {
        (modifiers.control, modifiers.alt)
    };
    if other_key || modifiers.platform || modifiers.function {
        return None;
    }
    let extend = modifiers.shift;
    Some(match (keystroke.key.as_str(), word_key) {
        ("left", false) => TextEdit::Left { extend },
        ("right", false) => TextEdit::Right { extend },
        ("left", true) => TextEdit::WordLeft { extend },
        ("right", true) => TextEdit::WordRight { extend },
        ("home", false) => TextEdit::LineStart { extend },
        ("end", false) => TextEdit::LineEnd { extend },
        ("backspace", false) => TextEdit::Backspace,
        ("backspace", true) if !extend => TextEdit::DeleteWordBack,
        ("delete", false) if !extend => TextEdit::Delete,
        ("delete", true) if !extend => TextEdit::DeleteWordForward,
        _ => return None,
    })
}

/// The line keys a focused multi-line box takes: ↑/↓ a line, Shift extending, and to the
/// text's start and end, Ctrl+Home/Ctrl+End on Linux and Windows and Cmd+↑/↓ on macOS. Not
/// rebindable, like [`caret_edit`]'s.
fn line_edit(keystroke: &Keystroke) -> Option<TextEdit> {
    let modifiers = &keystroke.modifiers;
    let extend = modifiers.shift;
    if modifiers.alt || modifiers.function {
        return None;
    }
    let plain = !modifiers.control && !modifiers.platform;
    let mac = cfg!(target_os = "macos");
    let to_edge = if mac {
        modifiers.platform && !modifiers.control
    } else {
        modifiers.control && !modifiers.platform
    };
    Some(match keystroke.key.as_str() {
        "up" if plain => TextEdit::LineUp { extend },
        "down" if plain => TextEdit::LineDown { extend },
        "up" if mac && to_edge => TextEdit::TextStart { extend },
        "down" if mac && to_edge => TextEdit::TextEnd { extend },
        "home" if !mac && to_edge => TextEdit::TextStart { extend },
        "end" if !mac && to_edge => TextEdit::TextEnd { extend },
        _ => return None,
    })
}

/// One keystroke on its way through the key route, with the Shell it acts on.
struct Keys<'a, 'b> {
    shell: &'a mut Root,
    keystroke: &'a Keystroke,
    window_size: WindowSize,
    /// The command the Shell falls back on for the key, once its global keymap has passed it on,
    /// so the module step can run it inside the module's input.
    fallback: Option<ShellCommand>,
    cx: &'a mut Context<'b, Root>,
}

impl KeyRoute for Keys<'_, '_> {
    /// The focused text field reads the key through the Dialog keymap, which names the clipboard's
    /// keys, before its host does. Its edits are gathered while the field's host is read, then
    /// sent to that host: a Dialog's as one input, the Shell's through its Presenter as one input,
    /// and a page's through the page.
    fn text_field(&mut self) -> Option<bool> {
        let shell = &mut *self.shell;
        let (host, field) = shell.focused_text_field(self.cx)?;
        let command = dialog_chord(self.keystroke)
            .and_then(|chord| shell.presenter.dialog_keymap().event(&chord));
        match text_key(&field, command, self.keystroke, self.cx) {
            TextKey::Passed => None,
            // Taken with nothing to send: it goes no further, and nothing commits or redraws.
            TextKey::Taken(None) => Some(false),
            TextKey::Taken(Some(edit)) => Some(match host {
                TextHost::Dialog(dialog) => {
                    input::send(self.cx, |cx| dialog.edit(edit, cx));
                    true
                }
                TextHost::Shell => shell.shell_text_edits(vec![edit], self.window_size, self.cx),
                TextHost::Page(page) => {
                    page.text_edit(edit, self.cx);
                    true
                }
            }),
        }
    }

    /// A module's Dialog reads its keys through the Dialog keymap.
    fn dialog(&mut self) -> Option<bool> {
        let shell = &mut *self.shell;
        let dialog = shell.hosted_dialog().cloned()?;
        shell.handle_hosted_dialog_key(&dialog, self.keystroke, self.cx);
        Some(true)
    }

    /// The palette, Search, a filter, the file explorer or Insert takes every key. The palette and
    /// the file explorer are the Shell's own, and read their keys, `back` included, through its
    /// Presenter. A mode the View entered for something of its own (its Search, a filter popover,
    /// an edit in place, Settings' page picker) reads them through the View's `mode_key`, `Esc`
    /// coming back to it as `escape`.
    fn mode(&mut self) -> Option<bool> {
        let shell = &mut *self.shell;
        let mode = shell.nav().mode();
        if mode == InputMode::Normal {
            return None;
        }
        if shell.presenter.palette_open() {
            return Some(shell.handle_palette_key(self.keystroke, self.window_size, self.cx));
        }
        if shell.presenter.explorer_open() {
            return Some(shell.handle_explorer_key(self.keystroke, self.window_size, self.cx));
        }
        if self.keystroke.key == "escape" {
            if !(shell.view_owns_mode()
                && shell
                    .active_page(self.cx)
                    .is_some_and(|page| page.escape(self.cx)))
            {
                shell.close_popups_and_exit_mode();
            }
            return Some(true);
        }
        // What the View leaves in its own mode is swallowed, as is every key in a mode no View
        // entered: Command mode with neither the palette nor the explorer open has nothing to type
        // into.
        let taken = shell.view_owns_mode()
            && shell
                .active_page(self.cx)
                .is_some_and(|page| page.mode_key(self.keystroke, self.cx));
        Some(taken)
    }

    /// The Shell's Presenter resolves the key through the global keymap and runs a command it
    /// keeps through the root Router, inside the key's one input.
    fn global(&mut self) -> Offered {
        let shell = &mut *self.shell;
        // Debug builds only: F9 raises each Kind in turn, to eyeball the layer before real call
        // sites exist (#346).
        #[cfg(debug_assertions)]
        if self.keystroke.key == "f9" {
            let kind = ToastKind::ALL[shell.debug_toast_kind % ToastKind::ALL.len()];
            shell.debug_toast_kind += 1;
            shell.raise_toast(kind, format!("{kind:?} Toast raised from F9"));
            return Offered::Took(true);
        }
        let Some(chord) = chord(self.keystroke) else {
            return Offered::Passed {
                chord: String::new(),
                fallback: None,
            };
        };
        // Dropping the timer cancels it, so it can't end a prefix begun by this key.
        shell.prefix_timer = None;
        match shell.resolve_key(&chord, self.window_size, self.cx) {
            ShellKey::Taken => Offered::Took(true),
            ShellKey::Prefixed => {
                shell.start_prefix_timer(self.cx);
                Offered::Took(false)
            }
            ShellKey::Passed { chord, fallback } => {
                self.fallback = fallback;
                Offered::Passed { chord, fallback }
            }
        }
    }

    /// The page and, should it not stop the key, the Shell's fallback are one input: a key whose
    /// event the page hands on ([`PageView::passes_on`]) commits once, with what the fallback
    /// does, and is taken even with no fallback. A key the page declines with no fallback is no
    /// input: nothing commits.
    ///
    /// [`PageView::passes_on`]: crate::shell::view::module_page::PageView::passes_on
    fn module(&mut self, chord: &str) -> bool {
        let shell = &mut *self.shell;
        if !shell.view_has_keys() {
            return false;
        }
        let window_size = self.window_size;
        let fallback = self.fallback;
        input::offer(self.cx, |cx| {
            // A key whose Command the Desktop hasn't built sends nothing and opens the "not yet
            // built" Dialog over the page, as Enter on its palette row does.
            if let Some(title) = shell.module_key_not_yet_built(chord, cx) {
                shell.with_router(window_size, cx, |presenter, router| {
                    presenter.not_yet_built(&title, router);
                });
                return (true, true);
            }
            let Some(page) = shell.active_page(cx) else {
                return (false, false);
            };
            let passed_on = match page.module_key(chord, cx) {
                PageKey::Taken => return (true, true),
                PageKey::PassedOn => true,
                PageKey::Declined => false,
            };
            match fallback {
                Some(command) => {
                    shell.with_router(window_size, cx, |presenter, router| {
                        presenter.command(command, router);
                    });
                    (true, true)
                }
                None => (passed_on, passed_on),
            }
        })
    }

    fn fall_back(&mut self, fallback: Option<ShellCommand>) -> bool {
        let shell = &mut *self.shell;
        // The Shell's Presenter runs the command it falls back on, as one input.
        if let Some(command) = fallback {
            return shell.send_with_router(self.window_size, self.cx, |presenter, router| {
                presenter.command(command, router)
            });
        }
        // A key the keymaps left may start an edit in place on the focused page (Settings ›
        // Ledger's text fields); no View takes it otherwise.
        if !shell.view_has_keys() {
            return false;
        }
        let keystroke = self.keystroke;
        shell
            .active_page(self.cx)
            .is_some_and(|page| page.leftover_key(keystroke, self.cx))
    }
}

/// `keystroke` as the Dialog host reads it.
fn dialog_key(keystroke: &Keystroke) -> DialogKey {
    match keystroke.key.as_str() {
        "backspace" => DialogKey::Backspace,
        "tab" if keystroke.modifiers.shift => DialogKey::BackTab,
        "tab" => DialogKey::Tab,
        "enter" if keystroke.modifiers.control => DialogKey::CtrlEnter,
        "enter" => DialogKey::Enter,
        "up" => DialogKey::Up,
        "down" => DialogKey::Down,
        "left" => DialogKey::Left,
        "right" => DialogKey::Right,
        key => {
            let modifiers = &keystroke.modifiers;
            let mut chars = key.chars();
            match (chars.next(), chars.next()) {
                (Some(ch), None)
                    if modifiers.control
                        && !modifiers.alt
                        && !modifiers.platform
                        && !modifiers.function =>
                {
                    DialogKey::Ctrl(ch)
                }
                _ => typed_char(keystroke).map_or(DialogKey::Other, DialogKey::Char),
            }
        }
    }
}

/// The one character an unmodified keystroke types into a text field, or `None` for a modified
/// key (a chord this field gives no meaning to) or anything that isn't a single character.
fn typed_char(keystroke: &Keystroke) -> Option<char> {
    let modifiers = &keystroke.modifiers;
    if modifiers.control || modifiers.alt || modifiers.platform || modifiers.function {
        return None;
    }
    let mut chars = keystroke.key_char.as_deref()?.chars();
    match (chars.next(), chars.next()) {
        (Some(ch), None) => Some(ch),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;

    fn copy_key() -> Keystroke {
        Keystroke::parse("ctrl-c").expect("a valid keystroke")
    }

    #[gpui::test]
    fn a_copy_with_nothing_selected_is_taken_with_no_edit(cx: &mut TestAppContext) {
        let field = TextFieldView::new("Name".into(), "abc".into(), String::new(), true);
        let key = cx.update(|cx| text_key(&field, Some(DialogCommand::Copy), &copy_key(), cx));
        assert_eq!(key, TextKey::Taken(None));
    }

    #[gpui::test]
    fn a_key_the_field_does_not_take_is_passed(cx: &mut TestAppContext) {
        let field = TextFieldView::new("Name".into(), "abc".into(), String::new(), true);
        let key =
            cx.update(|cx| text_key(&field, None, &Keystroke::parse("a").expect("valid"), cx));
        assert_eq!(key, TextKey::Passed);
    }
}
