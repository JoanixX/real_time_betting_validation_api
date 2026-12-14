use super::dto::{CreateUserRequest, LoginRequest};
use crate::application::{LoginUserUseCase, RegisterUserUseCase};
use actix_web::{web, HttpResponse};

#[tracing::instrument(name = "Registering a user", skip_all)]
pub async fn register(
    accounts: web::Data<super::account::Accounts>,
    form: web::Json<CreateUserRequest>,
    use_case: web::Data<RegisterUserUseCase>,
) -> actix_web::Result<HttpResponse> {
    match use_case
        .execute(&form.email, &form.password, &form.name)
        .await
    {
        Ok(result) => {
            accounts
                .session(result.user_id, Some(&form.name), "Created")
                .await
        }
        Err(e) => Ok(crate::errors::domain_error_to_response(e)),
    }
}

#[tracing::instrument(name = "Signing in", skip_all)]
pub async fn login(
    accounts: web::Data<super::account::Accounts>,
    form: web::Json<LoginRequest>,
    use_case: web::Data<LoginUserUseCase>,
) -> actix_web::Result<HttpResponse> {
    match use_case.execute(&form.email, &form.password).await {
        Ok(result) => {
            accounts
                .session(result.user_id, result.name.as_deref(), "Authenticated")
                .await
        }
        Err(e) => Ok(crate::errors::domain_error_to_response(e)),
    }
}
