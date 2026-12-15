import { BET_STATUS, BET_SELECTION, MATCH_STATUS, WS_EVENTS } from '@/lib/constants';

export interface BetTicket {
  user_id: string;
  match_id: string;
  selection: BetSelection;
  amount: number;
  odds: number;
}

export type BetStatus = typeof BET_STATUS[keyof typeof BET_STATUS];
export type BetSelection = typeof BET_SELECTION[keyof typeof BET_SELECTION];

export interface ValidateBetRequest {
  request_id?: string;
  user_id: string;
  match_id: string;
  selection: string;
  amount: number;
  odds: number;
}

export type ValidateBetResponse = BetTicket;

export interface BetHistoryEntry {
  bet_id: string;
  user_id: string;
  match_id: string;
  home_team: string;
  away_team: string;
  selection: BetSelection;
  amount: number;   // integer cents
  odds: number;     // integer thousandths
  status: BetStatus;
  created_at: string; // ISO 8601
}

export interface PlaceBetResponse {
  bet_id: string;
  selection: BetSelection;
  status: BetStatus;
}

export interface User {
  balance_cents: number;
  id: string;
  email: string;
  name: string;
  created_at: string; // ISO 8601
}

export interface CreateUserRequest {
  email: string;
  password: string;
  name: string;
}

export interface LoginRequest {
  email: string;
  password: string;
}

export interface AuthResponse {
  token: string;
  status: 'Created' | 'Authenticated';
  user_id: string;
  name?: string;
}

export interface HealthCheckResponse {
  status: 'ok';
}

export interface ActivityLogEntry {
  timestamp: string;
  amount: number;
  latency_ms: number;
  status?: BetStatus;
}

export type WSEventType =
  | typeof WS_EVENTS.BET_ACCEPTED
  | typeof WS_EVENTS.BET_REJECTED
  | typeof WS_EVENTS.ODDS_UPDATED
  | typeof WS_EVENTS.MATCH_STATUS_CHANGED;

export interface BetEventPayload {
  bet_id: string;
  user_id: string;
  match_id: string;
  amount: number;
  odds: number;
  status: BetStatus;
}

export interface WSBetAcceptedEvent {
  type: typeof WS_EVENTS.BET_ACCEPTED;
  payload: BetEventPayload;
}

export interface WSBetRejectedEvent {
  type: typeof WS_EVENTS.BET_REJECTED;
  payload: BetEventPayload;
}

export interface WSOddsUpdate {
  type: typeof WS_EVENTS.ODDS_UPDATED;
  payload: {
    match_id: string;
    odds: number;
    timestamp: number;
  };
}

export type MatchStatus = typeof MATCH_STATUS[keyof typeof MATCH_STATUS];

export interface Match {
  id: string;
  home_team: string;
  away_team: string;
  status: MatchStatus;
  odds: number; // initial decimal price
}

export interface WSMatchStatusEvent {
  type: typeof WS_EVENTS.MATCH_STATUS_CHANGED;
  payload: {
    match_id: string;
    status: MatchStatus;
  };
}

export type WSEvent = WSBetAcceptedEvent | WSBetRejectedEvent | WSOddsUpdate | WSMatchStatusEvent;

export interface WSEventPayloadMap {
  [WS_EVENTS.BET_ACCEPTED]: BetEventPayload;
  [WS_EVENTS.BET_REJECTED]: BetEventPayload;
  [WS_EVENTS.ODDS_UPDATED]: WSOddsUpdate['payload'];
  [WS_EVENTS.MATCH_STATUS_CHANGED]: WSMatchStatusEvent['payload'];
}
