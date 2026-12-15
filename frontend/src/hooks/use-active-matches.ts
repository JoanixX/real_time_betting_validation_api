'use client';

import { useQuery } from '@tanstack/react-query';
import { fetchActiveMatches } from '@/lib/api';
import { useOddsStore } from '@/store/odds-store';
import { useEffect } from 'react';

export function useActiveMatches() {
  const query = useQuery({
    queryKey: ['matches', 'active'],
    queryFn: fetchActiveMatches,
    staleTime: 10_000,
    refetchInterval: 10000,
  });

  const updateOddsBatch = useOddsStore((s) => s.updateOddsBatch);

  // Restore the latest snapshot on reconnect and during periodic refreshes.
  useEffect(() => {
    if (query.data) {
      const updates = query.data.map((m) => ({
        match_id: m.id,
        odds: m.odds,
      }));
      updateOddsBatch(updates);
    }
  }, [query.data, updateOddsBatch]);

  return query;
}
