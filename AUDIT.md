# Real-time betting validation audit

**December 14, 2026 · Baseline `02e3eda`**

The service validates a bet, debits the account and enqueues a ticket in
Redis before responding. A background worker persists accepted tickets in
PostgreSQL. The Next.js dashboard demonstrates this path with synthetic
balances and matches. This review covers that goal and its operational limits.

## Findings and fixes

| Priority | Original finding | Change and evidence |
|---|---|---|
| Critical | Negative stakes increased balances. A ticket set the initial price for an unknown match. | Validate sign, precision and limits. Require an existing server price. Rejected tickets leave the balance unchanged. |
| Critical | Anyone with an account UUID could submit bets for that account. | Issue opaque one-hour sessions. Check ownership and revocation. Scope profile and history reads to the authenticated user. |
| Critical | SQL balances started at zero and omitted debits. Reconciliation erased live balances. | Fund new demo accounts in SQL. Debit only newly inserted tickets in each batch. Hold a shared row lock and skip users with pending tickets during reconciliation. |
| Critical | Results could overtake pending tickets and multiple wins could pay only once. | Close betting, wait for pending writes and aggregate each user's winnings in one idempotent SQL statement. Tests cover two wins, a loss and duplicate results during a write backlog. |
| High | Consumers could miss early messages, share identities or stall on failed deliveries. | Start groups at zero, assign unique consumer IDs, reclaim idle deliveries and remove committed entries. Quarantine malformed messages for review. |
| High | A lost HTTP response could lead to a second debit. | An optional per-user request UUID deduplicates retries for 24 hours. Tests cover conflicting reuse and stream redelivery after SQL commit. |
| High | Startup ignored migration errors and Compose used incorrect network settings. | Require successful migrations, check database health, use local port bindings and persist Redis data with AOF. |
| High | The dashboard sent fictional IDs, omitted the selection and waited for nonexistent events. | Connect registration, login, profile, matches, bets, history and WebSocket prices to the API. |
| Medium | Argon2 occupied HTTP workers and the cache opened a connection per operation. | Limit password work to four simultaneous blocking tasks and reuse the Redis pool. |

## Verification

- Rust 1.100.1, Actix Web 4.23, SQLx 0.9 and redis-rs 1.8 passed formatting
  and Clippy with warnings denied. Sixteen unit tests and one integration test
  passed with PostgreSQL 15 and Redis 7 in containers.
- Node 24, Next.js 16 and React 19 passed a clean install, linting, TypeScript
  checks and a production build. Chromium exercised account creation, a live
  price change from 2.100 to 2.132 and back, bet acceptance, history, logout
  and renewed login with the expected balance.
- npm reported 49 findings before the upgrade and zero after it. Cargo Audit
  0.23.0 reported zero known vulnerabilities in the final lockfile and two
  maintenance warnings for chrono and chrono-tz, RUSTSEC-2026-0543 and
  RUSTSEC-2026-0555. Evaluate a coordinated migration of the scheduler,
  serialization helpers and SQL timestamps.
- k6 passed all seven functional checks. The second load run accepted 19,721
  tickets and produced 19,721 SQL rows. All ten load accounts across both runs
  matched their opening balances minus recorded debits in SQL and Redis.
  See the [measurements and limitations](benchmarks/RESULTS.md).
- Compose supplied both datastores. The API ran as a local debug build.
  The final application image and a deployment with production TLS remain
  unverified.

## Upgrading an existing installation

1. Stop admissions and result publication. Drain both legacy groups and
   inspect lag, pending entries and failures. Historical tickets lack the
   new pending markers.
2. Back up PostgreSQL and Redis together. Reconstruct opening balances from
   a trusted ledger. Historical debits may be missing and earlier reconciliation
   may have erased balances. The migration cannot infer those amounts.
3. Review negative balances, invalid rows, settled matches and inherited
   prices. Restore catalog and closure state from a trusted source. Isolate
   demo and production data.
4. Update callers to send bearer tokens and reuse request IDs on retries.
   Test on an isolated copy. Avoid mixed versions of consumers. If data
   diverges, pause traffic and restore both stores to a consistent point.

## Limits for real-money use

- **Durability.** Loss of Redis before SQL commit can lose acknowledged
  tickets. Test recovery against an agreed loss budget. Zero-loss guarantees
  require durable confirmation before returning 201. Stream deletion assumes
  one consumer group per stream.
- **Markets.** The service supports one price per match and the dashboard
  offers a home win. A trusted feed must withdraw prices at cutoff. Distinct
  selection prices, voids and corrections need additional market rules.
- **Operations.** Payouts can remain unavailable until reconciliation when
  other tickets are pending. Monitor stream lag, quarantines, SQL failures
  and Redis memory. Investigate pending markers before manual recovery.
- **Security and compliance.** Restrict CORS, terminate TLS, protect metrics,
  apply distributed limits and address browser token exposure before public
  deployment. Real-money operations require an auditable ledger and review of
  age, jurisdiction, responsible gambling and legal requirements.
- **Capacity.** Repeat release benchmarks with a separate load generator,
  multiple replicas, failure injection and defined latency and recovery goals.
