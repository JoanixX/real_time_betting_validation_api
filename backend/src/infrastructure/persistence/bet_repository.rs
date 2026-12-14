use crate::domain::ports::BetRepository;
use crate::domain::{Bet, BetId, DomainError, MatchId, Money, Odds, UserId};
use async_trait::async_trait;
use chrono::Utc;
use sqlx::PgPool;
use uuid::Uuid;

pub struct PostgresBetRepository {
    pool: PgPool,
}

impl PostgresBetRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn map_sqlx_error(e: sqlx::Error) -> DomainError {
    match e {
        sqlx::Error::RowNotFound => DomainError::NotFound,
        sqlx::Error::Database(ref db_err) => {
            if db_err.code().is_some_and(|c| c == "23505") {
                DomainError::Duplicate(db_err.message().to_string())
            } else {
                DomainError::Internal(e.to_string())
            }
        }
        _ => DomainError::Internal(e.to_string()),
    }
}

#[async_trait]
impl BetRepository for PostgresBetRepository {
    async fn save(&self, bet: &Bet) -> Result<(), DomainError> {
        let status_str = bet.status.as_str();
        let selection_str = bet.selection.as_str();

        sqlx::query(
            r#"
            INSERT INTO bets (id, user_id, match_id, selection, amount, odds, status, created_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
            "#,
        )
        .bind(bet.id.0)
        .bind(bet.user_id.0)
        .bind(bet.match_id.0)
        .bind(selection_str)
        .bind(bet.amount.amount_cents)
        .bind(i64::from(bet.locked_odds.value_thousandths))
        .bind(status_str)
        .bind(Utc::now())
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;

        Ok(())
    }

    async fn find_by_id(&self, id: BetId) -> Result<Option<Bet>, DomainError> {
        use sqlx::Row;

        let row = sqlx::query(
            r#"SELECT id, user_id, match_id, selection, amount, odds, status FROM bets WHERE id = $1"#
        )
        .bind(id.0)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_error)?;

        if let Some(r) = row {
            let amount: i64 = r.try_get("amount").map_err(map_sqlx_error)?;
            let odds: i64 = r.try_get("odds").map_err(map_sqlx_error)?;
            let id_uuid: Uuid = r.try_get("id").map_err(map_sqlx_error)?;
            let user_uuid: Uuid = r.try_get("user_id").map_err(map_sqlx_error)?;
            let match_uuid: Uuid = r.try_get("match_id").map_err(map_sqlx_error)?;
            let status_str: String = r.try_get("status").map_err(map_sqlx_error)?;
            let selection_str: String = r.try_get("selection").map_err(map_sqlx_error)?;
            let selection = match selection_str.as_str() {
                "HomeWin" => crate::domain::BetSelection::HomeWin,
                "AwayWin" => crate::domain::BetSelection::AwayWin,
                "Draw" => crate::domain::BetSelection::Draw,
                _ => return Err(DomainError::Internal("Invalid selection".into())),
            };

            let mut bet = Bet::new(
                BetId::from(id_uuid),
                UserId::from(user_uuid),
                MatchId::from(match_uuid),
                selection,
                Money::new(amount),
                Odds::new(
                    odds.try_into()
                        .map_err(|_| DomainError::Internal("Invalid odds".into()))?,
                ),
            );

            use crate::domain::BetStatus;
            bet.status = match status_str.as_str() {
                "ACCEPTED" => BetStatus::Accepted,
                "REJECTED" => BetStatus::Rejected,
                "PENDING" => BetStatus::Pending,
                "WON" => BetStatus::Won,
                "LOST" => BetStatus::Lost,
                _ => return Err(DomainError::Internal("Invalid status".into())),
            };

            Ok(Some(bet))
        } else {
            Ok(None)
        }
    }
}
