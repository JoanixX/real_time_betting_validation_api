'use client';

import { useQuery } from '@tanstack/react-query';
import { checkHealth } from '@/lib/api';
import { HEALTH_CHECK_INTERVAL_MS } from '@/lib/constants';
import { useBettingStore } from '@/store/betting-store';
import { useEffect } from 'react';

// The health check measures API reachability, independent of the odds socket.
export function useHealthCheck() {
  const setOnline = useBettingStore((s) => s.setOnline);

  const query = useQuery({
    queryKey: ['health-check'],
    queryFn: checkHealth,
    refetchInterval: HEALTH_CHECK_INTERVAL_MS,
    retry: 1,
  });

  useEffect(() => {
    setOnline(query.data === true);
  }, [query.data, setOnline]);

  return query;
}
