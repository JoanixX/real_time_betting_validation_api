use crate::domain::ports::{UserRecord, UserRepository};
use crate::domain::DomainError;
use async_trait::async_trait;
use chrono::Utc;
use sqlx::PgPool;

pub struct PostgresUserRepository {
    pool: PgPool,
    initial_balance: i64,
}

impl PostgresUserRepository {
    pub fn new(pool: PgPool, initial_balance: i64) -> Self {
        Self {
            pool,
            initial_balance,
        }
    }
}

fn map_sqlx_error(e: sqlx::Error) -> DomainError {
    match e {
        sqlx::Error::RowNotFound => DomainError::NotFound,
        sqlx::Error::Database(ref db_err) => {
            if db_err.code().is_some_and(|c| c == "23505") {
                DomainError::Duplicate("Email already registered".into())
            } else {
                DomainError::Internal(e.to_string())
            }
        }
        _ => DomainError::Internal(e.to_string()),
    }
}

#[async_trait]
impl UserRepository for PostgresUserRepository {
    async fn save(
        &self,
        id: crate::domain::UserId,
        email: &str,
        password_hash: &str,
        name: &str,
    ) -> Result<(), DomainError> {
        sqlx::query(
            r#"
            INSERT INTO users (id, email, password_hash, name, created_at, balance)
            VALUES ($1, $2, $3, $4, $5, $6)
            "#,
        )
        .bind(id.0)
        .bind(email)
        .bind(password_hash)
        .bind(name)
        .bind(Utc::now())
        .bind(self.initial_balance)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;

        Ok(())
    }

    async fn find_by_email(&self, email: &str) -> Result<Option<UserRecord>, DomainError> {
        use sqlx::Row;

        let row = sqlx::query(r#"SELECT id, password_hash, name FROM users WHERE email = $1"#)
            .bind(email)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_sqlx_error)?;

        Ok(row.map(|r| UserRecord {
            id: r.try_get("id").unwrap(),
            password_hash: r.try_get("password_hash").unwrap(),
            name: r.try_get("name").unwrap_or(None),
        }))
    }

    async fn get_balance(
        &self,
        id: crate::domain::UserId,
    ) -> Result<crate::domain::Money, DomainError> {
        use sqlx::Row;
        let row = sqlx::query(r#"SELECT balance FROM users WHERE id = $1"#)
            .bind(id.0)
            .fetch_one(&self.pool)
            .await
            .map_err(map_sqlx_error)?;

        let balance: i64 = row.try_get("balance").unwrap_or(0);
        Ok(crate::domain::Money::new(balance))
    }
}
