//! Settings › General's Presenter (DESKTOP-177, DESKTOP-178): On start, Start view, Toasts, the
//! Locale and the Data folder, Configuration in the user's configuration file (ADR-0053, ADR-0057)
//! written through the This device Interactors, and the read-only last Ledger and configuration file,
//! which the Client hands it. Everything here belongs to this device and works with no Ledger open
//! (ADR-0051).
//!
//! The fields are the device settings form's ([`DeviceForm`]), which walks them, steps them, holds
//! the one open dropdown and writes each change, showing it only once saved. General declares them
//! ([`GeneralField`]) and keeps what is its own: the Locale's notes, the Locale and the Data
//! folder being written even while shadowed with a note naming the override (DESKTOP-186), Start
//! view's unlisted line, Toasts' test and the THIS DEVICE box. A chosen Locale applies at the next
//! start, so a note says so while the file's differs from the one in effect (DESKTOP-185).
//!
//! The Data folder is picked in the Shell's file explorer (DESKTOP-187): **Change…** asks the
//! Router for it, and what it picks comes back to [`GeneralPresenter::set_data_folder`], the one
//! place the Data folder is written, which answers how the write went as a [`DataFolderOutcome`].
//! It applies at once, with a Success Toast (DESKTOP-188).

use std::convert::Infallible;
use std::path::{Path, PathBuf};

use lib_core::configuration::{ConfigKey, ConfigValue};
use lib_core::{OnStart, StartView};
use lib_list_cursor::Step;
use lib_locale::Locale;
use lib_toast::{Notice, ToastKind};
use lib_viper::keymap::{KeyBindingConfig, Keymap, SELECT};
use lib_viper::presenter::{PagePresenter, Presenter};
use lib_viper::select::SelectEvent;
use lib_viper::view::{Choice, Hint};

use super::form::{
    DeviceForm, FieldDecl, FieldValue, FieldViews, FormAnswer, FormInput, Presentation,
};
use crate::device::DevicePorts;
use crate::keymap::TEST_TOASTS;
use crate::msg;
use crate::protocols::{DeviceRouter, DeviceSnapshot};
use crate::summary::SummaryRow;

/// On start's choices, in the segmented control's order.
pub const ON_START_CHOICES: [OnStart; 2] = [OnStart::ReopenLastLedger, OnStart::NoLedger];

/// Toasts' choices, On then Off as on the control.
const TOASTS_CHOICES: [bool; 2] = [true, false];

/// General's fields, top to bottom, which is the `j`/`k` walk's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeneralField {
    OnStart,
    StartView,
    Toasts,
    Locale,
    DataFolder,
}

impl GeneralField {
    pub const ALL: [GeneralField; 5] = [
        Self::OnStart,
        Self::StartView,
        Self::Toasts,
        Self::Locale,
        Self::DataFolder,
    ];
}

/// The Locale's choices, in the radio group's order: **System** (`None`), then each supported
/// Locale [`Locale::choice`] takes, by tag, so the list and every read of the file agree.
pub fn locale_choices() -> Vec<Option<Locale>> {
    let mut locales: Vec<Locale> = Locale::SUPPORTED
        .into_iter()
        .filter_map(|locale| Locale::choice(locale.tag()))
        .collect();
    locales.sort_by_key(|locale| locale.tag());
    std::iter::once(None)
        .chain(locales.into_iter().map(Some))
        .collect()
}

/// What General is told and the person asks of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GeneralEvent {
    /// `j`/`k`: the field below or above, or an open list's highlight.
    Move(Step),
    /// `h`/`l`: the focused field's choice after or before.
    Change(Step),
    /// `enter`: on Start view or the Locale, opens its list, or picks an open list's highlight; on
    /// the Data folder, its picker.
    Select,
    /// A click on a field's select, its row or away from its open list.
    Pick(GeneralField, SelectEvent),
    /// A click on a checkbox or an action; a dropdown ignores it, its field click coming as
    /// `Pick(field, SelectEvent::Toggle)`.
    Press(GeneralField),
    /// `:toasts on|off`, which writes the setting even when it holds already.
    SetToasts(bool),
    /// `t`: the Toasts test, only while Toasts has the keyboard.
    TestToasts,
    /// A click on **Test**, wherever the keyboard is.
    PressTest,
    /// A click on **Change…**, wherever the keyboard is.
    PressChange,
    /// Whether the page, not Settings' index, has the keyboard, told as the frame draws the page,
    /// which can be every draw. Arriving puts the keyboard on On start, and leaving takes it off
    /// the fields; a value the Presenter already holds is not taken.
    Focused(bool),
}

impl GeneralEvent {
    /// The event as the form takes it, `None` for one that is General's own.
    fn form_input(&self) -> Option<FormInput<GeneralField>> {
        Some(match *self {
            Self::Move(step) => FormInput::Move(step),
            Self::Change(step) => FormInput::Change(step),
            Self::Select => FormInput::Select,
            Self::Pick(field, event) => FormInput::Pick(field, event),
            Self::Press(field) => FormInput::Press(field),
            Self::SetToasts(_)
            | Self::TestToasts
            | Self::PressTest
            | Self::PressChange
            | Self::Focused(_) => {
                return None;
            }
        })
    }
}

/// How writing the folder the picker picked went, which the Shell needs to know where `:open` and
/// `:new` start: [`GeneralPresenter::set_data_folder`] answers it rather than the Client comparing
/// the folder in effect before and after.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataFolderOutcome {
    /// The folder is the one the page already shows, so nothing was written.
    Unchanged,
    /// Written, and now the Data folder in effect.
    Applied,
    /// Written, but a source above the configuration file keeps the old folder in effect.
    SavedOverridden,
    /// Not written: there is no file to keep it in, or the write failed.
    NotWritten,
}

impl DataFolderOutcome {
    /// Whether the folder picked is now the Data folder in effect, the `bool` the Shell's Router
    /// answers: only once applied.
    pub fn in_effect(self) -> bool {
        self == Self::Applied
    }
}

/// A device's settings General writes, as the device read them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneralSettings {
    pub on_start: OnStart,
    pub start_view: StartView,
    pub toasts_on: bool,
    /// The Locale the user's configuration file names, `None` for **System**: not the one in
    /// effect, which a flag, a variable or a higher file may set.
    pub locale: Option<Locale>,
}

impl GeneralSettings {
    fn take(&mut self, value: &ConfigValue) {
        match value {
            ConfigValue::OnStart(on_start) => self.on_start = *on_start,
            ConfigValue::StartView(start_view) => self.start_view = start_view.clone(),
            ConfigValue::Toasts(on) => self.toasts_on = *on,
            // The Locale field's `reading` already took an unsupported tag to **System**.
            ConfigValue::Locale(tag) => self.locale = Locale::choice(tag),
            _ => {}
        }
    }
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            on_start: OnStart::default(),
            start_view: StartView::default(),
            toasts_on: lib_toast::Display::default().toasts_on,
            locale: None,
        }
    }
}

/// The Locale in effect as the Client describes it, with the note when the one asked for wasn't
/// supported. The Locale is Configuration read at start-up (ADR-0021) and applies only at the next
/// start (ADR-0057), so this run's stays as it began.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocaleLine {
    pub line: String,
    pub fallback: Option<String>,
    /// The Locale this run reads.
    pub effective: Locale,
    /// The Locale **System** resolves to on this computer.
    pub system: Locale,
}

impl Default for LocaleLine {
    fn default() -> Self {
        Self {
            line: String::new(),
            fallback: None,
            effective: Locale::DEFAULT,
            system: Locale::DEFAULT,
        }
    }
}

/// What the Client hands General as it builds it.
pub struct GeneralSetup {
    /// Where the settings are written: the configuration file start-up read.
    pub device: DevicePorts,
    /// What `device` read as the window opened, which the Shell and every This device page share
    /// rather than each reading the file again.
    pub snapshot: DeviceSnapshot,
    /// Start view's choices, labelled, in the order the radio group shows them: the Client's own
    /// Views, since each Client lands on its own.
    pub start_views: Vec<Choice<StartView>>,
    pub locale: LocaleLine,
}

/// The THIS DEVICE box: its heading, its `(label, value)` rows and the page's footnote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThisDeviceView {
    pub heading: String,
    pub rows: Vec<(String, String)>,
    pub note: String,
}

/// What the Data folder shows beside its field: the folder the file names (else the one in
/// effect) and the **Change…** button with the key that presses it. Its note while a source above
/// the file sets it is the field's own note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataFolderView {
    pub value: String,
    pub change: Hint,
}

/// General as the Client draws it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneralViewModel {
    /// Each field as the form draws it, in [`GeneralField::ALL`]'s order. The Locale's note while
    /// its choice waits on the next start or a source above the file overrides it is the field's
    /// own note.
    pub fields: FieldViews<GeneralField>,
    /// The line naming a Start view from the file that isn't one of the choices.
    pub start_view_unlisted: Option<String>,
    /// The **Test** button beside Toasts: its label and the key that presses it from Toasts.
    pub toasts_test: Hint,
    /// The note when the Locale asked for wasn't supported.
    pub locale_fallback: Option<String>,
    pub data_folder: DataFolderView,
    pub this_device: ThisDeviceView,
    /// The page's keys, for the status line and the `?` cheat sheet.
    pub hints: Vec<Hint>,
}

/// Settings › General's Presenter.
pub struct GeneralPresenter {
    /// The device as last read: what sets each key above the file and the file itself.
    snapshot: DeviceSnapshot,
    keymap: Keymap<GeneralEvent>,
    back_chord: String,
    locale: LocaleLine,
    /// The fields and the values they show, as each write's answer keeps them.
    form: DeviceForm<GeneralField>,
    /// The Data folder in effect, where `:open` and `:new` start: Data's value in force, until a
    /// write that applies at once replaces it. Not the field's value, which is the file's.
    data_folder: PathBuf,
    /// The Ledger file open now, which the Client remembers at quit; `None` with none open.
    last_ledger: Option<PathBuf>,
    page_focused: bool,
}

impl GeneralPresenter {
    /// The page's keymap and the back chord its legend shows under `config`, as [`Self::new`] and
    /// [`PagePresenter::rebind`] build them.
    fn keys(config: &KeyBindingConfig) -> (Keymap<GeneralEvent>, String) {
        (
            crate::keymap::general_keymap(config),
            crate::keymap::back_chord(config),
        )
    }

    /// General on what `setup`'s device reads.
    pub fn new(setup: GeneralSetup, config: &KeyBindingConfig) -> Self {
        let (keymap, back_chord) = Self::keys(config);
        let snapshot = setup.snapshot;
        let data_folder = snapshot
            .data_folder()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        let fields = GeneralField::ALL
            .into_iter()
            .map(|field| declare(field, &setup.start_views, &setup.locale, &data_folder))
            .collect();
        Self {
            form: DeviceForm::new(setup.device, &snapshot, fields),
            data_folder,
            last_ledger: None,
            snapshot,
            keymap,
            back_chord,
            locale: setup.locale,
            page_focused: false,
        }
    }

    /// The Ledger file the Client will remember at quit, once one has opened or closed.
    pub fn set_last_ledger(&mut self, last_ledger: Option<PathBuf>) {
        self.last_ledger = last_ledger;
    }

    /// The settings the fields show, as start-up read them or as the page last wrote them.
    pub fn settings(&self) -> GeneralSettings {
        let mut settings = GeneralSettings::default();
        for field in GeneralField::ALL {
            if let Some(FieldValue::Set(value)) = self.form.value(field) {
                settings.take(value);
            }
        }
        settings
    }

    /// The Ledger file the Client will remember at quit, `None` with none open.
    pub fn last_ledger(&self) -> Option<&Path> {
        self.last_ledger.as_deref()
    }

    /// The user's configuration file, as the device read it; `None` with no home folder.
    pub fn configuration_file(&self) -> Option<&Path> {
        self.snapshot.file.as_deref()
    }

    /// The Locale in effect as the Client described it at start-up.
    pub fn locale(&self) -> &LocaleLine {
        &self.locale
    }

    /// The Data folder in effect, where `:open` and `:new` start.
    pub fn data_folder(&self) -> &Path {
        &self.data_folder
    }

    /// What the Settings index's detail pane quotes of General: its fields as they stand, with
    /// the Locale and the Data folder in effect rather than the file's.
    pub fn summary_rows(&self) -> Vec<SummaryRow> {
        let settings = self.settings();
        vec![
            SummaryRow::new(
                msg::settings_general_on_start(),
                on_start_label(settings.on_start),
            ),
            SummaryRow::new(
                lib_locale::msg::toast_setting_label(),
                toasts_label(settings.toasts_on),
            ),
            SummaryRow::new(msg::settings_summary_locale(), self.locale.line.clone()),
            SummaryRow::new(
                msg::settings_general_data_folder(),
                self.data_folder.display().to_string(),
            ),
        ]
    }

    /// Shows what `snapshot` reads after Undo or Redo put a General key back (#1244), whichever
    /// page shows: an open list closes, and the fields' values, notes and in-file flags are read
    /// again. The Data folder in effect follows the file's unless a source above it sets it.
    /// Nothing is written, and nothing raised.
    ///
    /// Toasts and the Data folder take effect at once, so each goes to `router` when its value in
    /// effect differs from before the read, whatever keys the snapshot holds: a read that changes
    /// nothing routes nothing, so this never needs to know it is a restore.
    pub fn reload(&mut self, snapshot: DeviceSnapshot, router: &mut dyn DeviceRouter) {
        let toasts_on = self.settings().toasts_on;
        let data_folder = self.data_folder.clone();
        self.form.reload(&snapshot);
        let data = snapshot.get(ConfigKey::Data);
        if data.shadow.is_none() {
            self.data_folder = match &data.stored {
                Some(ConfigValue::Data(folder)) => folder.clone(),
                _ => snapshot
                    .data_folder()
                    .map(Path::to_path_buf)
                    .unwrap_or_default(),
            };
        }
        self.snapshot = snapshot;
        let now_on = self.settings().toasts_on;
        if now_on != toasts_on {
            router.toasts_changed(now_on);
        }
        if self.data_folder != data_folder {
            router.data_folder_changed(self.data_folder.clone());
        }
    }

    /// The folder the picker picked, from **Change…** or `:data`, written as the Data folder: the
    /// one place it is written. The folder the page shows already writes nothing. Without an
    /// override it applies at once, with a Success Toast in place of the status line; with one it
    /// is saved for when the override is gone, on the status line, as is a refused or failed write.
    ///
    /// A method, not an event, since `handle` answers nothing and the Shell needs the outcome
    /// (ADR-0056's 2026-11-11 amendment).
    pub fn set_data_folder(
        &mut self,
        folder: PathBuf,
        router: &mut dyn DeviceRouter,
    ) -> DataFolderOutcome {
        // As any event but a list's own keys, it closes an open list first.
        self.form.close_list();
        let shadowed = self.snapshot.get(ConfigKey::Data).shadow.is_some();
        // The folder in effect is unchanged only while nothing overrides it: under an override,
        // the file naming no folder, it is saved for when the override is gone.
        let in_file = match self.form.value(GeneralField::DataFolder) {
            Some(FieldValue::Set(ConfigValue::Data(saved))) => Some(saved.as_path()),
            _ => None,
        };
        if in_file == Some(folder.as_path())
            || (in_file.is_none() && !shadowed && folder == self.data_folder)
        {
            return DataFolderOutcome::Unchanged;
        }
        // The status line's word waits here, since an applied folder says so with a Toast instead.
        let mut notices = Vec::new();
        let answer = self.form.write(
            GeneralField::DataFolder,
            FieldValue::Set(ConfigValue::Data(folder)),
            &mut notices,
        );
        let saved = match answer {
            Some(FormAnswer::Saved(_, FieldValue::Set(ConfigValue::Data(saved)))) => Some(saved),
            _ => None,
        };
        if let Some(saved) = &saved {
            router.notify(Notice::Changed(self.change_label(
                GeneralField::DataFolder,
                &FieldValue::Set(ConfigValue::Data(saved.clone())),
            )));
        }
        match saved {
            Some(saved) if !shadowed => {
                router.notify(Notice::Toast(
                    ToastKind::Success,
                    msg::settings_general_data_folder_now(&saved.display().to_string()),
                ));
                self.data_folder = saved;
                DataFolderOutcome::Applied
            }
            saved => {
                notices.into_iter().for_each(|notice| router.notify(notice));
                match saved {
                    Some(_) => DataFolderOutcome::SavedOverridden,
                    None => DataFolderOutcome::NotWritten,
                }
            }
        }
    }
}

impl Presenter for GeneralPresenter {
    type Event = GeneralEvent;
    type ViewModel = GeneralViewModel;
    type Router<'r> = dyn DeviceRouter + 'r;

    fn handle(&mut self, event: GeneralEvent, router: &mut Self::Router<'_>) {
        if !self.takes(&event) {
            return;
        }
        if let GeneralEvent::Focused(focused) = event {
            self.page_focused = focused;
            let answer = self.form.set_focused(focused, router);
            self.answered(answer, router);
            return;
        }
        let Some(input) = event.form_input() else {
            // As any input the form doesn't take, General's own closes an open list first.
            self.form.close_list();
            match event {
                GeneralEvent::SetToasts(on) => {
                    let saved = self.form.write(
                        GeneralField::Toasts,
                        FieldValue::Set(ConfigValue::Toasts(on)),
                        router,
                    );
                    self.answered(saved, router);
                }
                // The test touches no setting: the Shell's Toasts raise it.
                GeneralEvent::TestToasts | GeneralEvent::PressTest => router.test_toasts(),
                GeneralEvent::PressChange => router.pick_data_folder(),
                _ => {}
            }
            return;
        };
        for answer in self.form.handle(input, router) {
            self.answered(Some(answer), router);
        }
    }

    fn view_model(&self) -> GeneralViewModel {
        let path = |path: Option<&Path>| {
            path.map_or_else(msg::settings_general_none, |path| {
                path.display().to_string()
            })
        };
        let fields = self.form.views(GeneralField::ALL);
        let start_view_listed = fields
            .view(GeneralField::StartView)
            .is_some_and(|view| view.select.chosen.is_some());
        GeneralViewModel {
            fields,
            start_view_unlisted: (!start_view_listed).then(|| {
                msg::settings_general_start_view_unlisted(self.settings().start_view.key())
            }),
            toasts_test: Hint::new(
                self.keymap.hint_chord(TEST_TOASTS),
                lib_locale::msg::toast_setting_test(),
            ),
            locale_fallback: self.locale.fallback.clone(),
            data_folder: DataFolderView {
                value: self.shown_data_folder().display().to_string(),
                change: Hint::new(
                    self.keymap.hint_chord(SELECT),
                    msg::settings_general_data_folder_change(),
                ),
            },
            this_device: ThisDeviceView {
                heading: msg::settings_general_this_device(),
                rows: vec![
                    (
                        msg::settings_general_last_ledger(),
                        path(self.last_ledger.as_deref()),
                    ),
                    (
                        msg::settings_general_configuration(),
                        path(self.snapshot.file.as_deref()),
                    ),
                ],
                note: msg::settings_general_note(),
            },
            hints: self.hints(),
        }
    }

    /// Whether General takes `event` as things stand, so a key it declines goes on to the frame:
    /// the form's keys as the form says, and `t` only on Toasts with no list open. A focus it
    /// already holds is declined, so the page redraws only on a change.
    fn takes(&self, event: &GeneralEvent) -> bool {
        match event {
            GeneralEvent::Focused(focused) => *focused != self.page_focused,
            GeneralEvent::TestToasts => {
                !self.form.list_open() && self.form.focused() == Some(GeneralField::Toasts)
            }
            event => event
                .form_input()
                .is_none_or(|input| self.form.takes(&input)),
        }
    }
}

impl PagePresenter for GeneralPresenter {
    /// General opens no Dialog.
    type Outcome = Infallible;

    /// General opens no Dialog, so there is nothing to tell it.
    fn dialog_closed(_outcome: Option<Infallible>) -> Option<GeneralEvent> {
        None
    }

    fn keymap(&self) -> &Keymap<GeneralEvent> {
        &self.keymap
    }

    /// The keymap and the `back` chord its legend shows.
    fn rebind(&mut self, keys: &KeyBindingConfig) {
        (self.keymap, self.back_chord) = Self::keys(keys);
    }
}

impl GeneralPresenter {
    /// The form's keys, and on Toasts, `t` for the test.
    fn hints(&self) -> Vec<Hint> {
        let mut hints = self.form.hints(&self.keymap, &self.back_chord);
        if !self.form.list_open() && self.form.focused() == Some(GeneralField::Toasts) {
            hints.push(Hint::new(
                self.keymap.hint_chord(TEST_TOASTS),
                msg::settings_hint_test(),
            ));
        }
        hints
    }

    /// What the form answered: saved Toasts reach the Shell, and the Data folder's **Change…** asks
    /// for the picker.
    fn answered(
        &mut self,
        answer: Option<FormAnswer<GeneralField>>,
        router: &mut dyn DeviceRouter,
    ) {
        if let Some(FormAnswer::Saved(field, value)) = &answer {
            router.notify(Notice::Changed(self.change_label(*field, value)));
        }
        match answer {
            // Start view, the Locale and On start take effect at the next start, which reads them
            // from the file, so only Toasts reach the Shell now.
            Some(FormAnswer::Saved(_, FieldValue::Set(ConfigValue::Toasts(on)))) => {
                router.toasts_changed(on);
            }
            Some(FormAnswer::Activated(GeneralField::DataFolder)) => router.pick_data_folder(),
            // General's walk stops at either end, and remembers nothing.
            Some(FormAnswer::Saved(..) | FormAnswer::Activated(_) | FormAnswer::LeftEnd(_))
            | None => {}
        }
    }

    /// What History calls a saved change of `field` to `value`: the field's name and the value's,
    /// as the page shows them ("Toasts changed to Off").
    fn change_label(&self, field: GeneralField, value: &FieldValue) -> String {
        let view = self.form.view(field);
        let name = view
            .as_ref()
            .map(|view| view.select.label.clone())
            .unwrap_or_default();
        let value = match (field, value) {
            (GeneralField::Locale, FieldValue::Set(ConfigValue::Locale(tag))) => {
                locale_label(Locale::choice(tag))
            }
            (GeneralField::Locale, _) => locale_label(None),
            (_, FieldValue::Set(ConfigValue::Data(folder))) => folder.display().to_string(),
            (_, FieldValue::Set(ConfigValue::StartView(start_view))) => view
                .and_then(|view| {
                    view.select.chosen.and_then(|at| {
                        view.select
                            .options
                            .get(at)
                            .map(|choice| choice.label.clone())
                    })
                })
                .unwrap_or_else(|| start_view.key().to_string()),
            _ => view
                .and_then(|view| {
                    view.select.chosen.and_then(|at| {
                        view.select
                            .options
                            .get(at)
                            .map(|choice| choice.label.clone())
                    })
                })
                .unwrap_or_default(),
        };
        msg::settings_changed(&name, &value)
    }

    /// The Data folder the field shows: the file's, else the one in effect.
    fn shown_data_folder(&self) -> &Path {
        match self.form.value(GeneralField::DataFolder) {
            Some(FieldValue::Set(ConfigValue::Data(folder))) => folder,
            _ => &self.data_folder,
        }
    }
}

/// `field` as the form takes it: its key, label, choices, how it is drawn, the line under it and
/// the Locale's and the Data folder's own notes. `data_folder` is the one in effect, which stays
/// as start-up read it while a source above the file sets it, the only time its note shows.
fn declare(
    field: GeneralField,
    start_views: &[Choice<StartView>],
    locale: &LocaleLine,
    data_folder: &Path,
) -> FieldDecl<GeneralField> {
    let set = |value| FieldValue::Set(value);
    let defaults = GeneralSettings::default();
    match field {
        GeneralField::OnStart => FieldDecl::configuration(
            field,
            ConfigKey::OnStart,
            msg::settings_general_on_start(),
            Presentation::Segmented,
            ON_START_CHOICES
                .into_iter()
                .map(|value| Choice {
                    value: set(ConfigValue::OnStart(value)),
                    label: on_start_label(value),
                })
                .collect(),
        )
        .when_unset(set(ConfigValue::OnStart(defaults.on_start)))
        .hint(msg::settings_general_on_start_hint()),
        GeneralField::StartView => FieldDecl::configuration(
            field,
            ConfigKey::StartView,
            msg::settings_general_start_view(),
            Presentation::Dropdown,
            start_views
                .iter()
                .map(|choice| Choice {
                    value: set(ConfigValue::StartView(choice.value.clone())),
                    label: choice.label.clone(),
                })
                .collect(),
        )
        .when_unset(set(ConfigValue::StartView(defaults.start_view)))
        // A noun from the file that isn't a choice steps from the Dashboard.
        .step_from(set(ConfigValue::StartView(StartView::Dashboard)))
        .hint(msg::settings_general_start_view_hint()),
        GeneralField::Toasts => FieldDecl::configuration(
            field,
            ConfigKey::Toasts,
            lib_locale::msg::toast_setting_label(),
            Presentation::Segmented,
            TOASTS_CHOICES
                .into_iter()
                .map(|value| Choice {
                    value: set(ConfigValue::Toasts(value)),
                    label: toasts_label(value),
                })
                .collect(),
        )
        .when_unset(set(ConfigValue::Toasts(defaults.toasts_on)))
        .change_hint(msg::settings_hint_on_off())
        .hint(lib_locale::msg::toast_setting_test_note()),
        // **System** is no value: choosing it takes the key out. Each choice reads as its label
        // then its code (`System · now en-AU`).
        GeneralField::Locale => FieldDecl::configuration(
            field,
            ConfigKey::Locale,
            msg::settings_general_locale_label(),
            Presentation::Dropdown,
            locale_choices()
                .into_iter()
                .map(|choice| {
                    let code = match choice {
                        None => msg::settings_general_locale_system_now(locale.system.tag()),
                        Some(locale) => locale.tag().to_string(),
                    };
                    Choice {
                        value: locale_value(choice),
                        label: msg::settings_general_locale_option(&locale_label(choice), &code),
                    }
                })
                .collect(),
        )
        .reading(|value| match value {
            ConfigValue::Locale(tag) => locale_value(Locale::choice(tag)),
            _ => FieldValue::Unset,
        })
        .own_note_replacing_shadowed(locale_note(locale.effective, locale.system))
        .hint(msg::settings_general_locale_hint()),
        GeneralField::DataFolder => FieldDecl::configuration(
            field,
            ConfigKey::Data,
            msg::settings_general_data_folder(),
            Presentation::Action,
            Vec::new(),
        )
        .own_note_replacing_shadowed({
            let in_effect = data_folder.display().to_string();
            move |_, source| {
                source
                    .map(|source| msg::settings_general_data_folder_overridden(source, &in_effect))
            }
        })
        .hint(msg::settings_general_data_folder_hint()),
    }
}

/// The Locale's own note: the override, while a source above the file sets it; else the pending
/// Locale, while the one chosen (**System** being `system`) isn't `effective`, the one this run
/// reads.
fn locale_note(
    effective: Locale,
    system: Locale,
) -> impl Fn(&FieldValue, Option<&str>) -> Option<String> {
    move |value, source| {
        if let Some(source) = source {
            return Some(msg::settings_general_locale_overridden(
                source,
                effective.tag(),
            ));
        }
        let chosen = match value {
            FieldValue::Set(ConfigValue::Locale(tag)) => Locale::choice(tag),
            _ => None,
        }
        .unwrap_or(system);
        (chosen != effective)
            .then(|| msg::settings_general_locale_pending(chosen.tag(), effective.tag()))
    }
}

/// A Locale choice as the form holds it: its tag, or no value for **System**.
fn locale_value(choice: Option<Locale>) -> FieldValue {
    choice.map_or(FieldValue::Unset, |locale| {
        FieldValue::Set(ConfigValue::Locale(locale.tag().to_string()))
    })
}

/// A Locale choice's label, **System** for `None`.
fn locale_label(choice: Option<Locale>) -> String {
    match choice {
        None => msg::settings_general_locale_system(),
        Some(Locale::EnAu) => msg::settings_general_locale_en_au(),
        Some(Locale::EnGb) => msg::settings_general_locale_en_gb(),
        Some(Locale::EnUs) => msg::settings_general_locale_en_us(),
        // Never offered; its tag is all there is to call it.
        Some(Locale::EnXa) => Locale::EnXa.tag().to_string(),
    }
}

fn on_start_label(choice: OnStart) -> String {
    match choice {
        OnStart::ReopenLastLedger => msg::settings_general_on_start_reopen(),
        OnStart::NoLedger => msg::settings_general_on_start_none(),
    }
}

/// Toasts' choice as its control and the index's summary both name it.
fn toasts_label(on: bool) -> String {
    if on {
        lib_locale::msg::toast_setting_on()
    } else {
        lib_locale::msg::toast_setting_off()
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use lib_viper::keymap::KeyBindingConfig;

    use super::*;
    use crate::fake::{InMemoryDeviceFile, RecordingRouter, Routed, StoredDevice};

    fn start_views() -> Vec<Choice<StartView>> {
        ["dashboard", "last", "settings", "bills"]
            .into_iter()
            .map(|key| Choice {
                value: StartView::from_key(key),
                label: key.to_string(),
            })
            .collect()
    }

    fn general_on(device: Rc<InMemoryDeviceFile>) -> GeneralPresenter {
        general_reading(device, Locale::EnAu)
    }

    /// General on `device` in a run reading `effective`, with en-AU the system's Locale.
    fn general_reading(device: Rc<InMemoryDeviceFile>, effective: Locale) -> GeneralPresenter {
        lib_locale::init_with_layers("en-US", &[msg::LAYER]);
        GeneralPresenter::new(
            GeneralSetup {
                snapshot: device.read(),
                device: DevicePorts::new(device),
                start_views: start_views(),
                locale: LocaleLine {
                    line: "en-AU, from config".to_string(),
                    fallback: Some("en-XX isn't supported".to_string()),
                    effective,
                    system: Locale::EnAu,
                },
            },
            &KeyBindingConfig::default(),
        )
    }

    fn writable() -> (Rc<InMemoryDeviceFile>, GeneralPresenter) {
        let device = Rc::new(InMemoryDeviceFile::writable());
        (device.clone(), general_on(device))
    }

    fn send(
        general: &mut GeneralPresenter,
        events: impl IntoIterator<Item = GeneralEvent>,
    ) -> RecordingRouter {
        let mut router = RecordingRouter::default();
        for event in events {
            general.handle(event, &mut router);
        }
        router
    }

    /// A click on the Locale's choice `index`: System, en-AU, en-GB, en-US.
    fn choose_locale(index: usize) -> GeneralEvent {
        GeneralEvent::Pick(GeneralField::Locale, SelectEvent::Choose(index))
    }

    fn pairs(general: &GeneralPresenter) -> Vec<(String, String)> {
        general
            .view_model()
            .hints
            .into_iter()
            .map(|hint| (hint.chord, hint.action))
            .collect()
    }

    #[test]
    fn general_shows_the_values_in_force_but_the_files_locale_and_data_folder() {
        let device = Rc::new(
            InMemoryDeviceFile::shadowing(ConfigKey::OnStart, "--no-ledger")
                .reading([
                    ConfigValue::OnStart(OnStart::NoLedger),
                    ConfigValue::StartView(StartView::Last),
                    ConfigValue::Toasts(false),
                    ConfigValue::Locale("en-US".to_string()),
                    ConfigValue::Data(PathBuf::from("/from/above")),
                ])
                .storing([
                    ConfigValue::OnStart(OnStart::ReopenLastLedger),
                    ConfigValue::Locale("en-gb".to_string()),
                    ConfigValue::Data(PathBuf::from("/in/the/file")),
                ]),
        );

        let general = general_on(device);

        assert_eq!(
            general.settings(),
            GeneralSettings {
                on_start: OnStart::NoLedger,
                start_view: StartView::Last,
                toasts_on: false,
                locale: Some(Locale::EnGb),
            }
        );
        let view = general.view_model();
        assert_eq!(
            view.fields
                .view(GeneralField::Locale)
                .and_then(|view| view.select.chosen),
            Some(2),
            "en-GB, whatever the file's case"
        );
    }

    #[test]
    fn general_summarises_its_four_fields_with_the_data_folder_in_effect() {
        let device = Rc::new(
            InMemoryDeviceFile::writable()
                .reading([
                    ConfigValue::OnStart(OnStart::ReopenLastLedger),
                    ConfigValue::Toasts(false),
                    ConfigValue::Data(PathBuf::from("/from/above")),
                ])
                .storing([ConfigValue::Data(PathBuf::from("/in/the/file"))]),
        );

        let rows = general_on(device).summary_rows();

        let pairs: Vec<_> = rows
            .iter()
            .map(|row| (row.label.as_str(), row.value.as_str()))
            .collect();
        assert_eq!(
            pairs,
            [
                ("On start", "Reopen last Ledger"),
                ("Toasts", "Off"),
                ("Locale", "en-AU, from config"),
                ("Data folder", "/from/above"),
            ]
        );
    }

    #[test]
    fn a_files_locale_that_isnt_a_choice_shows_as_system() {
        let device = Rc::new(
            InMemoryDeviceFile::writable().storing([ConfigValue::Locale("en-XA".to_string())]),
        );

        let general = general_on(device);

        assert_eq!(general.settings().locale, None);
        assert_eq!(
            general
                .view_model()
                .fields
                .view(GeneralField::Locale)
                .and_then(|view| view.select.chosen),
            Some(0)
        );
    }

    #[test]
    fn choosing_system_takes_out_a_files_locale_that_isnt_a_choice() {
        let device = Rc::new(
            InMemoryDeviceFile::writable().storing([ConfigValue::Locale("en-XA".to_string())]),
        );
        let mut general = general_on(device.clone());

        let router = send(&mut general, [choose_locale(0)]);

        assert_eq!(device.stored().get(ConfigKey::Locale), None);
        assert_eq!(router.statuses().len(), 1, "the removal is reported");

        let again = send(&mut general, [choose_locale(0)]);
        assert!(again.routed.is_empty(), "System is now the file's too");
    }

    #[test]
    fn an_unlisted_start_view_is_named_under_its_field() {
        let device = Rc::new(
            InMemoryDeviceFile::writable()
                .reading([ConfigValue::StartView(StartView::Noun("units".into()))]),
        );
        let mut general = general_on(device);
        assert!(
            general
                .view_model()
                .start_view_unlisted
                .is_some_and(|line| line.contains("units"))
        );

        send(
            &mut general,
            [GeneralEvent::Pick(
                GeneralField::StartView,
                SelectEvent::Choose(1),
            )],
        );

        assert_eq!(general.settings().start_view, StartView::Last);
        assert_eq!(general.view_model().start_view_unlisted, None);
    }

    #[test]
    fn saved_toasts_reach_the_shell_and_the_command_writes_even_when_they_hold() {
        let (_, mut general) = writable();
        let off = GeneralEvent::Pick(GeneralField::Toasts, SelectEvent::Choose(1));
        let router = send(&mut general, [off.clone()]);
        assert!(!general.settings().toasts_on);
        assert!(router.routed.contains(&Routed::ToastsChanged(false)));

        let router = send(&mut general, [off]);
        assert!(
            router.routed.is_empty(),
            "a click on the choice held does nothing"
        );
        let router = send(&mut general, [GeneralEvent::SetToasts(false)]);
        assert!(router.routed.contains(&Routed::ToastsChanged(false)));
    }

    #[test]
    fn refused_toasts_arent_handed_the_shell() {
        let mut general = general_on(Rc::new(InMemoryDeviceFile::unwritable()));
        let router = send(&mut general, [GeneralEvent::SetToasts(false)]);
        assert!(general.settings().toasts_on);
        assert!(!router.routed.contains(&Routed::ToastsChanged(false)));
    }

    #[test]
    fn a_focus_it_already_has_is_not_taken() {
        let (_, mut general) = writable();

        assert!(!general.takes(&GeneralEvent::Focused(false)));
        assert!(general.takes(&GeneralEvent::Focused(true)));
        send(&mut general, [GeneralEvent::Focused(true)]);
        assert!(!general.takes(&GeneralEvent::Focused(true)));
        assert_eq!(
            general.view_model().fields.focused(),
            Some(GeneralField::OnStart)
        );

        send(&mut general, [GeneralEvent::Focused(false)]);
        assert_eq!(general.view_model().fields.focused(), None);
    }

    #[test]
    fn t_on_toasts_asks_for_the_test_and_touches_no_setting() {
        let (device, mut general) = writable();
        send(&mut general, [GeneralEvent::Focused(true)]);
        assert!(!general.takes(&GeneralEvent::TestToasts), "on On start");
        let router = send(
            &mut general,
            [
                GeneralEvent::Move(Step::Next),
                GeneralEvent::Move(Step::Next),
            ],
        );
        assert!(router.routed.is_empty());
        assert_eq!(general.keymap().event("t"), Some(GeneralEvent::TestToasts));

        let router = send(&mut general, [GeneralEvent::TestToasts]);

        assert_eq!(router.routed, [Routed::TestToasts]);
        assert_eq!(device.stored(), StoredDevice::default());
        assert!(general.settings().toasts_on);
    }

    #[test]
    fn a_click_on_test_raises_it_wherever_the_keyboard_is() {
        let (_, mut general) = writable();
        let router = send(&mut general, [GeneralEvent::PressTest]);
        assert_eq!(router.routed, [Routed::TestToasts]);
    }

    #[test]
    fn on_toasts_the_hints_read_on_off_and_test() {
        let (_, mut general) = writable();
        send(&mut general, [GeneralEvent::Focused(true)]);
        send(
            &mut general,
            std::iter::repeat_n(GeneralEvent::Move(Step::Next), 2),
        );
        assert_eq!(
            general.view_model().fields.focused(),
            Some(GeneralField::Toasts)
        );
        assert_eq!(
            pairs(&general),
            [
                ("j/k".to_string(), "field".to_string()),
                ("h/l".to_string(), "on / off".to_string()),
                ("t".to_string(), "test".to_string()),
            ]
        );
        let view = general.view_model();
        assert_eq!(
            view.toasts_test,
            Hint::new("t".to_string(), "Test".to_string())
        );
        assert_eq!(
            view.fields
                .view(GeneralField::Toasts)
                .and_then(|view| view.hint.clone())
                .as_deref(),
            Some("Errors still show. Test raises one of each kind.")
        );
    }

    #[test]
    fn the_locale_offers_system_then_the_supported_locales_with_their_codes() {
        let (_, general) = writable();
        let view = general.view_model();
        let locale = view.fields.view(GeneralField::Locale);

        assert_eq!(
            locale.map(|view| {
                view.select
                    .options
                    .iter()
                    .map(|choice| choice.label.clone())
                    .collect::<Vec<_>>()
            }),
            Some(vec![
                "System · now en-AU".to_string(),
                "English (Australia) · en-AU".to_string(),
                "English (United Kingdom) · en-GB".to_string(),
                "English (United States) · en-US".to_string(),
            ])
        );
        assert_eq!(
            locale.and_then(|view| view.select.chosen),
            Some(0),
            "System"
        );
        assert_eq!(locale.and_then(|view| view.own_note()), None);
        assert_eq!(
            view.locale_fallback.as_deref(),
            Some("en-XX isn't supported")
        );
    }

    /// The Locale's own note as drawn.
    fn locale_note(general: &GeneralPresenter) -> Option<String> {
        general
            .view_model()
            .fields
            .view(GeneralField::Locale)
            .and_then(|view| view.own_note().map(str::to_string))
    }

    #[test]
    fn choosing_system_reads_back_as_no_locale() {
        let (_, mut general) = writable();
        send(&mut general, [choose_locale(2)]);
        assert_eq!(general.settings().locale, Some(Locale::EnGb));

        send(&mut general, [choose_locale(0)]);

        assert_eq!(general.settings().locale, None);
    }

    #[test]
    fn a_locale_other_than_the_one_in_effect_is_noted_until_the_next_start() {
        let (_, mut general) = writable();

        send(&mut general, [choose_locale(3)]);
        assert_eq!(
            locale_note(&general).as_deref(),
            Some(
                "Saved. en-US applies when Personal Ledger next starts; until then it reads en-AU."
            )
        );

        send(&mut general, [choose_locale(1)]);
        assert_eq!(locale_note(&general), None, "en-AU is in effect");
        send(&mut general, [choose_locale(0)]);
        assert_eq!(
            locale_note(&general),
            None,
            "System reads en-AU on this computer"
        );
    }

    #[test]
    fn a_shadowed_locale_names_the_override_and_reads_back_its_choice() {
        let device = Rc::new(InMemoryDeviceFile::shadowing(
            ConfigKey::Locale,
            "--locale en-GB",
        ));
        let mut general = general_reading(device, Locale::EnGb);
        let overridden = "--locale en-GB overrides this for this run, so Personal Ledger reads \
                          en-GB. Your choice is kept for when it's gone.";
        assert_eq!(locale_note(&general).as_deref(), Some(overridden));

        send(&mut general, [choose_locale(3)]);

        assert_eq!(general.settings().locale, Some(Locale::EnUs));
        assert_eq!(locale_note(&general).as_deref(), Some(overridden));
    }

    /// `device` with the Data folder in effect `/home/me/ledgers`.
    fn with_data_folder(device: InMemoryDeviceFile) -> Rc<InMemoryDeviceFile> {
        Rc::new(device.reading([ConfigValue::Data(PathBuf::from("/home/me/ledgers"))]))
    }

    /// The picker picking `folder`: what General answered and what it routed.
    fn pick(general: &mut GeneralPresenter, folder: &str) -> (DataFolderOutcome, RecordingRouter) {
        let mut router = RecordingRouter::default();
        let outcome = general.set_data_folder(PathBuf::from(folder), &mut router);
        (outcome, router)
    }

    #[test]
    fn enter_on_the_data_folder_and_change_ask_for_the_picker() {
        let mut general = general_on(with_data_folder(InMemoryDeviceFile::writable()));
        send(&mut general, [GeneralEvent::Focused(true)]);
        send(
            &mut general,
            std::iter::repeat_n(GeneralEvent::Move(Step::Next), 4),
        );
        let view = general.view_model();
        assert_eq!(view.fields.focused(), Some(GeneralField::DataFolder));
        assert_eq!(
            view.fields
                .view(GeneralField::DataFolder)
                .map(|view| view.select.label.as_str()),
            Some("Data folder")
        );
        assert_eq!(view.data_folder.value, "/home/me/ledgers");
        assert_eq!(
            (
                view.data_folder.change.chord,
                view.data_folder.change.action
            ),
            ("enter".to_string(), "Change…".to_string())
        );

        let router = send(
            &mut general,
            [GeneralEvent::Select, GeneralEvent::PressChange],
        );

        assert_eq!(
            router.routed,
            [Routed::PickDataFolder, Routed::PickDataFolder]
        );
    }

    #[test]
    fn a_picked_data_folder_is_written_applies_at_once_and_raises_a_toast() {
        let device = with_data_folder(InMemoryDeviceFile::writable());
        let mut general = general_on(device.clone());

        let (outcome, router) = pick(&mut general, "/home/me/finance");

        assert_eq!(outcome, DataFolderOutcome::Applied);
        assert_eq!(
            device.stored().get(ConfigKey::Data),
            Some(&ConfigValue::Data(PathBuf::from("/home/me/finance")))
        );
        assert_eq!(general.data_folder(), Path::new("/home/me/finance"));
        assert_eq!(general.view_model().data_folder.value, "/home/me/finance");
        assert_eq!(
            router.routed,
            [
                Routed::Notice(Notice::Changed(
                    "Data folder changed to /home/me/finance".to_string()
                )),
                Routed::Notice(Notice::Toast(
                    ToastKind::Success,
                    "Data folder is now /home/me/finance".to_string()
                ))
            ]
        );
    }

    #[test]
    fn picking_the_data_folder_already_set_writes_nothing_and_raises_nothing() {
        let device = with_data_folder(InMemoryDeviceFile::writable());
        let mut general = general_on(device.clone());

        let (outcome, router) = pick(&mut general, "/home/me/ledgers");

        assert_eq!(outcome, DataFolderOutcome::Unchanged);
        assert_eq!(device.stored(), StoredDevice::default());
        assert!(router.routed.is_empty());
    }

    #[test]
    fn the_overridden_data_folder_is_saved_when_the_file_names_none() {
        let device = with_data_folder(InMemoryDeviceFile::shadowing(ConfigKey::Data, "--data"));
        let mut general = general_on(device.clone());

        let (outcome, _) = pick(&mut general, "/home/me/ledgers");

        assert_eq!(outcome, DataFolderOutcome::SavedOverridden);
        assert_eq!(
            device.stored().get(ConfigKey::Data),
            Some(&ConfigValue::Data(PathBuf::from("/home/me/ledgers")))
        );
    }

    #[test]
    fn a_refused_data_folder_says_why_and_changes_nothing() {
        let mut general = general_on(with_data_folder(InMemoryDeviceFile::default()));

        let (outcome, router) = pick(&mut general, "/home/me/finance");

        assert_eq!(outcome, DataFolderOutcome::NotWritten);
        assert_eq!(general.data_folder(), Path::new("/home/me/ledgers"));
        assert_eq!(router.statuses().len(), 1);
        assert!(router.statuses()[0].starts_with("data can't be saved"));
    }

    #[test]
    fn a_shadowed_data_folder_is_written_and_names_the_override() {
        let device = with_data_folder(InMemoryDeviceFile::shadowing(
            ConfigKey::Data,
            "PERSONAL_LEDGER_GENERAL__DATA",
        ));
        let mut general = general_on(device.clone());
        let overridden = "PERSONAL_LEDGER_GENERAL__DATA sets the Data folder to /home/me/ledgers for \
                          now, so :open and :new start there. Change… keeps your choice for when \
                          it's gone.";
        let note = |general: &GeneralPresenter| {
            general
                .view_model()
                .fields
                .view(GeneralField::DataFolder)
                .and_then(|view| view.own_note().map(str::to_string))
        };
        assert_eq!(note(&general).as_deref(), Some(overridden));

        let (outcome, router) = pick(&mut general, "/home/me/finance");

        assert_eq!(outcome, DataFolderOutcome::SavedOverridden);
        assert_eq!(
            device.stored().get(ConfigKey::Data),
            Some(&ConfigValue::Data(PathBuf::from("/home/me/finance")))
        );
        assert_eq!(
            general.data_folder(),
            Path::new("/home/me/ledgers"),
            "the override still decides the folder in effect"
        );
        assert_eq!(
            general.view_model().data_folder.value,
            "/home/me/finance",
            "the file's value"
        );
        assert_eq!(note(&general).as_deref(), Some(overridden));
        assert_eq!(router.statuses(), ["data saved to personal-ledger.conf"]);
    }

    #[test]
    fn only_an_applied_data_folder_is_in_effect() {
        assert!(DataFolderOutcome::Applied.in_effect());
        assert!(!DataFolderOutcome::Unchanged.in_effect());
        assert!(!DataFolderOutcome::SavedOverridden.in_effect());
        assert!(!DataFolderOutcome::NotWritten.in_effect());
    }

    #[test]
    fn the_data_folder_and_this_device_show_what_the_device_reads() {
        let device = InMemoryDeviceFile::writable()
            .at(PathBuf::from("/home/me/.config/personal-ledger.conf"))
            .reading([ConfigValue::Data(PathBuf::from("/home/me/Ledgers"))]);
        let mut general = general_on(Rc::new(device));
        general.set_last_ledger(Some(PathBuf::from("/home/me/Ledgers/home.ledger")));

        let view = general.view_model();
        assert_eq!(general.locale().line, "en-AU, from config");
        assert_eq!(general.data_folder(), Path::new("/home/me/Ledgers"));
        assert_eq!(view.data_folder.value, "/home/me/Ledgers");
        assert_eq!(
            view.this_device.rows,
            [
                (
                    "last ledger".to_string(),
                    "/home/me/Ledgers/home.ledger".to_string()
                ),
                (
                    "configuration".to_string(),
                    "/home/me/.config/personal-ledger.conf".to_string()
                ),
            ]
        );
    }

    /// The History labels `router` was told, in order.
    fn changes(router: &RecordingRouter) -> Vec<String> {
        router
            .routed
            .iter()
            .filter_map(|routed| match routed {
                Routed::Notice(Notice::Changed(label)) => Some(label.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn each_saved_change_is_named_for_history_by_its_field_and_new_value() {
        let (_, mut general) = writable();

        let router = send(
            &mut general,
            [
                GeneralEvent::SetToasts(false),
                choose_locale(2),
                choose_locale(0),
                GeneralEvent::Pick(GeneralField::OnStart, SelectEvent::Choose(1)),
                GeneralEvent::Pick(GeneralField::StartView, SelectEvent::Choose(3)),
            ],
        );
        let (_, picked) = pick(&mut general, "/home/me/finance");

        assert_eq!(
            changes(&router),
            [
                "Toasts changed to Off",
                "Language and region changed to English (United Kingdom)",
                "Language and region changed to System",
                "On start changed to Start with no Ledger open",
                "Start view changed to bills",
            ]
        );
        assert_eq!(
            changes(&picked),
            ["Data folder changed to /home/me/finance"]
        );
    }

    #[test]
    fn a_refused_write_names_no_change() {
        let mut general = general_on(Rc::new(InMemoryDeviceFile::default()));

        let router = send(&mut general, [GeneralEvent::SetToasts(false)]);
        let (_, picked) = pick(&mut general, "/home/me/finance");

        assert!(changes(&router).is_empty());
        assert!(changes(&picked).is_empty());
    }

    #[test]
    fn reload_shows_the_files_values_again_and_closes_an_open_list() {
        let device = Rc::new(InMemoryDeviceFile::writable().reading([ConfigValue::Toasts(true)]));
        let mut general = general_on(device.clone());
        send(
            &mut general,
            [
                GeneralEvent::SetToasts(false),
                GeneralEvent::Pick(GeneralField::StartView, SelectEvent::Toggle),
            ],
        );
        assert!(general.view_model().fields.list_open());
        {
            let mut stored = device.stored_mut();
            stored.0.remove(&ConfigKey::Toasts);
            stored.0.insert(
                ConfigKey::StartView,
                ConfigValue::StartView(StartView::Noun("cash".into())),
            );
        }

        general.reload(device.read(), &mut RecordingRouter::default());

        let view = general.view_model();
        assert!(!view.fields.list_open());
        assert!(
            general.settings().toasts_on,
            "start-up's value, the file holding none"
        );
        assert_eq!(
            general.settings().start_view,
            StartView::Noun("cash".into())
        );
        assert!(
            view.start_view_unlisted
                .is_some_and(|line| line.contains("cash"))
        );
    }

    #[test]
    fn reload_shows_the_files_value_over_start_ups_for_a_key_nothing_outranks() {
        let device = Rc::new(InMemoryDeviceFile::writable().reading([ConfigValue::Toasts(true)]));
        let mut general = general_on(device.clone());
        device
            .stored_mut()
            .0
            .insert(ConfigKey::Toasts, ConfigValue::Toasts(false));

        general.reload(device.read(), &mut RecordingRouter::default());

        assert!(!general.settings().toasts_on);
    }

    #[test]
    fn reload_moves_the_data_folder_in_effect_unless_a_source_above_sets_it() {
        let device = with_data_folder(InMemoryDeviceFile::writable());
        let mut general = general_on(device.clone());
        pick(&mut general, "/home/me/finance");
        device.stored_mut().0.remove(&ConfigKey::Data);

        general.reload(device.read(), &mut RecordingRouter::default());

        assert_eq!(general.data_folder(), Path::new("/home/me/ledgers"));
        assert_eq!(general.view_model().data_folder.value, "/home/me/ledgers");

        let shadowed = with_data_folder(InMemoryDeviceFile::shadowing(ConfigKey::Data, "--data"));
        let mut general = general_on(shadowed.clone());
        shadowed.stored_mut().0.insert(
            ConfigKey::Data,
            ConfigValue::Data(PathBuf::from("/home/me/finance")),
        );

        general.reload(shadowed.read(), &mut RecordingRouter::default());

        assert_eq!(general.data_folder(), Path::new("/home/me/ledgers"));
        assert_eq!(general.view_model().data_folder.value, "/home/me/finance");
    }

    #[test]
    fn reload_recomputes_a_shadowed_locales_note_from_the_file() {
        let device = Rc::new(InMemoryDeviceFile::shadowing(
            ConfigKey::Locale,
            "--locale en-US",
        ));
        let mut general = general_reading(device.clone(), Locale::EnUs);
        device
            .stored_mut()
            .0
            .insert(ConfigKey::Locale, ConfigValue::Locale("en-GB".to_string()));

        general.reload(device.read(), &mut RecordingRouter::default());

        assert_eq!(general.settings().locale, Some(Locale::EnGb));
        assert!(
            general
                .view_model()
                .fields
                .view(GeneralField::Locale)
                .and_then(|view| view.own_note().map(str::to_string))
                .is_some_and(|note| note.contains("--locale en-US"))
        );
    }
    /// What `general` routes reloading what `device` reads now.
    fn reloaded(general: &mut GeneralPresenter, device: &InMemoryDeviceFile) -> Vec<Routed> {
        let mut router = RecordingRouter::default();
        general.reload(device.read(), &mut router);
        router.routed
    }

    #[test]
    fn reload_routes_toasts_turned_back() {
        let device = Rc::new(InMemoryDeviceFile::writable().reading([ConfigValue::Toasts(true)]));
        let mut general = general_on(device.clone());
        device
            .stored_mut()
            .0
            .insert(ConfigKey::Toasts, ConfigValue::Toasts(false));

        assert_eq!(
            reloaded(&mut general, &device),
            [Routed::ToastsChanged(false)]
        );
    }

    #[test]
    fn reload_routes_the_data_folder_moved_back() {
        let device = with_data_folder(InMemoryDeviceFile::writable());
        let mut general = general_on(device.clone());
        pick(&mut general, "/home/me/finance");
        device.stored_mut().0.remove(&ConfigKey::Data);

        assert_eq!(
            reloaded(&mut general, &device),
            [Routed::DataFolderChanged(PathBuf::from("/home/me/ledgers"))]
        );
    }

    #[test]
    fn reload_routes_nothing_for_a_snapshot_that_changes_nothing() {
        let device =
            with_data_folder(InMemoryDeviceFile::writable().reading([ConfigValue::Toasts(false)]));
        let mut general = general_on(device.clone());

        assert_eq!(reloaded(&mut general, &device), []);
    }

    #[test]
    fn reload_routes_nothing_for_a_data_folder_a_source_above_sets() {
        let shadowed = with_data_folder(InMemoryDeviceFile::shadowing(ConfigKey::Data, "--data"));
        let mut general = general_on(shadowed.clone());
        shadowed.stored_mut().0.insert(
            ConfigKey::Data,
            ConfigValue::Data(PathBuf::from("/home/me/finance")),
        );

        assert_eq!(reloaded(&mut general, &shadowed), []);
    }

    /// Locale's list open with its highlight moved a row on from the System shown.
    fn locale_open_one_down(general: &mut GeneralPresenter) {
        send(
            general,
            [
                GeneralEvent::Pick(GeneralField::Locale, SelectEvent::Toggle),
                GeneralEvent::Move(Step::Next),
            ],
        );
        assert!(general.view_model().fields.list_open());
    }

    #[test]
    fn a_click_on_start_view_saves_the_locales_highlight_and_opens_its_list() {
        let device = Rc::new(InMemoryDeviceFile::writable());
        let mut general = general_on(device.clone());
        locale_open_one_down(&mut general);

        let router = send(
            &mut general,
            [GeneralEvent::Pick(
                GeneralField::StartView,
                SelectEvent::Toggle,
            )],
        );

        assert_eq!(
            device.stored().get(ConfigKey::Locale),
            Some(&ConfigValue::Locale("en-AU".to_string()))
        );
        assert_eq!(changes(&router).len(), 1);
        assert_eq!(
            general.view_model().fields.open_field(),
            Some(GeneralField::StartView)
        );
    }

    #[test]
    fn the_page_losing_the_keyboard_saves_the_locales_highlight() {
        let device = Rc::new(InMemoryDeviceFile::writable());
        let mut general = general_on(device.clone());
        send(&mut general, [GeneralEvent::Focused(true)]);
        locale_open_one_down(&mut general);

        let router = send(&mut general, [GeneralEvent::Focused(false)]);

        assert!(device.stored().get(ConfigKey::Locale).is_some());
        assert_eq!(changes(&router).len(), 1);
        assert!(!general.view_model().fields.list_open());
    }

    #[test]
    fn esc_a_dismissal_toasts_test_and_change_close_the_locales_list_without_writing() {
        let device = Rc::new(InMemoryDeviceFile::writable());
        let mut general = general_on(device.clone());
        for event in [
            GeneralEvent::Pick(GeneralField::Locale, SelectEvent::Dismiss),
            GeneralEvent::SetToasts(true),
            GeneralEvent::PressTest,
            GeneralEvent::PressChange,
        ] {
            locale_open_one_down(&mut general);
            send(&mut general, [event]);
            assert!(!general.view_model().fields.list_open());
            assert_eq!(device.stored().get(ConfigKey::Locale), None);
        }
    }
}
