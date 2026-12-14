use crate::domain::{
    ports::{BettingStateRepository, CachePort},
    Bet, DomainError,
};
use std::sync::Arc;

pub struct PlaceBetUseCase {
    bet_state_repo: Arc<dyn BettingStateRepository>,
    cache: Arc<dyn CachePort>,
}

#[derive(Debug)]
pub struct PlaceBetResult {
    pub bet: Bet,
    pub replayed: bool,
}

impl PlaceBetUseCase {
    pub fn new(bet_state_repo: Arc<dyn BettingStateRepository>, cache: Arc<dyn CachePort>) -> Self {
        Self {
            bet_state_repo,
            cache,
        }
    }

    pub async fn execute(
        &self,
        mut bet: Bet,
        request_id: Option<uuid::Uuid>,
    ) -> Result<PlaceBetResult, DomainError> {
        let accepted_id = self
            .bet_state_repo
            .place_bet_atomically(&bet, request_id)
            .await?;
        let replayed = accepted_id != bet.id;
        bet.id = accepted_id;
        bet.accept();
        if replayed {
            return Ok(PlaceBetResult { bet, replayed });
        }

        tracing::info!(
            bet_id = %bet.id,
            user_id = %bet.user_id,
            "Bet validated and queued atomically"
        );

        let cache_key = format!("last_bet:{}", bet.user_id);
        if let Err(e) = self.cache.set(&cache_key, &bet.id.to_string(), 60).await {
            tracing::warn!("Cache update failed: {:?}", e);
        }

        Ok(PlaceBetResult { bet, replayed })
    }
}
