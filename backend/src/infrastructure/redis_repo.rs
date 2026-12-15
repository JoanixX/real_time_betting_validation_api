use crate::domain::ports::BettingStateRepository;
use crate::domain::{Bet, BetId, DomainError, Money, Odds};
use async_trait::async_trait;
use deadpool_redis::Pool;
use redis::Script;

pub struct RedisBettingStateRepository {
    pool: Pool,
}

impl RedisBettingStateRepository {
    pub fn new(pool: Pool) -> Self {
        Self { pool }
    }
}

fn map_redis_error(e: impl std::fmt::Display) -> DomainError {
    DomainError::InfrastructureError(e.to_string())
}

#[async_trait]
impl BettingStateRepository for RedisBettingStateRepository {
    async fn place_bet_atomically(
        &self,
        bet: &Bet,
        request_id: Option<uuid::Uuid>,
    ) -> Result<BetId, DomainError> {
        let (user_id, match_id, amount, expected_odds) =
            (bet.user_id, bet.match_id, bet.amount, bet.locked_odds);
        let mut conn = self.pool.get().await.map_err(map_redis_error)?;

        // All keys are owned by this service. Lua errors do not roll back writes,
        // so check key types and integer representations before enqueueing.
        let script = Script::new(include_str!("place_bet.lua"));
        let (code, value, original): (i64, i64, String) = script
            .key(format!("match:{match_id}:odds"))
            .key(format!("user:{user_id}:balance"))
            .key("bets_stream")
            .key(format!("match:{match_id}:closed"))
            .key(format!("match:{match_id}:pending"))
            .key(format!("user:{user_id}:pending"))
            .key(
                request_id
                    .map(|id| format!("user:{user_id}:request:{id}"))
                    .unwrap_or_default(),
            )
            .arg(expected_odds.value_thousandths)
            .arg(amount.amount_cents)
            .arg(bet.id.0.to_string())
            .arg(user_id.0.to_string())
            .arg(match_id.0.to_string())
            .arg(bet.selection.as_str())
            .invoke_async(&mut *conn)
            .await
            .map_err(map_redis_error)?;

        match code {
            1 => Ok(bet.id),
            2 => Ok(BetId(original.parse().map_err(map_redis_error)?)),
            -6 => Err(DomainError::Duplicate(
                "Request ID already used for a different bet".into(),
            )),
            -1 => Err(DomainError::InsufficientFunds {
                available: Money::new(value),
                required: amount,
            }),
            -2 => Err(DomainError::OddsChanged {
                requested: expected_odds,
                current: Odds::new(value as u32),
            }),
            -3 => Err(DomainError::MatchNotActive {
                match_id,
                status: crate::domain::MatchStatus::Finished,
            }),
            -4 => Err(DomainError::NotFound),
            _ => Err(map_redis_error("Invalid Redis betting state")),
        }
    }
}
