use async_trait::async_trait;
use uuid::Uuid;

use super::errors::DomainError;
use super::models::{Bet, BetId, MatchId, SportMatch, UserId};

#[async_trait]
pub trait BetRepository: Send + Sync {
    async fn save(&self, bet: &Bet) -> Result<(), DomainError>;
    async fn find_by_id(&self, id: BetId) -> Result<Option<Bet>, DomainError>;
}

#[async_trait]
pub trait MatchRepository: Send + Sync {
    async fn find_by_id(&self, id: MatchId) -> Result<Option<SportMatch>, DomainError>;
}

#[async_trait]
pub trait UserRepository: Send + Sync {
    async fn save(
        &self,
        id: UserId,
        email: &str,
        password_hash: &str,
        name: &str,
    ) -> Result<(), DomainError>;

    async fn find_by_email(&self, email: &str) -> Result<Option<UserRecord>, DomainError>;
    async fn get_balance(&self, id: UserId) -> Result<crate::domain::Money, DomainError>;
}

#[derive(Debug)]
pub struct UserRecord {
    pub id: Uuid,
    pub password_hash: String,
    pub name: Option<String>,
}

#[async_trait]
pub trait CachePort: Send + Sync {
    async fn set(&self, key: &str, value: &str, expire_secs: usize) -> Result<(), DomainError>;
    async fn get(&self, key: &str) -> Result<Option<String>, DomainError>;
}

pub trait PasswordHasher: Send + Sync {
    fn hash(&self, password: &str) -> Result<String, DomainError>;
    fn verify(&self, password: &str, hash: &str) -> Result<bool, DomainError>;
}

#[async_trait]
pub trait BettingStateRepository: Send + Sync {
    /// Return the original ticket ID when an accepted request is replayed.
    async fn place_bet_atomically(
        &self,
        bet: &Bet,
        request_id: Option<Uuid>,
    ) -> Result<BetId, DomainError>;
}
