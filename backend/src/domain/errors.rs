use super::models::{MatchId, MatchStatus, Odds};
use super::money::Money;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DomainError {
    #[error("Service busy")]
    Busy,
    #[error("Validation error: {0}")]
    Validation(String),

    #[error("Record not found")]
    NotFound,

    #[error("Invalid credentials")]
    AuthenticationFailed,

    #[error("Duplicate record: {0}")]
    Duplicate(String),

    #[error("Internal error: {0}")]
    Internal(String),

    #[error("Insufficient funds. Available: {available:?}, Required: {required:?}")]
    InsufficientFunds { available: Money, required: Money },

    #[error("Match inactive. Current status: {status:?}")]
    MatchNotActive {
        match_id: MatchId,
        status: MatchStatus,
    },

    #[error("Odds have changed. Requested: {requested:?}, Current: {current:?}")]
    OddsChanged { requested: Odds, current: Odds },

    #[error("Invalid stake: {0}")]
    InvalidAmount(String),

    #[error("Infrastructure failure: {0}")]
    InfrastructureError(String),
}
