'use client';

import Link from 'next/link';
import { useRouter } from 'next/navigation';
import { useState, type FormEvent } from 'react';
import { loginUser, registerUser, errorMessage } from '@/lib/api';
import { useAuthStore } from '@/store/auth-store';
import { Button } from './ui/button';
import { Input } from './ui/input';

export function AuthForm({ mode }: { mode: 'register' | 'login' }) {
  const registering = mode === 'register';
  const router = useRouter();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const login = useAuthStore(s => s.login);
  const title = registering ? 'Create account' : 'Sign in';

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const data = new FormData(event.currentTarget);
    const email = String(data.get('email')).trim();
    const password = String(data.get('password'));
    setBusy(true);
    setError('');
    try {
      login(registering
        ? await registerUser({ name: String(data.get('name')).trim(), email, password })
        : await loginUser({ email, password }));
      router.replace('/dashboard');
    } catch (err) {
      setError(errorMessage(err));
      setBusy(false);
    }
  }

  return (
    <main className="grid min-h-screen place-items-center bg-muted p-6">
      <form onSubmit={submit} className="w-full max-w-sm space-y-5 rounded-xl border bg-card p-8 shadow-sm">
        <p className="text-sm text-muted-foreground">Live betting · Demo</p>
        <h1 className="text-2xl font-semibold">{title}</h1>
        {registering && <label className="block">Name<Input name="name" autoComplete="name" required /></label>}
        <label className="block">Email<Input name="email" type="email" autoComplete="email" required /></label>
        <label className="block">Password<Input name="password" type="password" minLength={8}
          autoComplete={registering ? 'new-password' : 'current-password'} required /></label>
        {error && <p role="alert" className="text-sm text-destructive">{error}</p>}
        <Button className="w-full" disabled={busy}>{busy ? 'Working…' : title}</Button>
        <Link className="block text-center text-sm underline" href={registering ? '/login' : '/register'}>
          {registering ? 'Sign in to an existing account' : 'Create an account'}
        </Link>
      </form>
    </main>
  );
}
