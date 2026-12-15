// Load profile for POST /bets.
//
// Local mode seeds the match and funds each registered account.
// Spread load across real sessions so no individual account drains.
// Usage:
//   k6 run load_test.js
//   BASE_URL=http://localhost:8000 USER_POOL=20 k6 run load_test.js

import http from 'k6/http';
import { check, sleep } from 'k6';

const BASE_URL = __ENV.BASE_URL || 'http://localhost:8000';

// Registration is Argon2-hashed and deliberately slow, so the pool is kept
// small enough to finish inside setupTimeout. Every user starts from the same
// auto-initialized balance, so the pool only has to be large enough that no
// single user drains it during the run.
const USER_POOL = parseInt(__ENV.USER_POOL || '20', 10);

// Override only with another pre-priced match.
const MATCH_ID = __ENV.MATCH_ID || '123e4567-e89b-12d3-a456-426614174000';
const ODDS = 1.85;
const STAKE = 10.5;

// Think time between iterations, and the peak of the load profile. Both are
// overridable because a run with think time measures the offered load, not the
// system's ceiling: to look for a saturation point, set SLEEP=0 and raise
// PEAK_VUS until the error rate or latency breaks down. Note that the per-IP
// rate limiter caps any single-host run at 5000 req/s, so a saturation point
// found above that is the limiter's, not the service's.
const SLEEP = parseFloat(__ENV.SLEEP !== undefined ? __ENV.SLEEP : '0.1');
const PEAK_VUS = parseInt(__ENV.PEAK_VUS || '200', 10);

export const options = {
  stages: [
    { duration: '30s', target: Math.max(1, Math.round(PEAK_VUS / 4)) },
    { duration: '1m', target: PEAK_VUS },
    { duration: '30s', target: 0 },
  ],
  thresholds: {
    http_req_duration: ['p(95)<50'],
    http_req_failed: ['rate<0.01'],
  },
  // The default summary reports p90/p95 only. p50 and p99 are reported
  // because the results table in benchmarks/ asks for them.
  summaryTrendStats: ['avg', 'min', 'med', 'max', 'p(50)', 'p(90)', 'p(95)', 'p(99)'],
  setupTimeout: '180s',
};

export function setup() {
  const users = [];
  const run = Date.now();

  for (let i = 0; i < USER_POOL; i += 1) {
    const payload = JSON.stringify({
      email: `loadtest_${run}_${i}@example.com`,
      password: 'StrongPassword123!',
      name: `Load Test User ${i}`,
    });

    const res = http.post(`${BASE_URL}/register`, payload, {
      headers: { 'Content-Type': 'application/json' },
    });

    if (res.status === 200) {
      users.push(JSON.parse(res.body));
    } else {
      console.error(`setup: register failed (${res.status}): ${res.body}`);
    }
  }

  if (users.length === 0) {
    throw new Error(
      'setup: could not register any user. Is the API up and connected to Postgres?',
    );
  }

  console.log(`setup: registered ${users.length}/${USER_POOL} users`);
  return { users };
}

export default function (data) {
  const user = data.users[__VU % data.users.length];

  const payload = JSON.stringify({
    user_id: user.user_id,
    match_id: MATCH_ID,
    selection: 'HomeWin',
    amount: STAKE,
    odds: ODDS,
  });

  const res = http.post(`${BASE_URL}/bets`, payload, {
    headers: { 'Content-Type': 'application/json', Authorization: 'Bearer ' + user.token },
  });

  check(res, {
    'bet accepted (201)': (r) => r.status === 201,
  });

  if (SLEEP > 0) {
    sleep(SLEEP);
  }
}

// Writes the run to a JSON file so the numbers can be committed next to the
// results table instead of living in terminal scrollback, and prints a short
// stdout digest. The formatter is written inline rather than pulled from
// jslib.k6.io so the script stays runnable without network access at run time.
export function handleSummary(data) {
  // setup_data contains live bearer tokens. Never export it with the metrics.
  delete data.setup_data;
  const stamp = new Date().toISOString().replace(/[:.]/g, '-');
  const d = data.metrics.http_req_duration ? data.metrics.http_req_duration.values : {};
  const failed = data.metrics.http_req_failed ? data.metrics.http_req_failed.values : {};
  const reqs = data.metrics.http_reqs ? data.metrics.http_reqs.values : {};

  const ms = (v) => (typeof v === 'number' ? v.toFixed(2) + 'ms' : 'n/a');
  const lines = [
    '',
    '  requests          ' + (reqs.count !== undefined ? reqs.count : 'n/a'),
    '  throughput        ' + (reqs.rate !== undefined ? reqs.rate.toFixed(2) + ' req/s' : 'n/a'),
    '  error rate        ' + (failed.rate !== undefined ? (failed.rate * 100).toFixed(2) + '%' : 'n/a'),
    '  http_req_duration p50=' + ms(d['p(50)']) + '  p95=' + ms(d['p(95)']) + '  p99=' + ms(d['p(99)']),
    '                    avg=' + ms(d.avg) + '  max=' + ms(d.max),
    '',
    '  Copy these into benchmarks/RESULTS.md.',
    '',
  ];

  const out = {};
  out['stdout'] = lines.join('\n');
  out['results/load_test_' + stamp + '.json'] = JSON.stringify(data, null, 2);
  return out;
}
