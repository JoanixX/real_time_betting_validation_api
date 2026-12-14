import { clsx, type ClassValue } from 'clsx';
import { twMerge } from 'tailwind-merge';

// Resolve competing Tailwind utilities after filtering conditional classes.
export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs));
}

export function formatLatency(ms: number): string {
  return ms < 1 ? '<1ms' : `${ms.toFixed(1)}ms`;
}

export function generateUUID(): string {
  return crypto.randomUUID();
}
