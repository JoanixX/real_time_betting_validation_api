'use client';

import { create } from 'zustand';

// All balance adjustments use integer cents.
interface BalanceState {
  balance: number;

  setBalance: (amountCents: number) => void;
  decreaseBalanceOptimistic: (amountCents: number) => void;
  rollbackBalance: (amountCents: number) => void;
}

export const useBalanceStore = create<BalanceState>((set) => ({
  balance: 0,

  setBalance: (amountCents) => set({ balance: Math.trunc(amountCents) }),

  decreaseBalanceOptimistic: (amountCents) =>
    set((state) => ({
      balance: state.balance - Math.trunc(amountCents),
    })),

  rollbackBalance: (amountCents) =>
    set((state) => ({
      balance: state.balance + Math.trunc(amountCents),
    })),
}));
