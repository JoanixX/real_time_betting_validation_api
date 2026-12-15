# Load test results

Numbers below come from actual runs whose k6 JSON exports are committed under
`backend/k6/results/`. Do not add a row here that is not backed by one of those
files. See `HOWTO.md` for the procedure.

## Correctness under load, 2026-12-14

Two 120-second k6 2.4.0 runs used `PEAK_VUS=40 USER_POOL=5 SLEEP=0.1`.
Rust 1.100.1 ran a debug build with debug symbols disabled, local mode,
warning-level logs and minute reconciliation. The API, browser test, generator
and Compose datastores shared a four-CPU quota. Both runs included a browser
registration and login during load. The summaries omit credential-bearing
setup data. Latency includes the five registration requests per run.

| Run | Bet checks passed / attempted | SQL tickets | p50 ms | p95 ms | p99 ms | HTTP errors |
|---|---:|---:|---:|---:|---:|---:|
| [Before moving Argon2 off HTTP workers](../backend/k6/results/load_test_2026-12-14T23-12-47-785Z.json) | 19,920 / 19,922 | 19,920 | 7.26 | 27.22 | 63.46 | 2 |
| [After the change](../backend/k6/results/load_test_2026-12-14T23-14-55-297Z.json) | 19,721 / 19,721 | 19,721 | 7.09 | 33.57 | 91.48 | 0 |

The first run logged Redis timeouts during browser registration. The repeat
had zero errors and higher tail latency. These observations do not isolate
causation or establish capacity. Final group lag and pending counts were zero.
SQL counts were grouped by the timestamp embedded in each load user's email.
All ten balances matched Redis and the opening amount less recorded stakes.

## Historical runs before the accounting changes

Both rows are the same build and the same machine, 2026-08-23. The difference is
the offered load: the first run keeps the script's 0.1s think time, the second
sets `SLEEP=0` to push until something breaks.

| Run | Sustained throughput (req/s) | p50 (ms) | p95 (ms) | p99 (ms) | Error rate (%) | Duration | Peak VUs | Summary JSON |
|---|---|---|---|---|---|---|---|---|
| Sustainable regime (`SLEEP=0.1`, 200 VUs) | 900 offered, 900 accepted | 2.10 | 6.24 | 12.13 | 0.00 | 2m | 200 | `load_test_2026-08-23T21-17-22-652Z.json` |
| Saturation probe (`SLEEP=0`, 100 VUs) | 5826 offered, 4572 accepted | 6.04 | 19.98 | 28.60 | 21.57 | 2m | 100 | `load_test_2026-08-23T21-20-15-986Z.json` |

**The saturation point found is the rate limiter, not the service.** In the
second run the API returned 551,349 × 201 and 151,602 × 429, with
`betting_api_bets_rejected_total` at 0 — every failure was the per-IP limiter
refusing traffic above its configured 5000 req/s, and none was a business
rejection or a 5xx. Accepted throughput plateaued at ~4572 req/s, just under that
ceiling. The service's own capacity is therefore **not** established by these
runs: a single load-generating host cannot exceed the limiter. Measuring the real
ceiling needs either multiple source IPs or a raised limit.

Neither run stressed the service to failure, so the first row understates it and
the second measures configuration. Read both as a floor, not a capacity figure.

## Environment

| Field | Value |
|---|---|
| CPU | Intel Xeon @ 2.80GHz, 4 vCPU (shared cloud instance) |
| RAM | 15 GB |
| Storage | virtual disk, unspecified backing |
| Operating system and kernel | Ubuntu 24.04.4 LTS, kernel 6.18.44-fc-v21 |
| Rust version (build) | 1.94.1 — note CI pins 1.88.0 |
| Build profile | release |
| k6 version | v1.3.0 |
| Postgres | 16.13, local process on the same host — not the 15-alpine container the Compose file defines |
| Redis | 7.0.15, local process on the same host |
| Load generator | same machine as the API and both datastores |
| `RUST_LOG` | `warn` |
| Reconciliation cron | `0 0 3 * * *` (production cadence) — see Notes |

Every component shared four cores with the load generator. That suppresses
throughput and inflates latency relative to any realistic deployment, where the
service, the datastores and the client are not competing for the same CPUs.
This run did not use Docker: the datastores are local processes rather than the
images `infrastructure/docker-compose.yml` pins, so the Postgres major version
differs from the documented one.

## Persistence check

From the saturation run. The API acknowledges a bet once it is on the Redis
stream, so these numbers, not the HTTP metrics, are what show whether the
write-behind path kept up.

| Field | Value |
|---|---|
| Bets accepted over HTTP (201 responses) | 551,349 |
| Rows in `bets` immediately after the run | 120,106 |
| `XPENDING bets_stream bets_cg` after the run | 8 |
| Measured drain rate | ~1,436 rows/s |
| Time for the backlog to drain | ~6 min after a 2 min run |
| Rows after drain | 551,349 rows, 551,349 distinct ids, XPENDING 0 — no loss, no duplicates |

**This is the most important result here.** The request path sustains ~4572
accepted req/s while the persister commits ~1,436 rows/s, so under sustained load
the API accepts roughly 3.2x faster than the pipeline behind it can persist. The
backlog is bounded only by how long the load lasts. Nothing was lost — the
consumer group drained to parity — but "accepted" leads "persisted" by minutes at
this rate, and the stream is never trimmed, so Redis memory grows with the
backlog. The single-consumer limitation documented in the root README is the
direct cause.

## Notes

- **A third run was discarded.** The first attempt returned a 96.6% error rate.
  The cause was not the load: `configuration/base.yaml` schedules the balance
  reconciliation job every minute, and that job treats Postgres as authoritative
  and overwrites Redis. Because `users.balance` is created at 0 and nothing on
  the betting path ever credits it, the job zeroed every balance mid-run and the
  API correctly answered 402 from then on. The runs above use the production
  cadence (`0 0 3 * * *`) so a nightly batch job does not run 120 times during a
  two-minute measurement. This is a real defect, not a test artifact; it is
  recorded in the root README's limitations.
- Throughput in the first row is bounded by think time and VU count, not by the
  service. It is the offered load, and the service absorbed all of it.
- The 4-core shared host is the dominant constraint on every number here.
