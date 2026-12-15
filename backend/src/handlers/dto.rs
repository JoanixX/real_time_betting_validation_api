use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Deserialize)]
pub struct ValidateBetRequest {
    /// Reuse this per-user key when retrying the same ticket.
    pub request_id: Option<Uuid>,
    pub user_id: Uuid,
    pub match_id: Uuid,
    pub selection: String,
    pub amount: f64,
    pub odds: f64,
}

#[derive(Debug, Serialize)]
pub struct PlaceBetResponse {
    pub bet_id: Uuid,
    pub user_id: Uuid,
    pub match_id: Uuid,
    pub selection: String,
    pub amount: f64,
    pub odds: f64,
    pub status: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateUserRequest {
    pub email: String,
    pub password: String,
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}
