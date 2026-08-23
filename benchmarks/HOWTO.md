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
RUST_LOG=warn cargo run --release
```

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

To find the sustainable regime, lower the peak stage in `load_test.js` (or
override the VU count) and re-run until the error rate holds near zero.

## Time budget

| Step | Cold | Warm |
|---|---|---|
| 1. Start datastores | 1 min | 15 s |
| 2. Build and start API | 10-20 min | 30 s |
| 3. Smoke test | 10 s | 10 s |
| 4. Load run | 3 min | 3 min |
| 5. Persistence check | 1 min | 1 min |
| Total | about 15-25 min | about 5 min |

Add roughly 5 minutes per extra run when characterizing a saturation point.
