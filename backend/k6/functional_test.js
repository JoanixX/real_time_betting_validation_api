// Single-pass smoke test of the public HTTP surface: health check, register,
// login, place bet. Run this before load_test.js — it fails fast and readably
// if the stack is misconfigured, whereas a broken load run just reports a high
// error rate.
//
// Usage:
//   k6 run functional_test.js
//   BASE_URL=http://localhost:8000 k6 run functional_test.js

import http from 'k6/http';
import { check } from 'k6';

const BASE_URL = __ENV.BASE_URL || 'http://localhost:8000';

export const options = {
  vus: 1,
  iterations: 1,
  thresholds: { checks: ["rate==1"] },
};

export default function () {
  const email = `smoketest_${__VU}_${__ITER}_${Date.now()}@example.com`;
  const password = 'StrongPassword123!';
  const json = { headers: { 'Content-Type': 'application/json' } };

  // 1. health check
  const healthRes = http.get(`${BASE_URL}/health_check`);
  check(healthRes, {
    'health check status is 200': (r) => r.status === 200,
  });

  // 2. register
  const registerRes = http.post(
    `${BASE_URL}/register`,
    JSON.stringify({ email, password, name: 'Smoke Test User' }),
    json,
  );

  check(registerRes, {
    'register status is 200': (r) => r.status === 200,
    'register returns user_id': (r) => {
      try {
        return JSON.parse(r.body).user_id !== undefined;
      } catch (e) {
        return false;
      }
    },
  });

  // 3. login
  const loginRes = http.post(`${BASE_URL}/login`, JSON.stringify({ email, password }), json);

  let userId = null;
  check(loginRes, {
    'login status is 200': (r) => r.status === 200,
    'login returns user_id': (r) => {
      try {
        userId = JSON.parse(r.body).user_id;
        return userId !== undefined;
      } catch (e) {
        return false;
      }
    },
  });

  if (!userId) {
    console.error('Skipping the bet check: login did not return a user_id.');
    return;
  }

  // 4. place a bet. The handler answers 201 once the ticket is on the Redis
  // stream; the status field comes from BetStatus::as_str(), which is
  // uppercase (see backend/src/domain/models.rs).
  json.headers.Authorization = 'Bearer ' + JSON.parse(loginRes.body).token;
  const betRes = http.post(
    `${BASE_URL}/bets`,
    JSON.stringify({
      user_id: userId,
      match_id: '223e4567-e89b-12d3-a456-426614174000',
      selection: 'HomeWin',
      amount: 50.0,
      odds: 2.1,
    }),
    json,
  );

  check(betRes, {
    'place bet status is 201': (r) => r.status === 201,
    'bet is accepted': (r) => {
      try {
        return JSON.parse(r.body).status === 'ACCEPTED';
      } catch (e) {
        return false;
      }
    },
  });

  if (betRes.status !== 201) {
    console.error(`Bet rejected (${betRes.status}): ${betRes.body}`);
  }
}
