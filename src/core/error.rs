//! Explicit error type for the pure core.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoreError {
    /// Referenced track/queue entry was not found.
    NotFound,
    /// Operation is not valid in the current state.
    InvalidState(&'static str),
    /// Queue is empty.
    EmptyQueue,
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CoreError::NotFound => write!(f, "not found"),
            CoreError::InvalidState(m) => write!(f, "invalid state: {m}"),
            CoreError::EmptyQueue => write!(f, "queue is empty"),
        }
    }
}

impl std::error::Error for CoreError {}
