//! The crate's error type. The filter popover's date parse refuses with `lib-locale`'s
//! `DateInputError` directly, so `Error` holds only the Assistant Tools' refusals of their
//! arguments (`assistant`, ADR-0069), which reach the model as a tool error carrying
//! `lib-assistant`'s bad-arguments Message.

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The date range is reversed or longer than a tool reads in one call.
    #[error(transparent)]
    Range(#[from] lib_viper::assistant::RangeRefused),
    /// The named argument isn't a decimal amount such as `-12.50`.
    #[error("`{0}` isn't a decimal amount such as \"-12.50\"")]
    NotAnAmount(&'static str),
    /// The cursor isn't one `search_transactions` handed out.
    #[error("the cursor isn't one this tool handed out; start again without one")]
    BadCursor,
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
