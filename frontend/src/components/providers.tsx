'use client';

import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { useState, type ReactNode } from 'react';

export const QUERY_STALE_TIMES = {
  HEALTH_CHECK: 30_000,
  BET_HISTORY: 5 * 60 * 1_000,
  USER_PROFILE: Infinity,
} as const;

export function QueryProvider({ children }: { children: ReactNode }) {
  // Keep a single query cache for the lifetime of this provider.
  const [queryClient] = useState(
    () =>
      new QueryClient({
        defaultOptions: {
          queries: {
            refetchOnWindowFocus: false,
            retry: 1,
            staleTime: QUERY_STALE_TIMES.HEALTH_CHECK,
            gcTime: 10 * 60 * 1_000,
          },
          mutations: {
            retry: 0,
          },
        },
      })
  );

  return (
    <QueryClientProvider client={queryClient}>
      {children}
    </QueryClientProvider>
  );
}
