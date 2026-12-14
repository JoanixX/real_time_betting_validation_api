'use client';

import { useEffect, useState } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { getSocketClient, type ConnectionState } from '@/lib/socket';
import { useOddsStore } from '@/store/odds-store';
import { WS_EVENTS } from '@/lib/constants';
import type { Match } from '@/types/domain';

export function useSocket(matches: Match[]) {
  const [state, setState] = useState<ConnectionState>('disconnected');
  const queryClient = useQueryClient();
  const updateOdds = useOddsStore(s => s.updateOdds);

  useEffect(() => {
    const socket = getSocketClient();
    const unsubscribe = socket.onStateChange(next => {
      setState(next);
      if (next === 'connected') {
        queryClient.invalidateQueries({ queryKey: ['matches', 'active'] });
      }
    });
    const stopOdds = socket.on(WS_EVENTS.ODDS_UPDATED, p => updateOdds(p.match_id, p.odds));
    socket.connect();
    return () => {
      unsubscribe();
      stopOdds();
      socket.disconnect();
    };
  }, [queryClient, updateOdds]);

  const ids = matches.map(m => m.id).sort().join(',');
  useEffect(() => {
    if (state !== 'connected' || !ids) return;
    const client = getSocketClient();
    const events = ids.split(',');
    events.forEach(id => client.subscription(id, true));
    return () => events.forEach(id => client.subscription(id, false));
  }, [state, ids]);

  return state;
}
