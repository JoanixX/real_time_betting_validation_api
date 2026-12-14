'use client';

import { useCallback } from 'react';
import {
  Card,
  CardContent,
  CardDescription,
  CardFooter,
  CardHeader,
  CardTitle,
} from '@/components/ui/card';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Badge } from '@/components/ui/badge';
import { useSelectionsStore } from '@/store/selections-store';
import { useAuthStore } from '@/store/auth-store';
import { usePlaceBet } from '@/hooks/use-place-bet';
import { Trash2, Send, AlertCircle } from 'lucide-react';

export function BettingSlip() {
  const selection = useSelectionsStore((s) => s.selection);
  const clearSelection = useSelectionsStore((s) => s.clearSelection);
  const updateAmount = useSelectionsStore((s) => s.updateAmount);
  const userId = useAuthStore((s) => s.user_id);

  const { mutate: placeBet, isPending } = usePlaceBet();

  // Match SQL settlement, which truncates fractional cents per ticket.
  const cents = Math.round((selection?.amount ?? 0) * 100);
  const validAmount = Number.isSafeInteger(cents) && cents > 0 && cents / 100 === selection?.amount;
  const payout = validAmount && selection
    ? (Number(BigInt(cents) * BigInt(Math.round(selection.odds * 1000)) / BigInt(1000)) / 100).toFixed(2)
    : '—';

  const handleSubmit = useCallback(() => {
    if (!selection || !userId) return;
    placeBet({
      request_id: selection.requestId,
      user_id: userId,
      selection: 'HomeWin',
      match_id: selection.matchId,
      amount: selection.amount,
      odds: selection.odds,
    }, { onSuccess: clearSelection });
  }, [userId, selection, placeBet, clearSelection]);

  const handleAmountChange = useCallback(
    (value: string) => {
      const num = parseFloat(value);
      if (!isNaN(num) && num >= 0) {
        updateAmount(num);
      }
    },
    [updateAmount]
  );

  return (
    <Card className="flex h-full flex-col">
      <CardHeader>
        <div className="flex items-center justify-between">
          <div>
            <CardTitle className="text-lg">Bet slip</CardTitle>
            <CardDescription>
              {!selection
                ? 'Select odds to place a bet'
                : 'One selection'}
            </CardDescription>
          </div>
          {selection && (
            <Button
              variant="ghost"
              size="sm"
              onClick={clearSelection}
              className="text-muted-foreground"
            >
              Close
            </Button>
          )}
        </div>
      </CardHeader>

      <CardContent className="flex-1 space-y-3 overflow-y-auto">
        {!selection ? (
          <div className="flex flex-col items-center justify-center py-8 text-center text-muted-foreground">
            <AlertCircle className="mb-2 h-8 w-8" />
            <p className="text-sm">
              Select &ldquo;Bet&rdquo; on a match to add it to your slip.
            </p>
          </div>
        ) : (
          <div className="rounded-lg border bg-muted/30 p-3">
            <div className="mb-2 flex items-start justify-between">
              <div className="flex-1">
                <p className="text-sm font-medium">
                  {selection.homeTeam} vs {selection.awayTeam}
                </p>
                <Badge variant="outline" className="mt-1">
                  Home win · Odds {selection.odds.toFixed(3)}
                </Badge>
              </div>
              <Button
                variant="ghost"
                size="icon"
                className="h-8 w-8 text-muted-foreground hover:text-destructive"
                onClick={clearSelection}
              >
                <Trash2 className="h-4 w-4" />
              </Button>
            </div>
            <div className="flex items-center gap-2">
              <span className="text-xs text-muted-foreground">$</span>
              <Input
                type="number"
                min={0}
                step={0.01}
                value={selection.amount}
                onChange={(e) => handleAmountChange(e.target.value)}
                className="h-8 text-sm"
              />
              <span className="whitespace-nowrap text-xs text-muted-foreground">
                → ${payout}
              </span>
            </div>
          </div>
        )}
      </CardContent>

      {selection && (
        <CardFooter className="flex-col space-y-3 border-t pt-4">
          <div className="flex w-full justify-between text-sm">
            <span className="text-muted-foreground">Stake</span>
            <span className="font-medium">${selection.amount.toFixed(2)}</span>
          </div>
          <div className="flex w-full justify-between text-sm">
            <span className="text-muted-foreground">Potential payout</span>
            <span className="font-bold text-green-500">
              ${payout}
            </span>
          </div>
          <Button
            className="w-full"
            size="lg"
            onClick={handleSubmit}
            disabled={isPending || !validAmount}
          >
            {isPending ? (
              <span className="animate-pulse">Placing bet...</span>
            ) : (
              <>
                <Send className="mr-2 h-4 w-4" />
                Place bet
              </>
            )}
          </Button>
        </CardFooter>
      )}
    </Card>
  );
}
