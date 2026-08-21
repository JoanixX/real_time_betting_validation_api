# Real-Time Betting Validation API — Rust bet-acceptance engine with a Redis write-behind path

An HTTP service that accepts live-event betting tickets, validates odds and balance
atomically, and acknowledges the client before the write reaches PostgreSQL. Validation
and balance debit run as a single Redis Lua script; persistence happens off the request
path through a Redis Streams consumer group. Money is handled as integer cents
throughout — the domain layer has no floating-point arithmetic.

**Runbook:** [backend/README.md](backend/README.md) · **License:** source-available, see [LICENSE.md](LICENSE.md)
[![CI](https://github.com/JoanixX/real_time_betting_validation_api/actions/workflows/ci.yml/badge.svg)](https://github.com/JoanixX/real_time_betting_validation_api/actions/workflows/ci.yml)

## Results

The load and quality gates below are enforced, not advertised: each is a threshold that
fails the run when breached. The k6 thresholds abort the test; the CI gates fail the
build.

| Gate | Threshold | Enforced by |
|---|---|---|
| p95 request latency under load | < 50 ms | `backend/k6/load_test.js` (`http_req_duration`) |
| Request failure rate under load | < 1% | `backend/k6/load_test.js` (`http_req_failed`) |
| Peak concurrent virtual users | 200 VUs (30s→50, 1m→200, 30s→0) | `backend/k6/load_test.js` stages |
| Lint | `clippy -D warnings`, zero warnings | `.github/workflows/ci.yml` |
| Format | `cargo fmt --check`, zero diff | `.github/workflows/ci.yml` |
| End-to-end persistence | POST `/bets` observed in Postgres | `backend/tests/api_integration_test.rs` |

Evaluation protocol: the load profile drives `POST /bets` against a locally running
stack (Postgres + Redis via Docker Compose); latency is measured client-side by k6, so
it includes network and serialization. The integration test is not mocked — it starts
real Postgres 15 and Redis 7 containers with `testcontainers`, boots the application on
an OS-assigned port, posts a bet, and polls Postgres until the background worker has
committed the row.

Reproduce:

```bash
cd backend && cargo test --test api_integration_test   # E2E persistence gate
cd backend/k6 && k6 run load_test.js                   # latency + failure-rate gates
```

No baseline column is published because no second implementation was measured against
this one. Latency figures from a personal machine are not included — the repository
publishes the thresholds the code must clear, and the command that checks them.

## How it works

- **Odds check, balance check, debit, and enqueue are one Redis Lua script**
  (`backend/src/infrastructure/redis_repo.rs`), not a read-then-write sequence. A
  `GET`/`DECRBY` pair across a network round trip is a race under concurrent bets on the
  same balance; `WATCH`/retry loops degrade exactly when contention is highest. The
  script returns `-2` on an odds mismatch and `-1` on insufficient funds, so rejection
  reasons stay typed rather than inferred.
- **The client is acknowledged from Redis, not from Postgres.** `place_bet` returns once
  the ticket is on the `bets_stream`; `workers/bet_persister.rs` consumes it with
  `XREADGROUP` and inserts into Postgres. This removes the database from the p95 path,
  and it is the reason the system is eventually consistent by design rather than by
  accident.
- **At-least-once delivery is handled explicitly.** The persister replays its pending
  entries list (`XREAD` from `0-0`) on startup before reading new messages, and only
  `XACK`s after the Postgres commit. A worker killed mid-batch re-processes rather than
  drops.
- **Balances are reconciled on a schedule instead of trusted indefinitely.**
  `workers/reconciliation_job.rs` walks Postgres with keyset pagination in batches of
  1000 and compares against Redis using pipelined `MGET`, because offset pagination
  degrades on large tables and per-key round trips make the job O(n) in latency.
- **Money is `i64` cents** (`backend/src/domain/money.rs`). `f64` appears only at the DTO
  boundary for presentation. Rounding a stake in the domain is a correctness bug, not a
  display issue.
- **Hexagonal layering is enforced by the dependency direction**, with all wiring in
  `lib.rs` as the single composition root: `domain/` declares ports as traits and imports
  no infrastructure crate, so the use cases are testable against in-memory doubles.

## Quick start

```bash
cd infrastructure && docker-compose up -d   # Postgres + Redis
cd ../backend && sqlx migrate run && cargo run --release
```

The API listens on `http://localhost:8000`. `/health_check` and `/ws/{user_id}` are
unmetered; `/bets`, `/register` and `/login` sit behind the rate limiter. Prometheus
metrics are exposed at `/metrics`, including `betting_api_bets_placed_total`,
`betting_api_bets_rejected_total`, and `betting_api_active_ws_connections`.

Frontend (Next.js 14 dashboard, REST snapshot + WebSocket deltas):

```bash
cd frontend && npm install && npm run dev
```

Architecture, layer rules, and the full bet flow: [backend/README.md](backend/README.md).
Frontend notes: [frontend/README.md](frontend/README.md).

## Data & provenance

No real betting data ships with this repository. Odds, balances and match identifiers are
generated by the load scripts and the frontend simulator; the Lua script self-initializes
an unset match's odds and a 1,000,000.00-unit balance so load tests can run without a
seeded fixture. Schema is defined by the SQL migrations in `backend/migrations/`
(`users`, `bets`, `subscriptions`, `processed_match_results`), applied automatically at
startup.

## Limitations

- **Acknowledged is not persisted.** A client receives `200` once the ticket is on the
  Redis stream. If Redis loses the stream before the persister drains it, the bet is
  acknowledged but absent from Postgres. The reconciliation job detects balance drift; it
  does not resurrect lost tickets.
- **The rate limiter is per-process, not distributed.** `actix-governor` keeps its token
  buckets in the instance's memory, so the effective limit under N replicas is N times the
  configured 5000 req/s per IP. The API is otherwise stateless and replicable.
- **The persister and settlement workers run one named consumer each**
  (`persister_1`, `settlement_worker_1`). Two instances of the binary share a consumer
  group but reuse the same consumer name, so pending-entry ownership across replicas is
  not yet handled.
- **The published performance numbers are thresholds, not a benchmark report.** There is
  no committed k6 output, no hardware description, and no baseline implementation to
  compare against. Treat the table above as the contract CI enforces, and run the
  commands yourself for figures on your own hardware.
- **Odds validation is exact-match against the cached value.** A ticket priced against
  odds that moved between render and submit is rejected rather than re-quoted; there is
  no tolerance band or acceptance-of-better-odds path.

## License

Source-available under a custom proprietary license — private review, testing and
evaluation-only modification are permitted; redistribution, hosting, SaaS, and production
or commercial use are not. See [LICENSE.md](LICENSE.md).

Contact: alvaradocjosorio@gmail.com
