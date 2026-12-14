use futures_util::StreamExt;
use serde::Deserialize;
use std::time::Duration;
use tokio::time::sleep;

use crate::domain::MatchId;
use crate::handlers::ws::manager::ConnectionManager;

#[derive(Deserialize, Debug)]
struct OddsUpdatePayload {
    match_id: String,
    new_odds: String,
}

pub fn spawn_redis_pubsub_worker(redis_url: String, manager: ConnectionManager) {
    tokio::spawn(async move {
        loop {
            tracing::info!("Connecting to Redis Pub/Sub");

            match connect_and_listen(&redis_url, &manager).await {
                Ok(_) => {
                    tracing::warn!("Pub/sub disconnected");
                    sleep(Duration::from_secs(5)).await;
                }
                Err(e) => {
                    tracing::error!("Redis Pub/Sub failed ({}). Retrying in five seconds", e);
                    sleep(Duration::from_secs(5)).await;
                }
            }
        }
    });
}

async fn connect_and_listen(redis_url: &str, manager: &ConnectionManager) -> anyhow::Result<()> {
    let client = redis::Client::open(redis_url)?;
    let mut pubsub = client.get_async_pubsub().await?;
    pubsub.subscribe("odds_updates").await?;

    tracing::info!("Listening for price changes on odds_updates");

    let mut stream = pubsub.into_on_message();

    while let Some(msg) = stream.next().await {
        match msg.get_payload::<String>() {
            Ok(payload_str) => match serde_json::from_str::<OddsUpdatePayload>(&payload_str) {
                Ok(payload) => {
                    if let Ok(parsed_uuid) = uuid::Uuid::parse_str(&payload.match_id) {
                        tracing::debug!(
                            "Match {} received new odds {}",
                            payload.match_id,
                            payload.new_odds
                        );

                        manager.broadcast_odds_update(MatchId(parsed_uuid), &payload.new_odds);
                    } else {
                        tracing::warn!("Ignoring invalid match ID '{}'", payload.match_id);
                    }
                }
                Err(e) => {
                    tracing::warn!("Invalid Pub/Sub JSON ({}): {}", payload_str, e);
                }
            },
            Err(e) => {
                tracing::error!("Failed to read Pub/Sub payload: {}", e);
            }
        }
    }
    Ok(())
}
