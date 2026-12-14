'use client';

import { create } from 'zustand';
import type { ActivityLogEntry, BetTicket, BetStatus } from '@/types/domain';
import { ACTIVITY_LOG_MAX_ENTRIES } from '@/lib/constants';

interface PendingBet {
  bet_id: string;
  ticket: BetTicket;
  submittedAt: number;
}

interface BettingState {
  lastBet: BetTicket | null;
  activityLog: ActivityLogEntry[];
  isOnline: boolean;
  pendingBets: Map<string, PendingBet>;

  addLogEntry: (entry: ActivityLogEntry) => void;
  setLastBet: (bet: BetTicket) => void;
  setOnline: (status: boolean) => void;
  clearLog: () => void;

  addPendingBet: (betId: string, ticket: BetTicket) => void;
  resolveBet: (betId: string, status: BetStatus) => void;
}

export const useBettingStore = create<BettingState>((set) => ({
  lastBet: null,
  activityLog: [],
  isOnline: false,
  pendingBets: new Map(),

  // Retain only the most recent activity for the dashboard.
  addLogEntry: (entry) => set((state) => ({
    activityLog: [
      entry,
      ...state.activityLog,
    ].slice(0, ACTIVITY_LOG_MAX_ENTRIES),
  })),

  setLastBet: (bet) => set({ lastBet: bet }),

  setOnline: (status) => set({ isOnline: status }),

  clearLog: () => set({ activityLog: [] }),

  addPendingBet: (betId, ticket) =>
    set((state) => {
      const next = new Map(state.pendingBets);
      next.set(betId, { bet_id: betId, ticket, submittedAt: Date.now() });
      return { pendingBets: next };
    }),

  resolveBet: (betId, status) =>
    set((state) => {
      const next = new Map(state.pendingBets);
      const pending = next.get(betId);
      next.delete(betId);

      if (!pending) return { pendingBets: next };

      const latency = Date.now() - pending.submittedAt;
      return {
        pendingBets: next,
        lastBet: pending.ticket,
        activityLog: [
          {
            timestamp: new Date().toISOString(),
            amount: pending.ticket.amount,
            latency_ms: latency,
            status,
          },
          ...state.activityLog,
        ].slice(0, ACTIVITY_LOG_MAX_ENTRIES),
      };
    }),
}));
