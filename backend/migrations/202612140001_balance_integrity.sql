-- Existing installations must reconcile historical data before rollout.
ALTER TABLE users ADD CONSTRAINT nonnegative_balance CHECK (balance >= 0);
ALTER TABLE bets ADD CONSTRAINT valid_stake CHECK (amount > 0 AND odds >= 1000) NOT VALID;
CREATE INDEX bets_user_history ON bets (user_id, created_at DESC, id DESC);
