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

// infraestructura
use crate::infrastructure::cache::RedisCacheAdapter;
use crate::infrastructure::database;
use crate::infrastructure::persistence::bet_repository::PostgresBetRepository;
use crate::infrastructure::persistence::user_repository::PostgresUserRepository;
use crate::infrastructure::redis_pubsub::spawn_redis_pubsub_worker;
use crate::infrastructure::redis_repo::RedisBettingStateRepository;
// es temporal para hacer compilar la inyección, esto idealmente
// viviría en un modulo propio
struct PostgresMatchRepository;
#[async_trait::async_trait]
impl crate::domain::ports::MatchRepository for PostgresMatchRepository {
    async fn find_by_id(
        &self,
        _id: crate::domain::MatchId,
    ) -> Result<Option<crate::domain::SportMatch>, crate::domain::DomainError> {
        Ok(None) // mock por ahora
    }
}
use crate::infrastructure::security::Argon2Hasher;

// casos de uso
use crate::application::{LoginUserUseCase, PlaceBetUseCase, RegisterUserUseCase};

// ws
use crate::handlers::ws::manager::ConnectionManager;

// workers
use crate::infrastructure::workers::bet_persister::spawn_bet_persister_worker;
use crate::infrastructure::workers::reconciliation_job::start_reconciliation_scheduler;
use crate::infrastructure::workers::settlement_worker::spawn_settlement_worker;

pub struct Application {
    port: u16,
    server: Server,
}

impl Application {
    pub async fn build(configuration: config::Settings) -> Result<Self, anyhow::Error> {
        // adaptadores secundarios (infraestructura)
        let connection_pool = database::build_connection_pool(&configuration.database)
            .await
            .expect("Falló la conexión a postgres");

        let cache = RedisCacheAdapter::build(&configuration.redis);

        // dedicated redis pool, sized independently of the postgres pool
        // because every request touches redis and only the worker touches postgres
        let mut redis_pool_config =
            deadpool_redis::Config::from_url(configuration.redis.connection_string());
        redis_pool_config.pool = Some(deadpool_redis::PoolConfig::new(200));
        let redis_pool = redis_pool_config
            .create_pool(Some(deadpool_redis::Runtime::Tokio1))
            .expect("Falló la creación del pool de redis");

        // inyección de dependencias
        // Construimos los casos de uso con sus puertos
        let _bet_repo = Arc::new(PostgresBetRepository::new(connection_pool.clone())); // aun disponible si otro UC lo necesita
        let _match_repo = Arc::new(PostgresMatchRepository);
        let user_repo = Arc::new(PostgresUserRepository::new(connection_pool.clone()));
        let hasher = Arc::new(Argon2Hasher::new());
        let cache_port: Arc<dyn domain::ports::CachePort> = Arc::new(cache);
        let bet_state_repo = Arc::new(RedisBettingStateRepository::new(redis_pool.clone()));

        let place_bet_uc = PlaceBetUseCase::new(bet_state_repo, cache_port);
        let register_uc = RegisterUserUseCase::new(user_repo.clone(), hasher.clone());
        let login_uc = LoginUserUseCase::new(user_repo, hasher);

        let ws_manager = ConnectionManager::new();

        // se levanta el worker asincrono de pub/sub UNA SOLA VEZ
        // compartiéndole el ws_manager
        spawn_redis_pubsub_worker(configuration.redis.connection_string(), ws_manager.clone());

        // levantamos el worker que consume el stream y guarda persistente en postgres
        spawn_bet_persister_worker(redis_pool.clone(), connection_pool.clone());
        spawn_settlement_worker(redis_pool.clone(), connection_pool.clone());

        // scheduler de reconciliacion de balances postgres vs redis
        let _reconciliation_sched = start_reconciliation_scheduler(
            &configuration.reconciliation_cron,
            redis_pool.clone(),
            connection_pool.clone(),
        )
        .await?;

        // instanciamos el limitador de requests una sola vez
        let rate_limit_config = crate::middlewares::rate_limit::build_rate_limiter();

        // instanciar métricas de prometheus (actix-web-prom)
        let prometheus = PrometheusMetricsBuilder::new("betting_api")
            .endpoint("/metrics")
            .build()
            .expect("Fallo inicializando metricas de prometheus");

        // registramos contadores y gauges personalizados al registro del prometheus
        crate::telemetry::metrics::register_custom_metrics(&prometheus.registry);

        // direccion y puerto donde escucha el servidor
        let address = format!(
            "{}:{}",
            configuration.application.host, configuration.application.port
        );
        let listener = TcpListener::bind(address)?;
        let port = listener.local_addr().unwrap().port();

        let server = run(
            listener,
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

pub fn run(
    listener: TcpListener,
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
    // envolvemos los casos de uso en Data para compartir entre threads de actix
    let place_bet_uc = web::Data::new(place_bet_uc);
    let register_uc = web::Data::new(register_uc);
    let login_uc = web::Data::new(login_uc);
    let ws_manager = web::Data::new(ws_manager);

    let server = HttpServer::new(move || {
        let cors = Cors::default()
            .allow_any_origin() // en prod hay que restringir esto
            .allow_any_method()
            .allow_any_header()
            .max_age(3600);

        // clonamos y compartimos el estado de memoria a
        // todos los workers actix para tener el mismo limite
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
            .app_data(place_bet_uc.clone())
            .app_data(register_uc.clone())
            .app_data(login_uc.clone())
            .app_data(ws_manager.clone())
    })
    .listen(listener)?
    .run();
    Ok(server)
}
