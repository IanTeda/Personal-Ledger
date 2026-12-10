//! One Interactor per Price Sources or fetching intent, each a request value whose `run` takes the
//! ports it needs. Every rule is checked before anything is written, so a refusal leaves the ports
//! untouched. A refusal is a variant of the crate's one [`Error`](crate::Error).

mod add_price_source;
mod delete_price_source;
mod edit_price_source;
mod fetch_all;
mod fetch_now;
mod fetch_source;
mod record_fetched_prices;
mod save_price_source_key;
mod test_price_source;

pub use add_price_source::AddPriceSource;
pub use delete_price_source::{DeletePriceSource, PriceSourceDeleted};
pub use edit_price_source::EditPriceSource;
pub use fetch_all::FetchAll;
pub use fetch_now::FetchNow;
pub use fetch_source::FetchSource;
pub(crate) use record_fetched_prices::RecordFetchedPrices;
pub use save_price_source_key::{KeyChange, SavePriceSourceKey};
pub(crate) use test_price_source::TestPriceSource;
