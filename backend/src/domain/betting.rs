use super::errors::DomainError;
use super::models::{Bet, MatchStatus, SportMatch};
use super::money::Money;

/// Reference rules for a snapshot. Redis checks live state during placement.
pub trait BetValidationPolicy: Send + Sync {
    fn validate(
        &self,
        bet: &Bet,
        match_info: &SportMatch,
        user_balance: &Money,
    ) -> Result<(), DomainError>;
}

pub struct StandardBetValidationPolicy;

impl StandardBetValidationPolicy {
    pub fn new() -> Self {
        Self
    }

    fn check_match_active(&self, sport_match: &SportMatch) -> Result<(), DomainError> {
        if sport_match.status != MatchStatus::InPlay {
            return Err(DomainError::MatchNotActive {
                match_id: sport_match.id,
                status: sport_match.status.clone(),
            });
        }
        Ok(())
    }

    fn check_sufficient_funds(
        &self,
        bet_amount: &Money,
        user_balance: &Money,
    ) -> Result<(), DomainError> {
        if !bet_amount.is_positive() {
            return Err(DomainError::InvalidAmount(
                "The stake must be positive".to_string(),
            ));
        }

        if bet_amount > user_balance {
            return Err(DomainError::InsufficientFunds {
                available: *user_balance,
                required: *bet_amount,
            });
        }
        Ok(())
    }

    fn check_odds_match(
        &self,
        requested_odds: &super::models::Odds,
        current_odds: &super::models::Odds,
    ) -> Result<(), DomainError> {
        if requested_odds != current_odds {
            return Err(DomainError::OddsChanged {
                requested: *requested_odds,
                current: *current_odds,
            });
        }
        Ok(())
    }
}

impl Default for StandardBetValidationPolicy {
    fn default() -> Self {
        Self::new()
    }
}

impl BetValidationPolicy for StandardBetValidationPolicy {
    fn validate(
        &self,
        bet: &Bet,
        match_info: &SportMatch,
        user_balance: &Money,
    ) -> Result<(), DomainError> {
        self.check_sufficient_funds(&bet.amount, user_balance)?;

        self.check_match_active(match_info)?;

        self.check_odds_match(&bet.locked_odds, &match_info.current_odds)?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::models::{BetId, BetSelection, MatchId, Odds, UserId};
    use uuid::Uuid;

    fn setup_valid_bet_scenario() -> (Bet, SportMatch, Money) {
        let match_id = MatchId::from(Uuid::new_v4());
        let current_odds = Odds::new(2500); // 2.50

        let sport_match = SportMatch {
            id: match_id,
            status: MatchStatus::InPlay,
            current_odds,
        };

        let bet_amount = Money::new(1000); // 10.00
        let user_balance = Money::new(5000); // 50.00

        let bet = Bet::new(
            BetId::from(Uuid::new_v4()),
            UserId::from(Uuid::new_v4()),
            match_id,
            BetSelection::HomeWin,
            bet_amount,
            current_odds,
        );

        (bet, sport_match, user_balance)
    }

    #[test]
    fn test_valid_bet_passes_all_checks() {
        let policy = StandardBetValidationPolicy::new();
        let (bet, match_info, balance) = setup_valid_bet_scenario();

        assert!(policy.validate(&bet, &match_info, &balance).is_ok());
    }

    #[test]
    fn test_invalid_amount_is_rejected() {
        let policy = StandardBetValidationPolicy::new();
        let (mut bet, match_info, balance) = setup_valid_bet_scenario();

        bet.amount = Money::new(0);
        let result = policy.validate(&bet, &match_info, &balance);
        assert!(matches!(result, Err(DomainError::InvalidAmount(_))));

        bet.amount = Money::new(-100);
        let result = policy.validate(&bet, &match_info, &balance);
        assert!(matches!(result, Err(DomainError::InvalidAmount(_))));
    }

    #[test]
    fn test_insufficient_funds_is_rejected() {
        let policy = StandardBetValidationPolicy::new();
        let (bet, match_info, _) = setup_valid_bet_scenario();

        let balance = Money::new(500);

        let result = policy.validate(&bet, &match_info, &balance);

        match result {
            Err(DomainError::InsufficientFunds {
                available,
                required,
            }) => {
                assert_eq!(available.amount_cents, 500);
                assert_eq!(required.amount_cents, 1000);
            }
            _ => panic!("Expected InsufficientFunds"),
        }
    }

    #[test]
    fn test_internal_match_status_is_rejected() {
        let policy = StandardBetValidationPolicy::new();
        let (bet, mut match_info, balance) = setup_valid_bet_scenario();

        let invalid_statuses = vec![
            MatchStatus::NotStarted,
            MatchStatus::Finished,
            MatchStatus::Suspended,
        ];

        for status in invalid_statuses {
            match_info.status = status;
            let result = policy.validate(&bet, &match_info, &balance);
            assert!(matches!(result, Err(DomainError::MatchNotActive { .. })));
        }
    }

    #[test]
    fn test_odds_changed_is_rejected() {
        let policy = StandardBetValidationPolicy::new();
        let (mut bet, match_info, balance) = setup_valid_bet_scenario();

        bet.locked_odds = Odds::new(2600); // 2.60 != 2.50

        let result = policy.validate(&bet, &match_info, &balance);

        match result {
            Err(DomainError::OddsChanged { requested, current }) => {
                assert_eq!(requested.value_thousandths, 2600);
                assert_eq!(current.value_thousandths, 2500);
            }
            _ => panic!("Expected OddsChanged"),
        }
    }
}
