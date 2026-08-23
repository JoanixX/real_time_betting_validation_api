# Real-Time Betting Validation API

A Rust HTTP service that accepts live-event betting tickets, validates odds and
balance atomically, and acknowledges the client before the write reaches
PostgreSQL. Validation and balance debit run as a single Redis Lua script;
persistence happens off the request path through a Redis Streams consumer group.
Money is handled as integer cents throughout — the domain layer has no
floating-point arithmetic.

This is a monorepo. The engine is `backend/` (Rust, Actix-Web); `frontend/` is a
Next.js demonstration client for exercising it by hand and is not part of the
service.

[![CI](https://github.com/JoanixX/real_time_betting_validation_api/actions/workflows/ci.yml/badge.svg)](https://github.com/JoanixX/real_time_betting_validation_api/actions/workflows/ci.yml)

**Runbook:** [backend/README.md](backend/README.md) · **Measurement:**
[benchmarks/HOWTO.md](benchmarks/HOWTO.md) · **License:**
[AGPL-3.0](LICENSE)

## How it works

- **Odds check, balance check, debit, and enqueue are one Redis Lua script**
  (`backend/src/infrastructure/redis_repo.rs`), not a read-then-write sequence. A
  `GET`/`DECRBY` pair across a network round trip is a race under concurrent bets
  on the same balance; `WATCH`/retry loops degrade exactly when contention is
  highest. The script returns `-2` on an odds mismatch and `-1` on insufficient
  funds, so rejection reasons stay typed rather than inferred.
- **The client is acknowledged from Redis, not from Postgres.** `place_bet`
  returns once the ticket is on the `bets_stream`;
  `workers/bet_persister.rs` consumes it with `XREADGROUP` and inserts into
  Postgres. This takes the database off the request path, and it is the reason
  the system is eventually consistent by design rather than by accident.
- **At-least-once delivery is handled explicitly.** The persister replays its
  pending entries list (`XREAD` from `0-0`) on startup before reading new
  messages, and only `XACK`s after the Postgres insert returns. A worker killed
  mid-batch re-processes rather than drops.
- **Balances are reconciled on a schedule instead of trusted indefinitely.**
  `workers/reconciliation_job.rs` walks Postgres with keyset pagination in
  batches of 1000 and compares against Redis using pipelined `MGET`, because
  offset pagination degrades on large tables and per-key round trips make the job
  O(n) in latency.
- **Money is `i64` cents** (`backend/src/domain/money.rs`). `f64` appears only at
  the DTO boundary for presentation. Rounding a stake in the domain is a
  correctness bug, not a display issue.
- **Hexagonal layering is enforced by the dependency direction**, with all wiring
  in `lib.rs` as the single composition root: `domain/` declares ports as traits
  and imports no infrastructure crate, so the use cases are testable against
  in-memory doubles.
- **Prometheus metrics carry no labels**
  (`backend/src/telemetry/metrics.rs`). `betting_api_bets_placed_total`,
  `betting_api_bets_rejected_total` and `betting_api_active_ws_connections` are
  plain counters and a gauge, so no per-user or per-match dimension can grow the
  series count without bound.

## Quick start

```bash
cp backend/.env.example infrastructure/.env
cd infrastructure && docker compose up -d db redis   # Postgres + Redis
cd ../backend && cp .env.example .env && cargo run --release
```

Migrations run at startup (`sqlx::migrate!` in
`backend/src/infrastructure/database.rs`), so no separate migration step is
needed. The API listens on `http://localhost:8000`. `/health_check`, `/metrics` and
`/ws/{user_id}` are unmetered; `/bets`, `/register` and `/login` sit behind the
rate limiter.

Frontend (Next.js 14 dashboard, REST snapshot + WebSocket deltas):

```bash
cd frontend && npm install && npm run dev
```

Architecture, layer rules, and the full bet flow:
[backend/README.md](backend/README.md). Frontend notes:
[frontend/README.md](frontend/README.md).

## Tests and checks

```bash
cd backend && cargo test --test api_integration_test   # end-to-end persistence
cd backend/k6 && k6 run functional_test.js             # HTTP surface smoke test
```

The integration test is not mocked. It starts real Postgres 15 and Redis 7
containers with `testcontainers`, boots the application on an OS-assigned port,
posts a bet, and polls Postgres until the background worker has committed the
row — which is the only way to assert that a write-behind path actually wrote.

CI (`.github/workflows/ci.yml`) pins Rust 1.88.0 and fails the build on
`cargo fmt --check` diffs, on any `cargo clippy -D warnings` finding, and on test
failure.

## Measurement

Measured figures, the machine they came from, and the k6 JSON exports behind
them are in [benchmarks/RESULTS.md](benchmarks/RESULTS.md);
[benchmarks/HOWTO.md](benchmarks/HOWTO.md) is the procedure to reproduce them.

Read those numbers with their caveats attached, which is why they are not
repeated here. They were taken on a shared 4-core machine running the service,
both datastores and the load generator together, and neither run drove the
service to failure: the ceiling observed at high load was the per-IP rate limiter
returning 429, not the service breaking. They are a floor, not a capacity
figure.

## Data and provenance

No real betting data ships with this repository. Odds, balances and match
identifiers are generated by the load scripts and the frontend; the Lua script
self-initializes an unset match's odds and a 1,000,000.00-unit balance so load
tests can run without a seeded fixture. The schema is defined by the SQL
migrations in `backend/migrations/` (`users`, `bets`,
`processed_match_results`).

## Limitations

- **Acknowledged is not persisted.** A client receives `201` once the ticket is
  on the Redis stream. If Redis loses the stream before the persister drains it,
  the bet is acknowledged but absent from Postgres. The reconciliation job
  detects balance drift; it does not resurrect lost tickets.
- **The rate limiter is per-process, not distributed.** `actix-governor` keeps
  its token buckets in the instance's memory, so the effective limit under N
  replicas is N times the configured 5000 requests per second per IP. The API is
  otherwise stateless and replicable.
- **Reconciliation zeroes live balances.** `workers/reconciliation_job.rs` treats
  Postgres as authoritative and overwrites the Redis balance on any mismatch. But
  `users.balance` is created at 0 and the betting path never writes back to it —
  only the settlement worker credits winnings. So every scheduled run resets
  every user's spendable balance to whatever Postgres last recorded, which for a
  user who has only placed bets is 0. Measured: with the dev cadence in
  `base.yaml` (every minute), a load run drops to a 96.6% rejection rate within
  the first minute. Either the debit has to reach Postgres or the job's notion of
  authority has to change; neither is done yet.
- **The persister is slower than the request path it feeds.** Measured on a
  4-core machine: the API accepted ~4572 req/s while the persister committed
  ~1436 rows/s, so a sustained load above roughly 1400 req/s grows the backlog
  for as long as it lasts. Nothing is lost — the consumer group drains to parity
  — but "accepted" can lead "persisted" by minutes, and `bets_stream` is never
  trimmed, so Redis memory tracks the backlog. See `benchmarks/RESULTS.md`.
- **The persister and settlement workers run one named consumer each**
  (`persister_1`, `settlement_worker_1`). Two instances of the binary share a
  consumer group but reuse the same consumer name, so pending-entry ownership
  across replicas is not yet handled.
- **A failed insert blocks its stream entry indefinitely.** The persister
  deliberately withholds the `XACK` when Postgres rejects a row, which protects
  against loss but means a permanently invalid message — a bet whose `user_id`
  has no matching row in `users`, for instance — stays in the pending list
  forever. There is no dead-letter path yet.
- **`BetValidationPolicy` is not on the live path.**
  `backend/src/domain/betting.rs` defines the domain validation policy, but
  `place_bet.rs` delegates validation to the Lua script instead. The trait is
  currently unused code.
- **SQL is not compile-time checked.** Queries use the runtime
  `sqlx::query` function rather than the `query!` macro, so a schema drift shows
  up at run time, not at build time. This is why `SQLX_OFFLINE` in CI needs no
  `.sqlx` cache.
- **Odds validation is exact-match against the cached value.** A ticket priced
  against odds that moved between render and submit is rejected rather than
  re-quoted; there is no tolerance band and no accept-better-odds path.

## License

GNU Affero General Public License v3.0. See [LICENSE](LICENSE).

The network clause is the reason for this choice rather than a permissive
license: anyone who modifies this service and runs it for users over a network
has to offer those users the corresponding source. Copying it into a closed
product or operating a modified version as a hosted service is not permitted
without releasing the source under the same terms.

Contact: alvaradocjosorio@gmail.com
