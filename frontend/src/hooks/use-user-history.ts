'use client';

import { useQuery } from '@tanstack/react-query';
import { fetchBetHistory, fetchCurrentUser } from '@/lib/api';
import { QUERY_STALE_TIMES } from '@/components/providers';

export function useUserHistory(userId: string | null) {
  return useQuery({
    queryKey: ['bet-history', userId],
    queryFn: () => fetchBetHistory(userId!),
    enabled: !!userId,
    staleTime: QUERY_STALE_TIMES.BET_HISTORY,
    refetchInterval: 5000,
  });
}

export function useCurrentUser() {
  return useQuery({
    queryKey: ['current-user'],
    queryFn: fetchCurrentUser,
    staleTime: QUERY_STALE_TIMES.USER_PROFILE,
    refetchInterval: 10000,
    retry: false,
  });
}
