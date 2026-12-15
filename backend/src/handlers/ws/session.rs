use actix_ws::{Message, Session};
use futures_util::StreamExt as _;
use std::time::{Duration, Instant};
use tokio::{sync::mpsc, time};

use super::manager::{ConnectionManager, WsMessage};
use crate::domain::UserId;

const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(10);
const CLIENT_TIMEOUT: Duration = Duration::from_secs(20);

pub async fn ws_session_loop(
    user_id: UserId,
    mut session: Session,
    mut msg_stream: actix_ws::MessageStream,
    manager: ConnectionManager,
    mut rx: mpsc::Receiver<WsMessage>,
) {
    let mut last_heartbeat = Instant::now();
    let mut interval = time::interval(HEARTBEAT_INTERVAL);

    loop {
        tokio::select! {
            _ = interval.tick() => {
                if Instant::now().duration_since(last_heartbeat) > CLIENT_TIMEOUT {
                    tracing::debug!("Closing inactive WebSocket connection {}", user_id);
                    break;
                }

                if session.ping(b"").await.is_err() {
                    break;
                }
            }

            Some(Ok(msg)) = msg_stream.next() => {
                match msg {
                    Message::Ping(bytes) => {
                        last_heartbeat = Instant::now();
                        let _ = session.pong(&bytes).await;
                    }
                    Message::Pong(_) => {
                        last_heartbeat = Instant::now();
                    }
                    Message::Text(text) => {
                        let text_str = text.trim();
                        if text_str == "ping" {
                            last_heartbeat = Instant::now();
                            let _ = session.text("pong").await;
                        } else if let Some(match_id_str) = text_str.strip_prefix("SUB:") {
                            if let Ok(parsed_uuid) = uuid::Uuid::parse_str(match_id_str) {
                                manager.subscribe_to_match(&user_id, crate::domain::MatchId(parsed_uuid));
                                let _ = session.text(format!("SUBSCRIBED {parsed_uuid}")).await;
                            }
                        } else if let Some(match_id_str) = text_str.strip_prefix("UNSUB:") {
                            if let Ok(parsed_uuid) = uuid::Uuid::parse_str(match_id_str) {
                                manager.unsubscribe_from_match(&user_id, &crate::domain::MatchId(parsed_uuid));
                                let _ = session.text(format!("UNSUBSCRIBED {parsed_uuid}")).await;
                            }
                        }
                    }
                    Message::Binary(_) => {
                        tracing::debug!("Unsupported binary message from {}", user_id);
                    }
                    Message::Close(reason) => {
                        tracing::debug!("WebSocket closed by client {}: {:?}", user_id, reason);
                        break;
                    }
                    Message::Continuation(_) => {
                        break;
                    }
                    Message::Nop => {}
                }
            }

            message = rx.recv() => {
                let Some(internal_msg) = message else {break};
                match internal_msg {
                    WsMessage::OddsUpdate { match_id, odds } => {
                        let payload = serde_json::json!({
                            "type": "ODDS_UPDATE",
                            "match_id": match_id.0.to_string(),
                            "odds": odds
                        });
                        if session.text(payload.to_string()).await.is_err() {
                            break;
                        }
                    }
                    WsMessage::Disconnect => {
                        break;
                    }
                }
            }
        }
    }

    manager.remove_client(&user_id);
    let _ = session.close(None).await;
}
