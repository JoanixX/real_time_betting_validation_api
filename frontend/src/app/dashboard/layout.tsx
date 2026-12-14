'use client';

import { useEffect } from 'react';
import api from '@/lib/api';
import Link from 'next/link';
import { useRouter } from 'next/navigation';
import { useQueryClient } from '@tanstack/react-query';
import { useCurrentUser } from '@/hooks/use-user-history';
import { useAuthStore } from '@/store/auth-store';
import { useBettingStore } from '@/store/betting-store';
import { useSelectionsStore } from '@/store/selections-store';
import { Button } from '@/components/ui/button';
import { isAxiosError } from 'axios';

export default function DashboardLayout({ children }: { children: React.ReactNode }) {
  const router = useRouter();
  const client = useQueryClient();
  const { data, error } = useCurrentUser();
  const expired = isAxiosError(error) && error.response?.status === 401;
  const logout = useAuthStore(s => s.logout);

  useEffect(() => {
    if (expired) {
      logout();
      client.clear();
      useBettingStore.getState().clearLog();
      useSelectionsStore.getState().clearSelection();
      router.replace('/login');
    }
  }, [client, expired, logout, router]);

  if (error && !expired) return <p role="alert" className="p-6">Could not load your account. Please try again.</p>;
  if (!data || expired) return <p className="p-6">Checking session…</p>;

  return (
    <div className="min-h-screen bg-background">
      <header className="flex flex-wrap items-center gap-5 border-b px-6 py-4">
        <Link className="font-semibold" href="/dashboard">Live betting</Link>
        <Link href="/dashboard/history">History</Link>
        <span className="ml-auto">{data.name} · Demo balance ${(data.balance_cents / 100).toFixed(2)}</span>
        <Button variant="outline" onClick={async () => {
          try { await api.post('/logout'); }
          catch { /* Always clear the browser session when offline. */ }
          logout();
          window.location.replace('/login');
        }}>Sign out</Button>
      </header>
      <div className="p-6">{children}</div>
    </div>
  );
}
