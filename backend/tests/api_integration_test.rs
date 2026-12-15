use betting_validation_api::config::get_configuration;
use betting_validation_api::telemetry::{get_subscriber, init_subscriber};
use betting_validation_api::Application;
use deadpool_redis::redis::AsyncCommands;
use once_cell::sync::Lazy;
use secrecy::ExposeSecret;
use sqlx::PgPool;
use std::time::Duration;
use testcontainers::{runners::AsyncRunner, ImageExt};
use testcontainers_modules::{postgres::Postgres, redis::Redis};

static TRACING: Lazy<()> = Lazy::new(|| {
    let default_filter_level = "info".to_string();
    let subscriber_name = "test".to_string();
    if std::env::var("TEST_LOG").is_ok() {
        let subscriber = get_subscriber(subscriber_name, default_filter_level, std::io::stdout);
        init_subscriber(subscriber);
    } else {
        let subscriber = get_subscriber(subscriber_name, default_filter_level, std::io::sink);
        init_subscriber(subscriber);
    };
});

#[tokio::test]
async fn place_bet_persists_to_postgres_via_redis_streams() {
    Lazy::force(&TRACING);

    let pg_node = Postgres::default()
        .with_tag("15-alpine")
        .start()
        .await
        .unwrap();
    let redis_node = Redis::default().with_tag("7-alpine").start().await.unwrap();

    let db_host = pg_node.get_host().await.unwrap();
    let db_port = pg_node.get_host_port_ipv4(5432).await.unwrap();

    let redis_host = redis_node.get_host().await.unwrap();
    let redis_port = redis_node.get_host_port_ipv4(6379).await.unwrap();

    let mut config = get_configuration().expect("Failed to read base configuration");

    config.database.host = db_host.to_string();
    config.database.require_ssl = false;
    config.redis.connection_url = None;
    config.demo_mode = true;
    config.database.port = db_port;
    config.database.username = "postgres".to_string();
    config.database.password = secrecy::Secret::new("postgres".to_string());
    config.database.database_name = "postgres".to_string();

    config.redis.host = redis_host.to_string();
    config.redis.port = redis_port;
    config.redis.upstash_redis_rest_url = None;
    config.redis.upstash_redis_rest_token = None;

    config.application.port = 0;

    let db_pool = PgPool::connect_with(
        sqlx::postgres::PgConnectOptions::new()
            .host(&config.database.host)
            .port(config.database.port)
            .username(&config.database.username)
            .password(config.database.password.expose_secret())
            .database(&config.database.database_name),
    )
    .await
    .expect("Failed to connect to the PostgreSQL test container");

    sqlx::migrate!("./migrations")
        .run(&db_pool)
        .await
        .expect("Failed to migrate the test database");

    let uri = format!("redis://{redis_host}:{redis_port}");
    let pool = deadpool_redis::Config::from_url(uri)
        .create_pool(Some(deadpool_redis::Runtime::Tokio1))
        .unwrap();
    let mut conn = pool.get().await.unwrap();
    let _: String = conn
        .xadd("bets_stream", "*", &[("invalid", "message")])
        .await
        .unwrap();

    let app = Application::build(config).await.unwrap();
    let base = format!("http://127.0.0.1:{}", app.port());
    let server = tokio::spawn(app.run_until_stopped());
    let client = reqwest::Client::new();
    let credentials =
        serde_json::json!({"email":"test@example.com","password":"test-password","name":"Test"});
    let auth: serde_json::Value = client
        .post(format!("{base}/register"))
        .json(&credentials)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let user = uuid::Uuid::parse_str(auth["user_id"].as_str().unwrap()).unwrap();
    let token = auth["token"].as_str().unwrap();
    let event = "123e4567-e89b-12d3-a456-426614174000";
    let bet = serde_json::json!({"user_id":user,"match_id":event,"selection":"HomeWin","amount":5.0,"odds":1.85});
    let submit = |body: &serde_json::Value| {
        client
            .post(format!("{base}/bets"))
            .bearer_auth(token)
            .json(body)
            .send()
    };
    assert_eq!(
        client
            .post(format!("{base}/bets"))
            .json(&bet)
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    for (field, value, status) in [
        ("amount", serde_json::json!(-1), 400),
        ("amount", serde_json::json!(0), 400),
        ("amount", serde_json::json!(0.001), 400),
        ("amount", serde_json::json!(1000001), 402),
        ("odds", serde_json::json!(1.851), 409),
        ("odds", serde_json::json!(0), 400),
        ("selection", serde_json::json!("bad"), 400),
        ("user_id", serde_json::json!(uuid::Uuid::new_v4()), 403),
        ("match_id", serde_json::json!(uuid::Uuid::new_v4()), 404),
    ] {
        let mut invalid = bet.clone();
        invalid[field] = value;
        assert_eq!(
            submit(&invalid).await.unwrap().status().as_u16(),
            status,
            "{invalid}"
        );
    }
    let key = format!("user:{user}:balance");
    assert_eq!(conn.get::<_, i64>(&key).await.unwrap(), 100_000_000);
    // Freeze persistence to force a result and reconciliation during backlog.
    let mut lock = db_pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE bets IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *lock)
        .await
        .unwrap();
    let mut loss = bet.clone();
    loss["selection"] = serde_json::json!("Draw");
    let mut keyed = bet.clone();
    keyed["request_id"] = serde_json::json!(uuid::Uuid::new_v4());
    let first: serde_json::Value = submit(&keyed).await.unwrap().json().await.unwrap();
    let retry: serde_json::Value = submit(&keyed).await.unwrap().json().await.unwrap();
    assert!(first["bet_id"].is_string());
    assert_eq!(first, retry);
    keyed["amount"] = serde_json::json!(6.0);
    assert_eq!(submit(&keyed).await.unwrap().status(), 409);
    for body in [&bet, &loss] {
        assert_eq!(submit(body).await.unwrap().status(), 201);
    }
    betting_validation_api::infrastructure::workers::reconciliation_job::run_reconciliation(
        &pool, &db_pool,
    )
    .await
    .unwrap();
    assert_eq!(conn.get::<_, i64>(&key).await.unwrap(), 99_998_500);
    for _ in 0..2 {
        let _: String = conn
            .xadd(
                "match_results_stream",
                "*",
                &[("match_id", event), ("result_outcome", "HomeWin")],
            )
            .await
            .unwrap();
    }
    tokio::time::timeout(Duration::from_secs(4), async {
        while !conn
            .exists::<_, bool>(format!("match:{event}:closed"))
            .await
            .unwrap()
        {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(submit(&bet).await.unwrap().status(), 409);
    lock.commit().await.unwrap();
    tokio::time::timeout(Duration::from_secs(15), async {
        while conn.xlen::<_, usize>("match_results_stream").await.unwrap() != 0 {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        conn.xlen::<_, usize>("bets_stream:invalid").await.unwrap(),
        1
    );
    assert_eq!(conn.xlen::<_, usize>("bets_stream").await.unwrap(), 0);
    assert_eq!(conn.get::<_, i64>(&key).await.unwrap(), 100_000_350);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT balance FROM users WHERE id=$1")
            .bind(user)
            .fetch_one(&db_pool)
            .await
            .unwrap(),
        100_000_350
    );
    let rows: Vec<serde_json::Value> = client
        .get(format!("{base}/bets/history"))
        .bearer_auth(token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(rows.iter().filter(|r| r["status"] == "WON").count(), 2);
    assert_eq!(rows.iter().filter(|r| r["status"] == "LOST").count(), 1);

    // Simulate redelivery after the SQL commit. Replaying the original stream
    // record must not reopen the ticket or debit the account a second time.
    let user_string = user.to_string();
    let _: String = conn
        .xadd(
            "bets_stream",
            "*",
            &[
                ("bet_id", first["bet_id"].as_str().unwrap()),
                ("match_id", event),
                ("user_id", user_string.as_str()),
                ("selection", "HomeWin"),
                ("amount", "500"),
                ("odds", "1850"),
            ],
        )
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        while conn.xlen::<_, usize>("bets_stream").await.unwrap() > 0 {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT balance FROM users WHERE id=$1")
            .bind(user)
            .fetch_one(&db_pool)
            .await
            .unwrap(),
        100_000_350
    );

    // A single remaining stake can only be accepted once across concurrent requests.
    let mut large = bet.clone();
    large["match_id"] = serde_json::json!("223e4567-e89b-12d3-a456-426614174000");
    large["odds"] = serde_json::json!(2.1);
    large["amount"] = serde_json::json!(1000003.50);
    let (a, b) = tokio::join!(submit(&large), submit(&large));
    let mut statuses = [a.unwrap().status().as_u16(), b.unwrap().status().as_u16()];
    statuses.sort();
    assert_eq!(statuses, [201, 402]);
    assert_eq!(conn.get::<_, i64>(&key).await.unwrap(), 0);
    let response = client
        .post(format!("{base}/logout"))
        .bearer_auth(token)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 204);
    assert_eq!(submit(&bet).await.unwrap().status(), 401);
    server.abort();
}
