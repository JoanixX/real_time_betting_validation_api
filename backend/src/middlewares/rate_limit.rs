use actix_governor::{GovernorConfig, GovernorConfigBuilder, KeyExtractor};
use actix_web::dev::ServiceRequest;
use actix_web::http::StatusCode;
use thiserror::Error;

#[derive(Clone, Debug)]
pub struct RealIpExtractor;

#[derive(Debug, Error)]
#[error("Could not determine the client IP address")]
pub struct IpExtractionError;

impl actix_web::ResponseError for IpExtractionError {
    fn status_code(&self) -> StatusCode {
        StatusCode::BAD_REQUEST
    }
}

impl KeyExtractor for RealIpExtractor {
    type Key = String;
    type KeyExtractionError = IpExtractionError;

    fn extract(&self, req: &ServiceRequest) -> Result<Self::Key, Self::KeyExtractionError> {
        req.peer_addr()
            .map(|addr| addr.ip().to_string())
            .ok_or(IpExtractionError)
    }
}

pub fn build_rate_limiter(
) -> GovernorConfig<RealIpExtractor, actix_governor::governor::middleware::StateInformationMiddleware>
{
    GovernorConfigBuilder::default()
        .requests_per_second(5000)
        .burst_size(5000)
        .key_extractor(RealIpExtractor)
        .use_headers()
        .finish()
        .unwrap()
}
