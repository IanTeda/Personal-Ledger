//! One Presenter per Payees View: the Settings page and each of its Dialogs (Add and Edit share the
//! form; Delete, Deactivate and Reactivate share the Delete Dialog). Each takes events through
//! `handle` and builds a plain-data view model through `view_model` (`lib-viper`'s Presenter contract, ADR-0056), its text already localised
//! from [`crate::msg`], so a View only draws. They share one set of ports
//! ([`SharedPorts`](crate::protocols::SharedPorts)). The page asks for navigation through the
//! [`PayeesRouter`](crate::protocols::PayeesRouter) the Client passes in, and each Dialog takes
//! `lib-viper`'s `DialogInput`s and closes through its `DialogRouter`.

mod delete_payee;
mod payee_form;
mod payees_page;

pub use delete_payee::{
    DeleteAction, DeletePayeeEvent, DeletePayeePresenter, DeletePayeeViewModel,
};
pub use payee_form::{Callout, PayeeField, PayeeFormEvent, PayeeFormPresenter, PayeeFormViewModel};
pub use payees_page::{
    PayeeColumns, PayeeLine, PayeesPageEvent, PayeesPagePresenter, PayeesPageViewModel,
};

use crate::{Error, msg};

/// A refusal as the Dialogs, and the Import step's Toast, show it. A blank name only keeps Save from confirming, and in-use
/// comes back from Delete as its own refusal, and a default Category is chosen from the leaves, so none has text of its own.
pub fn refusal_text(error: &Error) -> String {
    match error {
        Error::DuplicateName(name) => msg::payees_error_name_taken(name),
        Error::AliasTaken { alias, owner } => msg::payees_error_alias_taken(alias, owner),
        Error::NotFound => msg::payees_refusal_gone(),
        refusal @ (Error::NameRequired | Error::InUse(_) | Error::DefaultCategoryNotALeaf) => {
            debug_assert!(false, "no Payees Dialog shows {refusal:?}");
            msg::payees_refusal_gone()
        }
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use std::cell::RefCell;
    use std::rc::Rc;

    use lib_viper::dialog::{DialogKeys, dialog_keymap};
    use lib_viper::keymap::KeyBindingConfig;

    use crate::fake::InMemoryPorts;
    use crate::protocols::SharedPorts;

    /// Composes this crate's layer into the process Locale, which every test that reads text
    /// needs: the first explicit `init` wins, so each test calls it before reading any.
    pub fn locale() {
        lib_locale::init_with_layers("en-US", &[crate::msg::LAYER]);
    }

    /// The sample seed, shared, with the handle the test reads it back through.
    pub fn sample() -> (Rc<RefCell<InMemoryPorts>>, SharedPorts) {
        locale();
        InMemoryPorts::sample().shared()
    }

    /// The Dialog keys a Dialog's legend reads, bound as `lib-shell`'s defaults bind them.
    pub fn dialog_keys() -> DialogKeys {
        DialogKeys::of(&dialog_keymap(&KeyBindingConfig::default()))
    }
}
