use deadpool_redis::Pool as RedisPool;
use sqlx::PgPool;
use tokio_cron_scheduler::{Job, JobScheduler};
use tracing::{error, info};
use uuid::Uuid;

const BATCH_SIZE: i64 = 1000;

pub async fn start_reconciliation_scheduler(
    cron_expression: &str,
    redis_pool: RedisPool,
    db_pool: PgPool,
) -> Result<JobScheduler, anyhow::Error> {
    let sched = JobScheduler::new().await?;

    let cron_expr = cron_expression.to_string();
    let rp = redis_pool.clone();
    let dp = db_pool.clone();

    let job = Job::new_async(cron_expr.as_str(), move |_uuid, _lock| {
        let redis_pool = rp.clone();
        let db_pool = dp.clone();
        Box::pin(async move {
            info!("Starting balance reconciliation");
            if let Err(e) = run_reconciliation(&redis_pool, &db_pool).await {
                error!("Balance reconciliation failed: {:?}", e);
            }
        })
    })?;

    sched.add(job).await?;
    sched.start().await?;

    info!("Scheduled balance reconciliation using {}", cron_expression);
    Ok(sched)
}

// Hold a share lock until Redis has checked the pending set. Otherwise a debit
// could commit and be acknowledged between our SELECT and a stale SET.
pub async fn sync_balances(pool: &RedisPool, db: &PgPool, ids: &[Uuid]) -> anyhow::Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let mut conn = pool.get().await?;
    let mut tx = db.begin().await?;
    let rows = sqlx::query_as::<_, (Uuid, i64)>(
        "SELECT id,balance FROM users WHERE id=ANY($1) ORDER BY id FOR SHARE",
    )
    .bind(ids)
    .fetch_all(&mut *tx)
    .await?;
    let mut pipe = redis::pipe();
    for (user, balance) in rows {
        pipe.cmd("EVAL")
            .arg(
                r#"
            if redis.call('SCARD',KEYS[1]) == 0 and redis.call('GET',KEYS[2]) ~= ARGV[1] then
                redis.call('SET',KEYS[2],ARGV[1])
            end
            return 1
        "#,
            )
            .arg(2)
            .arg(format!("user:{user}:pending"))
            .arg(format!("user:{user}:balance"))
            .arg(balance)
            .ignore();
    }
    tokio::time::timeout(
        std::time::Duration::from_secs(3),
        pipe.query_async::<()>(&mut *conn),
    )
    .await??;
    tx.commit().await?;
    Ok(())
}

pub async fn run_reconciliation(pool: &RedisPool, db: &PgPool) -> anyhow::Result<()> {
    let mut last = Uuid::nil();
    loop {
        let ids =
            sqlx::query_scalar::<_, Uuid>("SELECT id FROM users WHERE id>$1 ORDER BY id LIMIT $2")
                .bind(last)
                .bind(BATCH_SIZE)
                .fetch_all(db)
                .await?;
        sync_balances(pool, db, &ids).await?;
        if ids.len() < BATCH_SIZE as usize {
            return Ok(());
        }
        last = ids[ids.len() - 1];
    }
}
