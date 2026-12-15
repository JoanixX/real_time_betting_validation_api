import { useAuthStore } from '@/store/auth-store';
import axios from 'axios';
import { API_BASE_URL, ENDPOINTS } from './constants';
import type {
  ValidateBetRequest,
  ValidateBetResponse,
  PlaceBetResponse,
  BetHistoryEntry,
  CreateUserRequest,
  LoginRequest,
  AuthResponse,
  User,
  Match,
} from '@/types/domain';

const api = axios.create({
  baseURL: API_BASE_URL,
  timeout: 10_000,
  headers: {
    'Content-Type': 'application/json',
  },
});

api.interceptors.request.use((config) => {
  if (typeof window !== 'undefined') {
    const token = useAuthStore.getState().token;
    if (token) {
      config.headers.Authorization = `Bearer ${token}`;
    }
  }
  return config;
});

// Health Check
export async function checkHealth(): Promise<boolean> {
  try {
    const { status } = await api.get(ENDPOINTS.HEALTH_CHECK);
    return status === 200;
  } catch {
    return false;
  }
}

// Active matches snapshot
export async function fetchActiveMatches(): Promise<Match[]> {
  return (await api.get<Match[]>('/matches')).data;
}

export function errorMessage(err: unknown): string {
  if (axios.isAxiosError(err)) {
    return err.response?.data?.message || err.response?.data?.error || 'Could not complete the request';
  }
  return 'Unexpected error';
}

export async function validateBet(data: ValidateBetRequest): Promise<ValidateBetResponse> {
  const { data: result } = await api.post<ValidateBetResponse>(ENDPOINTS.BETS, data);
  return result;
}

export async function placeBet(data: ValidateBetRequest): Promise<PlaceBetResponse> {
  const { data: result } = await api.post<PlaceBetResponse>(ENDPOINTS.BETS, data);
  return result;
}

export async function fetchBetHistory(userId: string): Promise<BetHistoryEntry[]> {
  const { data } = await api.get<BetHistoryEntry[]>(`${ENDPOINTS.BETS}/history`, {
    params: { user_id: userId },
  });
  return data;
}

// Auth
export async function registerUser(data: CreateUserRequest): Promise<AuthResponse> {
  const { data: result } = await api.post<AuthResponse>(ENDPOINTS.REGISTER, data);
  return result;
}

export async function loginUser(data: LoginRequest): Promise<AuthResponse> {
  const { data: result } = await api.post<AuthResponse>(ENDPOINTS.LOGIN, data);
  return result;
}

export async function fetchCurrentUser(): Promise<User> {
  const { data } = await api.get<User>('/users/me');
  return data;
}

export default api;
