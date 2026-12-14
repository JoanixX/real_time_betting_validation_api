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
- **Delivery and retries.** Workers use distinct identities, read from the
  beginning of a new stream and regularly reclaim idle entries. One SQL
  statement inserts up to 256 tickets and debits only newly inserted IDs.
  Acknowledgement and deletion follow commit. Each stream has one consumer group.
- **Reconciliation.** A shared SQL row lock protects the balance snapshot.
  Redis applies it only when the account has no pending tickets. Closing a
  match blocks new bets and settlement waits for its pending tickets. A single
  SQL statement records the result, sets statuses and aggregates payouts per user.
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

Use Rust 1.100.1 and Docker Compose v2. Set the environment in the shell
before startup. The default is production with verified PostgreSQL TLS.
Local mode is for synthetic data on isolated stores.


```bash
cp backend/.env.example infrastructure/.env
cd infrastructure && docker compose up -d --wait db redis   # Postgres + Redis
cd ../backend && cp .env.example .env && APP_ENVIRONMENT=local cargo run --locked --release
```

Migrations run at startup (`sqlx::migrate!` in
`backend/src/infrastructure/database.rs`), so no separate migration step is
needed. The API listens on `http://localhost:8000`. `/health_check`, `/metrics` and
`/ws/{user_id}` are unmetered; `/bets`, `/register` and `/login` sit behind the
rate limiter.

Frontend (Next.js 16 dashboard, REST snapshot + WebSocket deltas):

```bash
cd frontend && npm ci && npm run dev
```

Architecture, layer rules, and the full bet flow:
[backend/README.md](backend/README.md). Frontend notes:
[frontend/README.md](frontend/README.md).

## Tests and checks

```bash
cd backend && cargo test --test api_integration_test   # end-to-end persistence
cd backend/k6 && k6 run functional_test.js             # HTTP surface smoke test
```

The integration test starts PostgreSQL 15 and Redis 7 using Testcontainers.
It blocks SQL writes during acceptance and reconciliation, sends duplicate
results, checks the final balances and races concurrent requests.

CI (`.github/workflows/ci.yml`) pins Rust 1.100.1 and fails the build on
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

## API and demo data

Local mode seeds two synthetic matches and gives **new demo accounts**
100,000,000 cents. Production creates zero-balance accounts and requires a
trusted provider to fund accounts and set odds. Keep the two environments
on separate databases and Redis instances.

1. Register with `POST /register` using `name`, `email` and `password`
   (minimum eight bytes), or use `POST /login` with email and password.
   Both return a user ID and an opaque one-hour token.
2. Read `GET /matches`. Send `Authorization: Bearer <token>` on
   `POST /bets`, `GET /users/me`, `GET /bets/history` and `POST /logout`.
   History returns the latest 100 persisted tickets, in cents and thousandths.
3. Submit a JSON ticket. Replace the user ID with the one from step 1.
   Keep the same optional `request_id` on retries. For 24 hours an identical
   retry returns the original acceptance and a conflicting reuse returns 409.

```json
{
  "user_id": "f252413f-7a3d-4f9d-a225-6dd93a0f39f3",
  "match_id": "123e4567-e89b-12d3-a456-426614174000",
  "request_id": "941a9974-e4fe-4758-8547-8f72158ec61a",
  "selection": "HomeWin",
  "amount": 10.50,
  "odds": 1.85
}
```

Amounts must be positive with cent precision. Decimal odds must be at least
1 with up to three fractional digits. One match price applies to all three
selections (`HomeWin`, `AwayWin`, `Draw`). Missing prices return 404,
insufficient funds 402 and a closed match or moved price 409.
See the [feed contract](backend/README.md#trusted-feed) and
[audit report](AUDIT.md) before migrating an existing installation.

## Limitations

- HTTP 201 confirms acceptance in Redis. A catastrophic Redis loss before
  SQL commit can lose acknowledged tickets. Compose uses AOF with the Redis
  default fsync interval. Recovery requires coordinated backups of both stores.
- Settlement closes betting when the worker processes the result. A provider
  must withdraw the price at cutoff to prevent bets during delivery lag.
- A payout may become spendable only after reconciliation if the same user
  has outstanding bets on other matches. Monitor stream lag, pending entries
  and the `:invalid` streams. Investigate persistent SQL failures manually.
- Rate limiting is per instance and uses the direct peer IP. Configure
  per-client limits at a trusted reverse proxy when deploying behind one.
- SQL queries are runtime checked. The domain policy is a reference model.
  The live atomic decision runs in Redis Lua.
- This demo lacks a regulated payment ledger, identity and eligibility
  checks, market-specific pricing and operational controls for real money.

## License

GNU Affero General Public License v3.0. See [LICENSE](LICENSE).

The network clause is the reason for this choice rather than a permissive
license: anyone who modifies this service and runs it for users over a network
has to offer those users the corresponding source. Copying it into a closed
product or operating a modified version as a hosted service is not permitted
without releasing the source under the same terms.

Contact: alvaradocjosorio@gmail.com
