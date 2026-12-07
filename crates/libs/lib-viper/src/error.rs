//! The crate's error type. The keymap, field, select and Dialog views are total over the values
//! they are given, so the one failure is an Assistant Tool's JSON: arguments that don't decode
//! into its input type, or a result that doesn't encode (ADR-0071).

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The arguments an Assistant sent don't match the tool's input schema, or its result
    /// couldn't be written as JSON. Reaches the Assistant as an MCP tool error (ADR-0069).
    #[error("the tool's arguments or result aren't the JSON its schema describes: {0}")]
    ToolJson(#[from] serde_json::Error),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
