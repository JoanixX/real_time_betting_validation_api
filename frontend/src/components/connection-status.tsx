'use client';

import { Badge } from '@/components/ui/badge';
import type { ConnectionState } from '@/lib/socket';
import { cn } from '@/lib/utils';
import { Wifi, WifiOff, RefreshCw } from 'lucide-react';

export function ConnectionStatus({ connectionState }: { connectionState: ConnectionState }) {

  const config = {
    connected: {
      variant: 'default' as const,
      icon: Wifi,
      label: 'Connected',
      className: 'bg-green-600 hover:bg-green-600',
    },
    connecting: {
      variant: 'secondary' as const,
      icon: RefreshCw,
      label: 'Connecting...',
      className: 'animate-pulse',
    },
    reconnecting: {
      variant: 'secondary' as const,
      icon: RefreshCw,
      label: 'Reconnecting...',
      className: 'animate-pulse',
    },
    disconnected: {
      variant: 'destructive' as const,
      icon: WifiOff,
      label: 'Disconnected',
      className: '',
    },
  };

  const { variant, icon: Icon, label, className } = config[connectionState];

  return (
    <Badge variant={variant} className={cn('gap-1', className)}>
      <Icon className="h-3 w-3" />
      {label}
    </Badge>
  );
}
