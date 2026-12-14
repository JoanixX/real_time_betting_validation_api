use crate::infrastructure::workers::reconciliation_job::sync_balances;
use actix_web::{error, web, HttpRequest, HttpResponse};
use redis::AsyncCommands;
use serde_json::{json, Value};
use uuid::Uuid;

pub struct Accounts {
    pub redis: deadpool_redis::Pool,
    pub db: sqlx::PgPool,
}

fn unavailable(e: impl std::fmt::Display) -> actix_web::Error {
    tracing::error!("Account service: {e}");
    error::ErrorServiceUnavailable("Service unavailable")
}

impl Accounts {
    pub async fn seed_demo(&self) -> anyhow::Result<()> {
        let mut conn = self.redis.get().await?;
        for (id, home, away, price) in [
            (
                "123e4567-e89b-12d3-a456-426614174000",
                "Real Madrid",
                "Barcelona",
                1850,
            ),
            (
                "223e4567-e89b-12d3-a456-426614174000",
                "Manchester City",
                "Arsenal",
                2100,
            ),
        ] {
            let _: bool = conn.set_nx(format!("match:{id}:odds"), price).await?;
            let _: bool = conn
                .hset_nx("matches:active", id, json!([home, away]).to_string())
                .await?;
        }
        Ok(())
    }

    pub async fn session(
        &self,
        id: Uuid,
        name: Option<&str>,
        status: &str,
    ) -> actix_web::Result<HttpResponse> {
        sync_balances(&self.redis, &self.db, &[id])
            .await
            .map_err(unavailable)?;
        let token = Uuid::new_v4();
        let mut conn = self.redis.get().await.map_err(unavailable)?;
        let _: () = conn
            .set_ex(format!("session:{token}"), id.to_string(), 3600)
            .await
            .map_err(unavailable)?;
        Ok(HttpResponse::Ok()
            .insert_header(("Cache-Control", "no-store"))
            .json(json!({
                "user_id":id,"token":token,"name":name,"status":status
            })))
    }

    fn token(req: &HttpRequest) -> actix_web::Result<Uuid> {
        let unauthorized = || error::ErrorUnauthorized("Invalid session");
        req.headers()
            .get("Authorization")
            .and_then(|h| h.to_str().ok())
            .and_then(|h| h.strip_prefix("Bearer "))
            .and_then(|s| Uuid::parse_str(s).ok())
            .ok_or_else(unauthorized)
    }

    pub async fn identify(&self, req: &HttpRequest) -> actix_web::Result<Uuid> {
        let token = Self::token(req)?;
        let mut conn = self.redis.get().await.map_err(unavailable)?;
        let id: Option<String> = conn
            .get(format!("session:{token}"))
            .await
            .map_err(unavailable)?;
        id.and_then(|s| s.parse().ok())
            .ok_or_else(|| error::ErrorUnauthorized("Invalid session"))
    }
}

pub async fn profile(
    accounts: web::Data<Accounts>,
    req: HttpRequest,
) -> actix_web::Result<HttpResponse> {
    let id = accounts.identify(&req).await?;
    let (email, name, created_at) = sqlx::query_as::<
        _,
        (String, String, chrono::DateTime<chrono::Utc>),
    >("SELECT email,name,created_at FROM users WHERE id=$1")
    .bind(id)
    .fetch_one(&accounts.db)
    .await
    .map_err(unavailable)?;
    let mut conn = accounts.redis.get().await.map_err(unavailable)?;
    let balance: i64 = conn
        .get(format!("user:{id}:balance"))
        .await
        .map_err(unavailable)?;
    Ok(HttpResponse::Ok()
        .insert_header(("Cache-Control", "no-store"))
        .json(json!({
            "id":id,"email":email,"name":name,"created_at":created_at,"balance_cents":balance
        })))
}

pub async fn matches(accounts: web::Data<Accounts>) -> actix_web::Result<HttpResponse> {
    let mut conn = accounts.redis.get().await.map_err(unavailable)?;
    let names: Vec<(String, String)> = conn.hgetall("matches:active").await.map_err(unavailable)?;
    let mut rows = Vec::new();
    for (id, teams) in names {
        let (home, away): (String, String) = serde_json::from_str(&teams).map_err(unavailable)?;
        let (price, closed): (Option<u32>, Option<String>) = conn
            .mget(&[format!("match:{id}:odds"), format!("match:{id}:closed")][..])
            .await
            .map_err(unavailable)?;
        if let (Some(price), None) = (price, closed) {
            rows.push(json!({"id":id,"home_team":home,"away_team":away,"odds":price as f64/1000.0,"status":"InPlay"}));
        }
    }
    Ok(HttpResponse::Ok().json(rows))
}

pub async fn history(
    accounts: web::Data<Accounts>,
    req: HttpRequest,
) -> actix_web::Result<HttpResponse> {
    let id = accounts.identify(&req).await?;
    let mut rows = sqlx::query_scalar::<_, Value>(
        "SELECT to_jsonb(b) FROM (
        SELECT id AS bet_id,user_id,match_id,selection,amount,odds,status,created_at
        FROM bets WHERE user_id=$1 ORDER BY created_at DESC,id DESC LIMIT 100) b",
    )
    .bind(id)
    .fetch_all(&accounts.db)
    .await
    .map_err(unavailable)?;
    let mut conn = accounts.redis.get().await.map_err(unavailable)?;
    let names: std::collections::HashMap<String, String> =
        conn.hgetall("matches:active").await.map_err(unavailable)?;
    for row in &mut rows {
        let event = row["match_id"].as_str().unwrap_or_default();
        let (home, away) = names
            .get(event)
            .and_then(|s| serde_json::from_str::<(String, String)>(s).ok())
            .unwrap_or_else(|| (event.to_owned(), "—".into()));
        row["home_team"] = json!(home);
        row["away_team"] = json!(away);
    }
    Ok(HttpResponse::Ok()
        .insert_header(("Cache-Control", "no-store"))
        .json(rows))
}

pub async fn logout(
    accounts: web::Data<Accounts>,
    req: HttpRequest,
) -> actix_web::Result<HttpResponse> {
    let token = Accounts::token(&req)?;
    let mut conn = accounts.redis.get().await.map_err(unavailable)?;
    let _: usize = conn
        .del(format!("session:{token}"))
        .await
        .map_err(unavailable)?;
    Ok(HttpResponse::NoContent().finish())
}
