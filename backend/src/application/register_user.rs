use crate::domain::ports::{PasswordHasher, UserRepository};
use crate::domain::DomainError;
use std::sync::Arc;
use uuid::Uuid;

pub struct RegisterUserUseCase {
    user_repo: Arc<dyn UserRepository>,
    hasher: Arc<dyn PasswordHasher>,
}

#[derive(Debug)]
pub struct RegisterResult {
    pub user_id: Uuid,
}

impl RegisterUserUseCase {
    pub fn new(user_repo: Arc<dyn UserRepository>, hasher: Arc<dyn PasswordHasher>) -> Self {
        Self { user_repo, hasher }
    }

    pub async fn execute(
        &self,
        email: &str,
        password: &str,
        name: &str,
    ) -> Result<RegisterResult, DomainError> {
        if email.is_empty() || !email.contains('@') {
            return Err(DomainError::Validation("Invalid email".to_string()));
        }
        if password.len() < 8 {
            return Err(DomainError::Validation(
                "Passwords require at least eight bytes".to_string(),
            ));
        }

        let hasher = self.hasher.clone();
        let password = password.to_owned();
        let password_hash = super::password_task(move || hasher.hash(&password)).await?;
        let user_id = crate::domain::UserId::from(Uuid::new_v4());

        self.user_repo
            .save(user_id, email, &password_hash, name)
            .await?;
        tracing::info!(user_id = %user_id, "User registered");

        Ok(RegisterResult { user_id: user_id.0 })
    }
}
