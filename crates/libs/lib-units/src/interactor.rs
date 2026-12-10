//! One Interactor per Units intent, each a request value whose `run` takes the ports it needs.
//! Every rule is checked before anything is written, so a refusal leaves the ports untouched.
//! A refusal is a variant of the crate's one [`Error`](crate::Error), and each Presenter maps the
//! variants its Interactor can return to Messages.

mod add_unit;
mod deactivate_unit;
mod delete_unit;
mod edit_unit;
mod reactivate_unit;
mod record_price_history;
mod set_base_unit;
mod set_price;

pub use add_unit::AddUnit;
pub use deactivate_unit::DeactivateUnit;
pub use delete_unit::{CheckedDelete, DeleteUnit};
pub use edit_unit::EditUnit;
pub use reactivate_unit::ReactivateUnit;
pub use record_price_history::RecordPriceHistory;
pub use set_base_unit::SetBaseUnit;
pub use set_price::SetPrice;
