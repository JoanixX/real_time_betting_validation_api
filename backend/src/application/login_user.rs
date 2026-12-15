use crate::domain::ports::{PasswordHasher, UserRepository};
use crate::domain::DomainError;
use std::sync::Arc;
use uuid::Uuid;

pub struct LoginUserUseCase {
    user_repo: Arc<dyn UserRepository>,
    hasher: Arc<dyn PasswordHasher>,
}

#[derive(Debug)]
pub struct LoginResult {
    pub user_id: Uuid,
    pub name: Option<String>,
}

impl LoginUserUseCase {
    pub fn new(user_repo: Arc<dyn UserRepository>, hasher: Arc<dyn PasswordHasher>) -> Self {
        Self { user_repo, hasher }
    }

    pub async fn execute(&self, email: &str, password: &str) -> Result<LoginResult, DomainError> {
        let user = self
            .user_repo
            .find_by_email(email)
            .await?
            .ok_or(DomainError::AuthenticationFailed)?;

        let hasher = self.hasher.clone();
        let password = password.to_owned();
        let is_valid =
            super::password_task(move || hasher.verify(&password, &user.password_hash)).await?;
        if !is_valid {
            return Err(DomainError::AuthenticationFailed);
        }

        tracing::info!(user_id = %user.id, "Sign-in successful");

        Ok(LoginResult {
            user_id: user.id,
            name: user.name,
        })
    }
}
