# Backend — bet validation engine (Rust)

HTTP service for validating live-event betting tickets, built with Rust and a
hexagonal architecture (ports and adapters). This document is the runbook and the
layer reference; the repository overview is in the
[root README](../README.md), and the measurement procedure is in
[benchmarks/HOWTO.md](../benchmarks/HOWTO.md).

## Stack

Versions are the ones resolved in `Cargo.lock`.

| Technology | Version | Purpose |
| :--- | :--- | :--- |
| Rust | 1.88.0 pinned in CI, edition 2021 | language |
| Actix-Web | 4.13 | HTTP framework |
| Tokio | 1.49 | async runtime (multi-thread) |
| SQLx | 0.7 | PostgreSQL access (runtime-checked queries) |
| PostgreSQL | 15 | system of record, written asynchronously |
| Redis | 7 | validation state, Streams, pub/sub |
| deadpool-redis | 0.14 | Redis connection pool |
| Argon2 | 0.5 | password hashing |
| Tracing + Bunyan | 0.1 / 0.3 | structured JSON logging |
| actix-web-prom | 0.6 | Prometheus metrics at `/metrics` |
| actix-governor | 0.10 | per-IP rate limiting |
| Docker | — | containerization |
| k6 | — | load testing |

## Hexagonal architecture (ports and adapters)

The domain is decoupled from infrastructure through traits (ports) and their
concrete implementations (adapters).

### Layers

| Layer | Directory | Responsibility | May depend on |
| :--- | :--- | :--- | :--- |
| domain | `src/domain/` | entities, typed errors, ports (traits) | pure crates only (serde, uuid, chrono) |
| application | `src/application/` | use cases, orchestrating through ports | `domain/` only |
| infrastructure | `src/infrastructure/` | secondary (driven) adapters | `domain/` + infrastructure crates |
| handlers | `src/handlers/` | primary (driving) adapters, HTTP | `application/` |
| errors | `src/errors/` | `DomainError` to HTTP response mapping | `domain/` + `actix-web` |

### Dependency rule

Dependencies always point inward:

```
handlers → application → domain ← infrastructure
```

- `domain/` never imports `infrastructure/`
- `handlers/` never reach the database directly
- all dependency injection is resolved in `lib.rs` (composition root)

### Diagram

```
         ┌──────────────────────────────────┐
         │       PRIMARY ADAPTERS           │
         │    (HTTP handlers / tests)       │
         │  handlers/betting.rs, auth.rs    │
         └──────────┬───────────────────────┘
                    │ calls
         ┌──────────▼───────────────────────┐
         │          USE CASES               │
         │        (application/)            │
         │  PlaceBetUseCase                 │
         │  RegisterUserUseCase             │
         │  LoginUserUseCase                │
         └──────────┬───────────────────────┘
                    │ depends on (via traits)
         ┌──────────▼───────────────────────┐
         │         DOMAIN (CORE)            │
         │           (domain/)              │
         │  Bet, User, BetStatus, Money     │
         │  DomainError                     │
         │  Ports: BetRepository,           │
         │         UserRepository,          │
         │         BettingStateRepository,  │
         │         CachePort,               │
         │         PasswordHasher           │
         └──────────┬───────────────────────┘
                    │ implemented by
         ┌──────────▼───────────────────────┐
         │       SECONDARY ADAPTERS         │
         │        (infrastructure/)         │
         │  PostgresBetRepository           │
         │  PostgresUserRepository          │
         │  RedisCacheAdapter               │
         │  RedisBettingStateRepository     │
         │  Argon2Hasher                    │
         └──────────────────────────────────┘
```

### Composition root

Wiring happens in `lib.rs`:

- secondary adapters are instantiated behind `Arc<dyn Port>`
- use cases receive their ports through constructor injection
- Actix-Web shares the use cases across worker threads via `web::Data`

## Layout

```
backend/
├── src/
│   ├── domain/                 core, no framework dependencies
│   │   ├── models.rs           entities: Bet, User, BetStatus, Odds
│   │   ├── errors.rs           typed domain errors (thiserror)
│   │   ├── money.rs            integer-cent money type
│   │   ├── betting.rs          BetValidationPolicy trait (not yet wired in)
│   │   └── ports.rs            traits: BetRepository, UserRepository,
│   │                           BettingStateRepository, CachePort, PasswordHasher
│   ├── application/            use cases, orchestrating through ports
│   │   ├── place_bet.rs        atomic validation, then enqueue
│   │   ├── register_user.rs    hash, then persist user
│   │   ├── login_user.rs       verify credentials
│   │   └── mod.rs              use case re-exports
│   ├── infrastructure/         secondary (driven) adapters
│   │   ├── persistence/        PostgresBetRepository, PostgresUserRepository
│   │   ├── cache/              RedisCacheAdapter
│   │   ├── security/           Argon2Hasher
│   │   ├── workers/            bet_persister, settlement, reconciliation
│   │   ├── redis_pubsub.rs     event broadcast to WebSocket sessions
│   │   ├── redis_repo.rs       distributed state via a Lua script
│   │   └── database.rs         Postgres pool and startup migrations
│   ├── handlers/               primary (driving) adapters
│   │   ├── dto.rs              HTTP request/response DTOs
│   │   ├── betting.rs          HTTP → PlaceBetUseCase → HTTP
│   │   ├── auth.rs             HTTP → RegisterUser/LoginUser → HTTP
│   │   ├── ws/                 WebSocket connection manager and sessions
│   │   └── health_check.rs     liveness endpoint
│   ├── errors/                 DomainError → HttpResponse mapping
│   ├── config/                 multi-environment config (YAML + env vars)
│   ├── middlewares/            per-IP rate limiter key extractor
│   ├── routes/                 route registration
│   ├── telemetry/              tracing subscriber and Prometheus metrics
│   ├── lib.rs                  composition root, worker spawning
│   └── main.rs                 entry point
├── configuration/
│   ├── base.yaml               local defaults
│   └── production.yaml         production overrides
├── migrations/                 SQL migrations, applied at startup
├── k6/                         load and smoke scripts
├── tests/                      black-box integration tests against real infra
├── Cargo.toml
└── Dockerfile
```

The CI workflow lives at the repository root, in `.github/workflows/ci.yml`.

## Bet flow (write-behind cache)

The database is kept off the request path. The client is acknowledged once the
ticket is durable in Redis, and a background consumer moves it to Postgres, which
makes the system eventually consistent by design:

```
[Client] HTTP POST /bets
  → middlewares/rate_limit.rs (per-IP token bucket, 5000 req/s, burst 5000)
  → handlers/betting.rs (parse DTO, translate into a Bet)
    → application/place_bet.rs
      → domain/ports::BettingStateRepository.place_bet_atomically() (trait)
        → infrastructure/redis_repo.rs
           one Lua script: check odds, check balance, DECRBY, XADD bets_stream
    ← PlaceBetResult
  ← HttpResponse::Created(PlaceBetResponse)

[Background worker (tokio::spawn)]
  → infrastructure/workers/bet_persister.rs
  → replays the pending entries list, then XREADGROUP for new messages
  → INSERT into PostgreSQL (sqlx)
  → XACK only after the insert returns
```

The four Lua steps are one round trip and one atomic unit. Splitting them into a
`GET` followed by a `DECRBY` would leave a window in which two concurrent bets on
the same balance both observe sufficient funds.

## Running locally

```bash
# 1. start postgres and redis
cp .env.example ../infrastructure/.env
cd ../infrastructure
docker compose up -d db redis

# 2. start the server
cd ../backend
cp .env.example .env
cargo run --release
```

Migrations are applied automatically on startup by
`sqlx::migrate!("./migrations")` in `infrastructure/database.rs`, so `sqlx-cli`
is not required. The API listens on `http://localhost:8000`.

## Testing

Integration tests run against real infrastructure rather than mocks. The suite
starts Postgres and Redis with `testcontainers`, boots the application, posts a
bet over HTTP, and polls Postgres until the background worker has committed the
row:

```bash
cargo test --test api_integration_test
```

Polling rather than sleeping is what makes the assertion meaningful: the test
asserts that the write-behind path completed, not that some fixed interval
elapsed.

### CI gates

`.github/workflows/ci.yml` fails the build on any of:

- **Formatting**: `cargo fmt --all -- --check`
- **Linting**: `cargo clippy -- -D warnings`
- **Tests**: `cargo test --all-features`
- **Toolchain**: pinned to Rust 1.88.0

## Load testing

`k6/functional_test.js` is a single-pass smoke test of the HTTP surface;
`k6/load_test.js` is the load profile. Both take a `BASE_URL` environment
variable. The full procedure, including the prerequisites and the post-run
persistence check, is in [benchmarks/HOWTO.md](../benchmarks/HOWTO.md):

```bash
cd k6
k6 run functional_test.js
k6 run load_test.js
```

No results are published in this repository yet. `benchmarks/RESULTS.md` is the
empty table waiting for a run.

## Environment variables

Environment variables come from `.env` files, layered over the YAML in
`configuration/`:

- **local**: `.env` + `configuration/base.yaml`
- **production**: `.env.production` + `configuration/production.yaml`

See `.env.example` for the full template.

## Architectural decisions

### Why hexagonal architecture

1. **Pure domain**: business rules live in `domain/` without knowing whether
   persistence is Postgres, another store, or an in-memory double.
2. **Testability**: the ports (`BetRepository`, `CachePort`, `PasswordHasher`)
   can be substituted in unit tests with no infrastructure running.
3. **Parallel work**: validation logic can change without touching SQL, and
   queries can change without touching business rules.

The cost is more files and one extra level of indirection through `dyn Trait`.
That trade is taken because the layer boundaries are what make the use cases
testable without Docker.

### Supporting decisions

- **`async-trait`** is used to declare async ports ergonomically.
- **`DomainError`** carries typed failures via `thiserror`, mapped to HTTP status
  codes in one place (`errors/mod.rs`), so handlers do not choose status codes
  ad hoc.
- **The composition root is `lib.rs`**, which is the only file that names both a
  port and its concrete adapter.
- **The Postgres pool is built lazily** (`connect_lazy_with`) with 20 max
  connections, a 30-second acquire timeout and `min_connections(0)`, so the
  process starts even when the database is briefly unreachable.
- **Prometheus metrics carry no labels**, so no per-user or per-match dimension
  can grow the series count without bound.

## Scaling notes

- **Horizontally**: the API itself is stateless; shared state lives in Redis.
- **Database**: PostgreSQL is the asynchronous system of record, written by the
  persister rather than by the request handler.
- **Rate limiting is per-process.** `actix-governor` holds its token buckets in
  the instance's memory, so N replicas permit N times the configured per-IP rate.
  A distributed limiter would be needed before the configured number means
  anything cluster-wide.
- **Worker identity is not replica-aware.** The persister and settlement workers
  each use a fixed consumer name within their consumer group, so running two
  instances does not currently divide the pending entries between them.
