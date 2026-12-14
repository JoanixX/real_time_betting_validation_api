pub mod application;
pub mod config;
pub mod domain;
pub mod errors;
pub mod handlers;
pub mod infrastructure;
pub mod middlewares;
pub mod routes;
pub mod telemetry;

use actix_cors::Cors;
use actix_governor::Governor;
use actix_web::dev::Server;
use actix_web::{web, App, HttpServer};
use actix_web_prom::PrometheusMetricsBuilder;
use std::net::TcpListener;
use std::sync::Arc;
use tracing_actix_web::TracingLogger;

use crate::infrastructure::cache::RedisCacheAdapter;
use crate::infrastructure::database;
use crate::infrastructure::persistence::user_repository::PostgresUserRepository;
use crate::infrastructure::redis_pubsub::spawn_redis_pubsub_worker;
use crate::infrastructure::redis_repo::RedisBettingStateRepository;
use crate::infrastructure::security::Argon2Hasher;
use handlers::account::Accounts;

use crate::application::{LoginUserUseCase, PlaceBetUseCase, RegisterUserUseCase};

use crate::handlers::ws::manager::ConnectionManager;

use crate::infrastructure::workers::bet_persister::spawn_bet_persister_worker;
use crate::infrastructure::workers::reconciliation_job::start_reconciliation_scheduler;
use crate::infrastructure::workers::settlement_worker::spawn_settlement_worker;

pub struct Application {
    port: u16,
    server: Server,
}

impl Application {
    pub async fn build(configuration: config::Settings) -> Result<Self, anyhow::Error> {
        let connection_pool = database::build_connection_pool(&configuration.database).await?;

        // Placement uses Redis directly. Size its pool independently of PostgreSQL.
        let mut redis_pool_config =
            deadpool_redis::Config::from_url(configuration.redis.connection_string());
        redis_pool_config.pool = Some(deadpool_redis::PoolConfig::new(200));
        let redis_pool = redis_pool_config
            .create_pool(Some(deadpool_redis::Runtime::Tokio1))
            .expect("Failed to create the Redis connection pool");

        let cache = RedisCacheAdapter::build(&configuration.redis, redis_pool.clone());
        let accounts = Accounts {
            redis: redis_pool.clone(),
            db: connection_pool.clone(),
        };
        let initial_balance = if configuration.demo_mode {
            accounts.seed_demo().await?;
            100_000_000
        } else {
            0
        };
        let user_repo = Arc::new(PostgresUserRepository::new(
            connection_pool.clone(),
            initial_balance,
        ));
        let hasher = Arc::new(Argon2Hasher::new());
        let cache_port: Arc<dyn domain::ports::CachePort> = Arc::new(cache);
        let bet_state_repo = Arc::new(RedisBettingStateRepository::new(redis_pool.clone()));

        let place_bet_uc = PlaceBetUseCase::new(bet_state_repo, cache_port);
        let register_uc = RegisterUserUseCase::new(user_repo.clone(), hasher.clone());
        let login_uc = LoginUserUseCase::new(user_repo, hasher);

        let ws_manager = ConnectionManager::new();

        spawn_redis_pubsub_worker(configuration.redis.connection_string(), ws_manager.clone());

        spawn_bet_persister_worker(redis_pool.clone(), connection_pool.clone());
        spawn_settlement_worker(redis_pool.clone(), connection_pool.clone());

        let _reconciliation_sched = start_reconciliation_scheduler(
            &configuration.reconciliation_cron,
            redis_pool.clone(),
            connection_pool.clone(),
        )
        .await?;

        let rate_limit_config = crate::middlewares::rate_limit::build_rate_limiter();

        let prometheus = PrometheusMetricsBuilder::new("betting_api")
            .endpoint("/metrics")
            .build()
            .expect("Failed to initialize Prometheus metrics");

        crate::telemetry::metrics::register_custom_metrics(&prometheus.registry);

        let address = format!(
            "{}:{}",
            configuration.application.host, configuration.application.port
        );
        let listener = TcpListener::bind(address)?;
        let port = listener.local_addr().unwrap().port();

        let server = run(
            listener,
            accounts,
            place_bet_uc,
            register_uc,
            login_uc,
            ws_manager,
            rate_limit_config,
            prometheus,
        )?;

        Ok(Self { port, server })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub async fn run_until_stopped(self) -> Result<(), std::io::Error> {
        self.server.await
    }
}

#[allow(clippy::too_many_arguments)]
fn run(
    listener: TcpListener,
    accounts: Accounts,
    place_bet_uc: PlaceBetUseCase,
    register_uc: RegisterUserUseCase,
    login_uc: LoginUserUseCase,
    ws_manager: ConnectionManager,
    rate_limit_config: actix_governor::GovernorConfig<
        crate::middlewares::rate_limit::RealIpExtractor,
        actix_governor::governor::middleware::StateInformationMiddleware,
    >,
    prometheus_middleware: actix_web_prom::PrometheusMetrics,
) -> Result<Server, std::io::Error> {
    let accounts = web::Data::new(accounts);
    let place_bet_uc = web::Data::new(place_bet_uc);
    let register_uc = web::Data::new(register_uc);
    let login_uc = web::Data::new(login_uc);
    let ws_manager = web::Data::new(ws_manager);

    let server = HttpServer::new(move || {
        let cors = Cors::default()
            .allow_any_origin() // Restrict allowed origins before public deployment.
            .allow_any_method()
            .allow_any_header()
            .max_age(3600);

        let limit_cfg = rate_limit_config.clone();
        let prom = prometheus_middleware.clone();

        App::new()
            .wrap(cors)
            .wrap(TracingLogger::default())
            .wrap(prom)
            .configure(routes::configure_routes)
            .service(
                web::scope("")
                    .wrap(Governor::new(&limit_cfg))
                    .configure(routes::configure_rate_limited_routes),
            )
            .app_data(accounts.clone())
            .app_data(place_bet_uc.clone())
            .app_data(register_uc.clone())
            .app_data(login_uc.clone())
            .app_data(ws_manager.clone())
    })
    .listen(listener)?
    .run();
    Ok(server)
}
