use super::{reconciliation_job::sync_balances, Consumer};
use deadpool_redis::Pool;
use redis::{streams::StreamId, AsyncCommands};
use sqlx::PgPool;
use uuid::Uuid;

pub fn spawn_settlement_worker(pool: Pool, db: PgPool) {
    tokio::spawn(async move {
        let mut consumer = Consumer::new("match_results_stream", "settlement_cg");
        loop {
            match consumer.next(&pool).await {
                Ok(entries) => {
                    for entry in entries {
                        if let Err(e) = settle(&consumer, &pool, &db, &entry).await {
                            tracing::error!("Settlement failed, leaving {} pending: {e}", entry.id);
                        }
                    }
                }
                Err(e) => {
                    tracing::error!("Result stream unavailable: {e}");
                    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                }
            }
        }
    });
}

async fn settle(
    consumer: &Consumer,
    pool: &Pool,
    db: &PgPool,
    entry: &StreamId,
) -> anyhow::Result<()> {
    let event = entry
        .get::<String>("match_id")
        .and_then(|s| Uuid::parse_str(&s).ok());
    let outcome = entry.get::<String>("result_outcome").unwrap_or_default();
    let Some(event) = event.filter(|_| matches!(outcome.as_str(), "HomeWin" | "Draw" | "AwayWin"))
    else {
        return consumer.quarantine(pool, entry).await;
    };
    let mut conn = pool.get().await?;
    // Closing and reading pending happen in this order. Once closed, the
    // placement script cannot add another ticket. First result wins on replay.
    let key = format!("match:{event}:closed");
    let _: bool = conn.set_nx(&key, outcome).await?;
    let pending: usize = conn.scard(format!("match:{event}:pending")).await?;
    if pending > 0 {
        return Ok(());
    }
    let winner: String = conn.get(&key).await?;
    drop(conn);

    // Numeric multiplication avoids intermediate BIGINT overflow. Round down
    // per ticket, then aggregate all wins before updating each user once.
    sqlx::query(
        r#"
        WITH processed AS (
            INSERT INTO processed_match_results(match_id) VALUES($1)
            ON CONFLICT DO NOTHING RETURNING match_id
        ), settled AS (
            UPDATE bets SET status=CASE WHEN selection=$2 THEN 'WON' ELSE 'LOST' END
            WHERE match_id IN (SELECT match_id FROM processed) AND status='ACCEPTED'
            RETURNING user_id,amount,odds,status
        ), payouts AS (
            SELECT user_id, sum(trunc(amount::numeric*odds/1000))::bigint AS gain
            FROM settled WHERE status='WON' GROUP BY user_id
        )
        UPDATE users SET balance=balance+p.gain FROM payouts p WHERE users.id=p.user_id
    "#,
    )
    .bind(event)
    .bind(winner)
    .execute(db)
    .await?;

    // Retry this projection even when SQL already processed the result.
    let users = sqlx::query_scalar::<_, Uuid>(
        "SELECT DISTINCT user_id FROM bets WHERE match_id=$1 AND status='WON'",
    )
    .bind(event)
    .fetch_all(db)
    .await?;
    for batch in users.chunks(1000) {
        sync_balances(pool, db, batch).await?;
    }
    let mut conn = pool.get().await?;
    let mut pipe = redis::pipe();
    pipe.atomic();
    consumer.ack(&mut pipe, entry);
    pipe.query_async::<()>(&mut *conn).await?;
    Ok(())
}
