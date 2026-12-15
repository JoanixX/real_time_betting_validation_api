use crate::domain::DomainError;
use actix_web::HttpResponse;

pub fn domain_error_to_response(error: DomainError) -> HttpResponse {
    match error {
        DomainError::Busy => HttpResponse::TooManyRequests()
            .insert_header(("Retry-After", "1"))
            .json(serde_json::json!({"error":"Try again in one second"})),
        DomainError::Validation(msg) => HttpResponse::BadRequest().json(serde_json::json!({
            "error": "Validation error",
            "message": msg
        })),
        DomainError::InsufficientFunds {
            available,
            required,
        } => HttpResponse::PaymentRequired().json(serde_json::json!({
            "error": "Insufficient funds",
            "available_cents": available.amount_cents,
            "required_cents": required.amount_cents
        })),
        DomainError::MatchNotActive { match_id, status } => {
            HttpResponse::Conflict().json(serde_json::json!({
                "error": "Betting is closed for this match",
                "match_id": match_id.0.to_string(),
                "current_status": format!("{:?}", status)
            }))
        }
        DomainError::OddsChanged { requested, current } => {
            HttpResponse::Conflict().json(serde_json::json!({
                "error": "Odds have changed",
                "requested_odds": requested.to_decimal(),
                "current_odds": current.to_decimal()
            }))
        }
        DomainError::InvalidAmount(msg) => HttpResponse::BadRequest().json(serde_json::json!({
            "error": "Invalid stake",
            "message": msg
        })),
        DomainError::NotFound => HttpResponse::NotFound().json(serde_json::json!({
            "error": "Not found"
        })),
        DomainError::AuthenticationFailed => HttpResponse::Unauthorized().json(serde_json::json!({
            "error": "Invalid credentials"
        })),
        DomainError::Duplicate(msg) => HttpResponse::Conflict().json(serde_json::json!({
            "error": "Duplicate record",
            "message": msg
        })),
        DomainError::Internal(msg) => {
            tracing::error!("Internal error: {}", msg);
            HttpResponse::InternalServerError().json(serde_json::json!({
                "error": "Internal server error"
            }))
        }
        DomainError::InfrastructureError(msg) => {
            tracing::error!("Infrastructure error: {}", msg);
            HttpResponse::InternalServerError().json(serde_json::json!({
                "error": "Unable to process this transaction"
            }))
        }
    }
}
