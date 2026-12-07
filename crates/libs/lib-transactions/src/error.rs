//! The crate's error type. The filter popover's date parse refuses with `lib-locale`'s
//! `DateInputError` directly, so `Error` holds only the Assistant Tools' refusals of their
//! arguments (`assistant`, ADR-0069), which reach the model as a tool error carrying
//! `lib-assistant`'s bad-arguments Message.

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The range's `from` is after its `to`.
    #[error("`from` is after `to`")]
    RangeReversed,
    /// The date range is longer than a tool reads in one call, about 5 years.
    #[error("the date range is longer than 5 years; ask for a shorter one")]
    RangeTooLong,
    /// The named argument isn't a decimal amount such as `-12.50`.
    #[error("`{0}` isn't a decimal amount such as \"-12.50\"")]
    NotAnAmount(&'static str),
    /// The cursor isn't one `search_transactions` handed out.
    #[error("the cursor isn't one this tool handed out; start again without one")]
    BadCursor,
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
