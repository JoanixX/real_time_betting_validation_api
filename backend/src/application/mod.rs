pub mod login_user;
pub mod place_bet;
pub mod register_user;

pub use login_user::LoginUserUseCase;
pub use place_bet::PlaceBetUseCase;
pub use register_user::RegisterUserUseCase;

// Argon2 is CPU and memory intensive. Bound simultaneous hashes across all
// Actix workers, and never block a worker that also drives Redis connections.
async fn password_task<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, crate::domain::DomainError> + Send + 'static,
) -> Result<T, crate::domain::DomainError> {
    use crate::domain::DomainError;
    static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);
    let slot = SLOTS.try_acquire().map_err(|_| DomainError::Busy)?;
    tokio::task::spawn_blocking(move || {
        let _slot = slot;
        work()
    })
    .await
    .map_err(|e| DomainError::Internal(e.to_string()))?
}
