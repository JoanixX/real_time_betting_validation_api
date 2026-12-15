use crate::domain::{MatchId, UserId};
use crate::telemetry::metrics::BETTING_API_ACTIVE_WS_CONNECTIONS;
use dashmap::DashMap;
use std::sync::Arc;
use tokio::sync::mpsc;

#[derive(Debug, Clone)]
pub enum WsMessage {
    OddsUpdate { match_id: MatchId, odds: String },
    Disconnect,
}

pub struct SessionState {
    pub sender: mpsc::Sender<WsMessage>,
    pub subscriptions: dashmap::DashSet<MatchId>,
}

#[derive(Clone)]
pub struct ConnectionManager {
    sessions: Arc<DashMap<UserId, SessionState>>,
}

impl ConnectionManager {
    pub fn new() -> Self {
        Self {
            sessions: Arc::new(DashMap::new()),
        }
    }

    pub fn add_client(
        &self,
        user_id: UserId,
        sender: mpsc::Sender<WsMessage>,
    ) -> WsConnectionMetricsGuard {
        self.sessions.insert(
            user_id,
            SessionState {
                sender,
                subscriptions: dashmap::DashSet::new(),
            },
        );
        tracing::debug!("WebSocket {} connected", user_id);
        WsConnectionMetricsGuard::new()
    }

    pub fn remove_client(&self, user_id: &UserId) {
        if self.sessions.remove(user_id).is_some() {
            tracing::debug!("Removed disconnected WebSocket {}", user_id);
        }
    }

    pub fn subscribe_to_match(&self, user_id: &UserId, match_id: MatchId) {
        if let Some(session) = self.sessions.get(user_id) {
            session.subscriptions.insert(match_id);
            tracing::debug!("WebSocket {} subscribed to match {}", user_id, match_id);
        }
    }

    pub fn unsubscribe_from_match(&self, user_id: &UserId, match_id: &MatchId) {
        if let Some(session) = self.sessions.get(user_id) {
            session.subscriptions.remove(match_id);
        }
    }

    pub fn broadcast_odds_update(&self, match_id: MatchId, new_odds: &str) {
        let msg = WsMessage::OddsUpdate {
            match_id,
            odds: new_odds.to_string(),
        };

        let mut disconnected_users = Vec::new();

        for entry in self.sessions.iter() {
            let user_id = entry.key();
            let session = entry.value();

            if session.subscriptions.contains(&match_id)
                && session.sender.try_send(msg.clone()).is_err()
            {
                disconnected_users.push(*user_id);
            }
        }

        for dead_user in disconnected_users {
            self.remove_client(&dead_user);
        }
    }
}

impl Default for ConnectionManager {
    fn default() -> Self {
        Self::new()
    }
}

pub struct WsConnectionMetricsGuard;

impl WsConnectionMetricsGuard {
    pub fn new() -> Self {
        BETTING_API_ACTIVE_WS_CONNECTIONS.inc();
        Self
    }
}

impl Default for WsConnectionMetricsGuard {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for WsConnectionMetricsGuard {
    fn drop(&mut self) {
        BETTING_API_ACTIVE_WS_CONNECTIONS.dec();
    }
}
