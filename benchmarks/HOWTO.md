# Running the load test

Copy-and-paste sequence from a clean clone to k6 output. Every command is meant
to be run as written, in order, from the repository root unless stated otherwise.

Nothing in this repository has been measured yet. This document exists so that
the first measurement is reproducible, not so that a number can be quoted before
it is taken.

## Prerequisites

| Tool | Version | Check | Install |
|---|---|---|---|
| Rust | 1.88.0 (the version CI pins) | `rustc --version` | `rustup toolchain install 1.88.0` |
| Docker | any release with Compose v2 | `docker compose version` | https://docs.docker.com/get-docker/ |
| k6 | 0.50 or newer | `k6 version` | https://grafana.com/docs/k6/latest/set-up/install-k6/ |

`sqlx-cli` is not required. The application runs `sqlx::migrate!("./migrations")`
at startup (`backend/src/infrastructure/database.rs`), so the schema is created
on first boot.

## Step 1 — Start Postgres and Redis (about 1 minute)

`infrastructure/docker-compose.yml` reads the Postgres credentials from the
environment, and Compose picks up a `.env` file sitting next to the Compose file.
Create it from the template that is already in the repository:

```bash
cp backend/.env.example infrastructure/.env
```

Start only the two datastores. The `app` service in the same file builds and runs
the API in a container on port 8000, which would collide with the local release
binary started in step 2:

```bash
cd infrastructure
docker compose up -d db redis
docker compose ps
cd ..
```

Both containers should show as running before continuing.

## Step 2 — Build and start the API (10 to 20 minutes on a cold build)

The first release build compiles the whole dependency tree. Later builds take
seconds.

```bash
cd backend
cp .env.example .env
APP_ENVIRONMENT=local RUST_LOG=warn APP__RECONCILIATION_CRON="0 0 3 * * *" cargo run --release
```

`APP_ENVIRONMENT=local` has to be set in the shell, not only in `.env`. The
config loader picks which env file to read *from* that variable before it loads
any file (`src/config/mod.rs`), and it defaults to `production` — so the
`APP_ENVIRONMENT=local` line inside `.env` is never reached, and the service
would load `production.yaml` and look for `.env.production`.

`APP__RECONCILIATION_CRON` matters for measurement, not just tidiness.
`configuration/base.yaml` schedules the balance reconciliation job **every
minute**. That job treats Postgres as authoritative and overwrites Redis, and
because `users.balance` is created at 0 and nothing on the betting path credits
it, it zeroes every balance mid-run — after which the API correctly answers 402
and the run reports a near-total error rate that has nothing to do with load.
Overriding it to the production cadence keeps a nightly batch job from firing
120 times during a two-minute measurement.

`RUST_LOG=warn` matters for measurement fidelity. At the default `info` level the
service emits a structured log line per request through `tracing-actix-web`, and
`main.rs` writes that stream to both stdout and `test_logs.txt`. Benchmarking
with per-request file logging on measures the logger as much as the API.

Leave this process running and open a second terminal for the remaining steps.

## Step 3 — Smoke test (about 10 seconds)

```bash
cd backend/k6
k6 run functional_test.js
```

All checks must pass before the load run is worth anything. This exercises
`/health_check`, `/register`, `/login` and `/bets` once each. If `/register`
fails, the API cannot reach Postgres; if `/bets` fails, it cannot reach Redis.

## Step 4 — Load test (2 minutes of load, plus setup)

```bash
cd backend/k6
mkdir -p results
k6 run load_test.js
```

The profile is 30s ramp to 50 VUs, 1m at 200 VUs, 30s ramp down. `setup()`
registers 20 users first; because password hashing is Argon2, that phase takes
noticeably longer than the request rate would suggest.

The run writes `backend/k6/results/load_test_<timestamp>.json` and prints a short
digest. To use k6's own exporter instead of the in-script one:

```bash
k6 run --summary-export results/load_test_manual.json load_test.js
```

Copy the numbers into `benchmarks/RESULTS.md` and commit both that file and the
JSON.

## Step 5 — Verify the write-behind path actually persisted (about 1 minute)

The API acknowledges a bet once it is on the Redis stream, so green HTTP metrics
do not by themselves prove anything reached Postgres. Check the row count and the
unacknowledged backlog:

```bash
docker exec -it infrastructure-db-1 \
  psql -U postgres -d betting_db -c "SELECT count(*) FROM bets;"

docker exec -it infrastructure-redis-1 \
  redis-cli XPENDING bets_stream bets_cg
```

The bet count should approach the number of accepted requests, and `XPENDING`
should drain toward zero shortly after the run. A pending list that keeps growing
means the persister is failing its inserts, and the latency numbers describe a
pipeline that is not completing its work. Say so in the results file if that
happens.

Container names come from the Compose project directory. If yours differ, use
`docker compose ps` to find them.

## Step 6 — Reset between runs

Redis keeps each user's balance and each match's odds across runs, and the stream
keeps growing. Start from a clean slate so a second run is comparable to the
first:

```bash
docker exec -it infrastructure-redis-1 redis-cli FLUSHALL
docker exec -it infrastructure-db-1 \
  psql -U postgres -d betting_db -c "TRUNCATE bets, users CASCADE;"
```

Restart the API after a `FLUSHALL` so the persister recreates its consumer group.

## Reporting a saturated run

If the test saturates the system — the error rate climbs, latency grows without
settling, or throughput stops tracking the offered load — report two rows in
`benchmarks/RESULTS.md`, not one:

1. **Saturation point.** The load at which the error rate or latency broke down,
   with the numbers that show the breakdown.
2. **Sustainable regime.** A lower load, re-run separately, where the error rate
   stays at or near zero and latency is stable for the whole run.

Publishing only the first row overstates capacity. Publishing only the second
hides where the ceiling is. Both rows together are the honest version of a high
number, and they are more informative to a reader than either one alone.

`load_test.js` takes two environment overrides for exactly this:

```bash
k6 run load_test.js                        # offered load, 0.1s think time
SLEEP=0 PEAK_VUS=100 k6 run load_test.js   # push until something breaks
```

A run with think time measures the load you offered, not the ceiling: if the
error rate is zero, all you have learned is that the service absorbed it.

One caveat before reading any saturation number: the per-IP rate limiter is
configured at 5000 req/s, so a single load-generating host cannot push past it.
Above that you are measuring `actix-governor` returning 429, not the service
failing. Check the split before concluding anything:

```bash
curl -s localhost:8000/metrics | grep betting_api_http_requests_total
```

If the failures are 429s, the ceiling you found is configuration. Measuring the
service's own limit needs multiple source IPs or a raised limit.

## Time budget

Measured on a 4-core machine on 2026-08-23, not estimated.

| Step | Cold | Warm |
|---|---|---|
| 1. Start datastores | 1 min | 15 s |
| 2. Build and start API | 3m34s on 4 cores | 30 s |
| 3. Smoke test | 10 s | 10 s |
| 4. Load run | 2m30s including setup | 2m30s |
| 5. Persistence check | 1 min, plus drain time | same |
| Total | about 10 min | about 4 min |

The cold build scales with core count; expect less on a larger machine and more
on two cores.

Budget separately for the backlog to drain. The persister commits far slower
than the API accepts, so after a saturating run it keeps working for several
minutes — about 6 minutes after a 2-minute run in the recorded results. Wait
for it before reading the persistence numbers, or you are measuring how long you
waited.

Add roughly 5 minutes per extra run when characterizing a saturation point.
