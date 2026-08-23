import type { Metadata } from 'next';
import { Inter } from 'next/font/google';
import './globals.css';
import { QueryProvider } from '@/components/providers';
import { Toaster } from '@/components/ui/sonner';

const inter = Inter({ subsets: ['latin'] });

export const metadata: Metadata = {
  title: 'Motor de Validación de Apuestas',
  description: 'Cliente de demostración para el motor de validación de apuestas en Rust: cuotas en vivo por WebSocket y apuestas vía REST.',
};

// root layout — Server Component
// envuelve toda la app con el provider de TanStack Query
export default function RootLayout({
  children,
}: {
  children: React.ReactNode;
}) {
  return (
    <html lang="es">
      <body className={inter.className}>
        <QueryProvider>
          {children}
        </QueryProvider>
        <Toaster richColors position="top-right" />
      </body>
    </html>
  );
}