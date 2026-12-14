use crate::config::DatabaseSettings;
use secrecy::ExposeSecret;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions, PgSslMode};
use sqlx::PgPool;

pub async fn build_connection_pool(
    configuration: &DatabaseSettings,
) -> Result<PgPool, sqlx::Error> {
    let pool = PgPoolOptions::new()
        .acquire_timeout(std::time::Duration::from_secs(30))
        .max_connections(20)
        .min_connections(0)
        .idle_timeout(std::time::Duration::from_secs(30))
        .max_lifetime(std::time::Duration::from_secs(1800))
        .connect_with(
            PgConnectOptions::new()
                .host(&configuration.host)
                .port(configuration.port)
                .username(&configuration.username)
                .password(configuration.password.expose_secret())
                .database(&configuration.database_name)
                .ssl_mode(if configuration.require_ssl {
                    PgSslMode::VerifyFull
                } else {
                    PgSslMode::Prefer
                }),
        )
        .await?;
    sqlx::migrate!("./migrations").run(&pool).await?;
    Ok(pool)
}
