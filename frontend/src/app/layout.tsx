import type { Metadata } from 'next';
import localFont from 'next/font/local';
import './globals.css';
import { QueryProvider } from '@/components/providers';
import { Toaster } from '@/components/ui/sonner';

const inter = localFont({ src: './fonts/GeistVF.woff' });

export const metadata: Metadata = {
  title: 'Bet validation engine',
  description: 'Demo of the Rust bet validation engine with live WebSocket odds and REST submissions.',
};

export default function RootLayout({
  children,
}: {
  children: React.ReactNode;
}) {
  return (
    <html lang="en">
      <body className={inter.className}>
        <QueryProvider>
          {children}
        </QueryProvider>
        <Toaster richColors position="top-right" />
      </body>
    </html>
  );
}
