use super::dto::{PlaceBetResponse, ValidateBetRequest};
use crate::application::PlaceBetUseCase;
use crate::domain::{Bet, BetId, MatchId, Money, Odds, UserId};
use crate::telemetry::metrics::{BETTING_API_BETS_PLACED_TOTAL, BETTING_API_BETS_REJECTED_TOTAL};
use actix_web::{web, HttpResponse};
use uuid::Uuid;

#[tracing::instrument(
    name = "Validating a bet",
    skip_all,
    fields(
        user_id = %item.user_id,
        match_id = %item.match_id
    )
)]
pub async fn validate_bet(
    req: actix_web::HttpRequest,
    accounts: web::Data<super::account::Accounts>,
    item: web::Json<ValidateBetRequest>,
    use_case: web::Data<PlaceBetUseCase>,
) -> HttpResponse {
    match accounts.identify(&req).await {
        Ok(id) if id == item.user_id => (),
        Ok(_) => return HttpResponse::Forbidden().finish(),
        Err(e) => return e.error_response(),
    }
    let bet_id = BetId::from(Uuid::new_v4());
    let user_id = UserId::from(item.user_id);
    let match_id = MatchId::from(item.match_id);

    let selection = match item.selection.as_str() {
        "HomeWin" => crate::domain::BetSelection::HomeWin,
        "AwayWin" => crate::domain::BetSelection::AwayWin,
        "Draw" => crate::domain::BetSelection::Draw,
        _ => return HttpResponse::BadRequest().json("Invalid selection"),
    };

    let amount = Money::from_decimal(item.amount);
    let odds = Odds::from_decimal(item.odds);

    if !amount.is_positive()
        || amount.to_decimal() != item.amount
        || odds.value_thousandths < 1000
        || odds.to_decimal() != item.odds
        || amount.amount_cents > 9_007_199_254_740_991
        || i128::from(amount.amount_cents) * i128::from(odds.value_thousandths) / 1000
            > i128::from(i64::MAX)
    {
        BETTING_API_BETS_REJECTED_TOTAL.inc();
        return crate::errors::domain_error_to_response(crate::domain::DomainError::Validation(
            "Enter a positive stake with up to two decimals and odds of at least 1 with up to three decimals".into(),
        ));
    }
    let bet = Bet::new(bet_id, user_id, match_id, selection, amount, odds);

    match use_case.execute(bet, item.request_id).await {
        Ok(result) => {
            if !result.replayed {
                BETTING_API_BETS_PLACED_TOTAL.inc();
            }

            HttpResponse::Created().json(PlaceBetResponse {
                bet_id: result.bet.id.0,
                user_id: result.bet.user_id.0,
                match_id: result.bet.match_id.0,
                selection: result.bet.selection.as_str().to_string(),
                amount: result.bet.amount.to_decimal(),
                odds: result.bet.locked_odds.to_decimal(),
                status: result.bet.status.as_str().to_string(),
            })
        }
        Err(e) => {
            BETTING_API_BETS_REJECTED_TOTAL.inc();
            crate::errors::domain_error_to_response(e)
        }
    }
}
