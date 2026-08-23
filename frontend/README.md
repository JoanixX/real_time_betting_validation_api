# Frontend — real-time betting dashboard

Next.js 14 (App Router) client for the Rust API in [`backend/`](../backend). It
shows live odds, places bets, and displays bet history. This is a demonstration
client used to exercise the engine by hand; it is not part of the service, and it
is marked `linguist-vendored` in `.gitattributes` so it does not dominate the
repository's language statistics.

## Stack

- **Framework**: Next.js 14 (App Router, server and client components)
- **Language**: TypeScript, strict mode
- **Client state**: Zustand, split into one store per update stream
  (`odds-store`, `balance-store`, `selections-store`, `auth-store`,
  `betting-store`)
- **REST snapshots**: TanStack Query
- **Live updates**: native WebSocket with exponential-backoff reconnection
- **Notifications**: Sonner
- **Money**: integer cents on the client as well as the server, so the two never
  disagree by a rounding step
- **Styling**: Tailwind CSS + shadcn/ui
- **HTTP client**: Axios with an auth interceptor
- **Formatting**: `Intl.NumberFormat` with a single `en-US` / `USD` formatter
  instantiated outside the render path

## Layout

```
src/
├── app/                      Next.js routes (App Router)
│   ├── (auth)/               login and registration
│   ├── dashboard/            main view
│   │   └── history/          bet history
│   ├── layout.tsx            root layout with providers
│   └── page.tsx              landing page
├── components/
│   ├── ui/                   shadcn/ui primitives
│   ├── balance-indicator.tsx live balance with a direct-DOM flash effect
│   ├── betting-slip.tsx      single-bet slip
│   ├── live-odds-row.tsx     one odds row, flashed on change
│   └── live-odds-table.tsx
├── hooks/
│   ├── use-live-odds.ts      per-match selector against the odds store
│   ├── use-place-bet.ts      REST mutation, pending bet, toast
│   ├── use-socket.ts         WebSocket deltas into the stores
│   └── use-active-matches.ts initial REST snapshot
├── lib/
│   ├── api.ts                Axios client
│   ├── socket.ts             WebSocket client with reconnect and heartbeat
│   └── constants.ts          mirrors the Rust enums
├── store/                    Zustand stores
└── types/
    └── domain.ts             TypeScript mirror of the Rust domain types
```

## Design decisions

1. **Snapshot then deltas.** TanStack Query fetches the initial state over REST,
   and the WebSocket then patches the stores in place. When the socket drops, the
   snapshot is refetched rather than the UI being left with stale odds, so a
   reconnection cannot silently leave the user betting against a price that no
   longer exists.
2. **Flash effects bypass the React render cycle.** The odds rows and the balance
   indicator apply their highlight by mutating `classList` through a `useRef`
   rather than by setting state, with the clearing timeout cancelled on unmount
   to avoid a leak (`components/balance-indicator.tsx`). Highlights are a purely
   visual concern; routing them through React state would re-render a subtree on
   every price tick for no functional benefit.
3. **Optimistic updates in integer cents.** All client-side arithmetic is on
   integers. The UI debits the balance locally as soon as a bet is submitted and
   rolls back if the backend rejects it, which keeps the displayed balance
   consistent with the server's own integer-cent domain.
4. **Split stores rather than one.** Odds updates arrive far more often than
   auth or history changes. Keeping them in separate Zustand stores means a price
   tick only wakes the components subscribed to prices.

## Running locally

```bash
npm install
npm run dev
```

Serves on `http://localhost:3000`. Live data requires the Rust API from
[`backend/`](../backend) to be running; see the root
[README](../README.md) for how to start it.

## Production build

```bash
npm run build
npm start
```

The build uses `output: 'standalone'` to produce a self-contained bundle for a
container image.

## Environment variables

Create `.env` in `frontend/`:

```env
NEXT_PUBLIC_API_URL=http://localhost:8000
NEXT_PUBLIC_WS_URL=ws://localhost:8000
```
