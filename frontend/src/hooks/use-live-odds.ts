'use client';

import { useOddsStore, useMatchOdds, useMatchOddsTimestamp } from '@/store/odds-store';

export function useLiveOdds(matchId: string) {
  const odds = useMatchOdds(matchId);
  const lastUpdated = useMatchOddsTimestamp(matchId);

  return {
    odds,
    lastUpdated,
  };
}

export function useAllLiveOdds() {
  return useOddsStore((s) => s.odds);
}
