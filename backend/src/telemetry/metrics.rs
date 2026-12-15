use once_cell::sync::Lazy;
use prometheus::{IntCounter, IntGauge, Registry};

pub static BETTING_API_ACTIVE_WS_CONNECTIONS: Lazy<IntGauge> = Lazy::new(|| {
    IntGauge::new(
        "betting_api_active_ws_connections",
        "Current number of active WebSocket connections",
    )
    .expect("Failed to create metric betting_api_active_ws_connections")
});

pub static BETTING_API_BETS_PLACED_TOTAL: Lazy<IntCounter> = Lazy::new(|| {
    IntCounter::new(
        "betting_api_bets_placed_total",
        "Total bets validated and accepted",
    )
    .expect("Failed to create metric betting_api_bets_placed_total")
});

pub static BETTING_API_BETS_REJECTED_TOTAL: Lazy<IntCounter> = Lazy::new(|| {
    IntCounter::new(
        "betting_api_bets_rejected_total",
        "Total rejected bet submissions",
    )
    .expect("Failed to create metric betting_api_bets_rejected_total")
});

pub fn register_custom_metrics(registry: &Registry) {
    registry
        .register(Box::new(BETTING_API_ACTIVE_WS_CONNECTIONS.clone()))
        .expect("Failed to register the WebSocket connection gauge");
    registry
        .register(Box::new(BETTING_API_BETS_PLACED_TOTAL.clone()))
        .expect("Failed to register the accepted bet counter");
    registry
        .register(Box::new(BETTING_API_BETS_REJECTED_TOTAL.clone()))
        .expect("Failed to register the rejected bet counter");
}
