use super::Consumer;
use deadpool_redis::Pool;
use redis::streams::StreamId;
use sqlx::PgPool;
use uuid::Uuid;

pub fn spawn_bet_persister_worker(pool: Pool, db: PgPool) {
    tokio::spawn(async move {
        let mut consumer = Consumer::new("bets_stream", "bets_cg");
        loop {
            if let Err(e) = persist_batch(&mut consumer, &pool, &db).await {
                tracing::error!("Bet persistence failed, leaving entries pending: {e}");
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            }
        }
    });
}

struct Ticket {
    id: Uuid,
    user: Uuid,
    event: Uuid,
    selection: String,
    amount: i64,
    odds: i64,
}

impl Ticket {
    fn parse(entry: &StreamId) -> Option<Self> {
        let t = Self {
            id: entry.get::<String>("bet_id")?.parse().ok()?,
            user: entry.get::<String>("user_id")?.parse().ok()?,
            event: entry.get::<String>("match_id")?.parse().ok()?,
            selection: entry.get("selection")?,
            amount: entry.get("amount")?,
            odds: entry.get("odds")?,
        };
        (t.amount > 0
            && t.odds >= 1000
            && matches!(t.selection.as_str(), "HomeWin" | "AwayWin" | "Draw"))
        .then_some(t)
    }
}

async fn persist_batch(consumer: &mut Consumer, pool: &Pool, db: &PgPool) -> anyhow::Result<()> {
    let mut tickets = Vec::new();
    for entry in consumer.next(pool).await? {
        if let Some(ticket) = Ticket::parse(&entry) {
            tickets.push((entry, ticket));
        } else {
            consumer.quarantine(pool, &entry).await?;
        }
    }
    if tickets.is_empty() {
        return Ok(());
    }
    // Isolate bad rows without starving unrelated users in the same batch.
    if let Err(e) = insert(db, &tickets).await {
        if !constraint_error(&e) {
            return Err(e.into());
        }
        let mut valid = Vec::new();
        for ticket in tickets {
            match insert(db, std::slice::from_ref(&ticket)).await {
                Ok(()) => valid.push(ticket),
                Err(e)
                    if e.as_database_error()
                        .is_some_and(|d| d.is_foreign_key_violation()) =>
                {
                    consumer.quarantine(pool, &ticket.0).await?;
                }
                Err(e) => tracing::error!(id = ticket.0.id, "Debit left pending: {e}"),
            }
        }
        tickets = valid;
        if tickets.is_empty() {
            return Ok(());
        }
    }
    let mut conn = pool.get().await?;
    let mut pipe = redis::pipe();
    pipe.atomic();
    for (entry, t) in tickets {
        let id = t.id.to_string();
        pipe.srem(format!("user:{}:pending", t.user), &id)
            .ignore()
            .srem(format!("match:{}:pending", t.event), &id)
            .ignore();
        consumer.ack(&mut pipe, &entry);
    }
    pipe.query_async::<()>(&mut *conn).await?;
    Ok(())
}

fn constraint_error(e: &sqlx::Error) -> bool {
    e.as_database_error()
        .is_some_and(|d| d.is_foreign_key_violation() || d.is_check_violation())
}

async fn insert(db: &PgPool, tickets: &[(StreamId, Ticket)]) -> Result<(), sqlx::Error> {
    // RETURNING makes the debit conditional on a new ticket, including when a
    // process crashed between SQL commit and Redis acknowledgement.
    let mut query = sqlx::QueryBuilder::new(
        "WITH inserted AS (INSERT INTO bets (id,user_id,match_id,selection,amount,odds,status) ",
    );
    query.push_values(tickets, |mut row, (_, t)| {
        row.push_bind(t.id)
            .push_bind(t.user)
            .push_bind(t.event)
            .push_bind(&t.selection)
            .push_bind(t.amount)
            .push_bind(t.odds)
            .push("'ACCEPTED'");
    });
    query.push(
        " ON CONFLICT(id) DO NOTHING RETURNING user_id,amount)
        UPDATE users SET balance=balance-d.total
        FROM (SELECT user_id,sum(amount)::bigint AS total FROM inserted GROUP BY user_id) d
        WHERE users.id=d.user_id",
    );
    query.build().execute(db).await?;

    Ok(())
}
