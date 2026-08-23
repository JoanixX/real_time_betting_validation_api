# Load test results

Empty template. Fill it in from an actual k6 run; see `HOWTO.md` for the
procedure. Do not quote a number here that did not come from a run whose JSON
export is committed alongside it.

If a run saturated the system, record two rows: the saturation point and a
separately re-run sustainable regime below it. A single high row without its
sustainable counterpart overstates capacity.

## Runs

| Run | Date | Sustained throughput (req/s) | p50 (ms) | p95 (ms) | p99 (ms) | Error rate (%) | Duration | Peak VUs | Summary JSON |
|---|---|---|---|---|---|---|---|---|---|
|  |  |  |  |  |  |  |  |  |  |
|  |  |  |  |  |  |  |  |  |  |

Label each run in the first column, for example `saturation point` and
`sustainable regime`. Point the last column at the file the run wrote under
`backend/k6/results/`.

## Environment

Fill this in for each distinct machine the numbers were taken on. Latency figures
are meaningless without it.

| Field | Value |
|---|---|
| CPU (model, physical cores, threads) |  |
| RAM (total, type) |  |
| Storage (SSD/NVMe/HDD) |  |
| Operating system and kernel version |  |
| Rust version (`rustc --version`) |  |
| Build profile | release |
| k6 version (`k6 version`) |  |
| Postgres: local container or managed/cloud |  |
| Redis: local container or managed/cloud |  |
| If cloud, region and distance from the load generator |  |
| Load generator: same machine as the API, or separate |  |
| `RUST_LOG` level during the run |  |

A load generator sharing a machine with the service under test competes with it
for CPU. Note it here rather than leaving a reader to assume otherwise.

## Persistence check

The API acknowledges a bet once it is on the Redis stream, so HTTP metrics alone
do not show whether the write-behind path kept up. Record the post-run check from
step 5 of `HOWTO.md`.

| Field | Value |
|---|---|
| Bets accepted over HTTP (201 responses) |  |
| Rows in `bets` after the run |  |
| `XPENDING bets_stream bets_cg` immediately after the run |  |
| `XPENDING` after waiting for the backlog to drain |  |
| Time for the backlog to drain |  |

## Notes

Anything that would change how the numbers should be read: a stage that was
modified, a run that was discarded and why, background load on the machine,
thermal throttling on a laptop.
