//! The crate's error type. A failure the server meets is reported where it happens: a bind failure
//! as `ServerStatus::NotRunning`, a tool's as an MCP error to the Assistant.

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// `127.0.0.1:<port>` couldn't be bound.
    #[error("the MCP server's port couldn't be bound: {0}")]
    Bind(#[from] std::io::Error),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
