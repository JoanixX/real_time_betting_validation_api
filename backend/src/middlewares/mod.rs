// Custom middlewares (authentication, rate limiting, and so on).
// actix-web ships several already; this module holds the ones that need
// project-specific behavior, such as the real-IP key extractor.
pub mod rate_limit;
