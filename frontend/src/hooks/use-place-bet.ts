'use client';

import { useMutation, useQueryClient } from '@tanstack/react-query';
import { placeBet, errorMessage } from '@/lib/api';
import { useBettingStore } from '@/store/betting-store';
import type { ValidateBetRequest } from '@/types/domain';
import { toast } from 'sonner';

export function usePlaceBet() {
  const client = useQueryClient();
  const addLogEntry = useBettingStore(s => s.addLogEntry);
  return useMutation({
    mutationFn: async (request: ValidateBetRequest) => {
      const start = performance.now();
      const result = await placeBet(request);
      return { result, latency: Math.round(performance.now() - start) };
    },
    onSuccess: ({ result, latency }, request) => {
      addLogEntry({ timestamp: new Date().toISOString(), amount: request.amount,
        latency_ms: latency, status: result.status });
      client.invalidateQueries({ queryKey: ['bet-history'] });
      client.invalidateQueries({ queryKey: ['current-user'] });
      toast.success('Bet accepted', { description: `$${request.amount} · ${latency} ms` });
    },
    onError: (err) => {
      client.invalidateQueries({ queryKey: ['matches'] });
      toast.error(errorMessage(err));
    },
  });
}
