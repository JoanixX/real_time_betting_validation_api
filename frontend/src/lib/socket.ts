import { WS_BASE_URL } from "./constants";
import type { WSEvent, WSEventType, WSEventPayloadMap } from "@/types/domain";

interface SocketConfig {
  url: string;
  reconnect: boolean;
  reconnectBaseDelay: number; // initial retry delay in milliseconds
  reconnectMaxDelay: number; // maximum retry delay in milliseconds
  reconnectMaxAttempts: number;
  heartbeatInterval: number; // ping interval in milliseconds
  heartbeatTimeout: number; // pong timeout in milliseconds
}

const DEFAULT_CONFIG: SocketConfig = {
  url: WS_BASE_URL,
  reconnect: true,
  reconnectBaseDelay: 1_000,
  reconnectMaxDelay: 30_000,
  reconnectMaxAttempts: 15,
  heartbeatInterval: 30_000,
  heartbeatTimeout: 5_000,
};

type ConnectionHandler = () => void;
type ErrorHandler = (error: Event) => void;
type EventCallback<T = unknown> = (payload: T) => void;

export type ConnectionState =
  | "disconnected"
  | "connecting"
  | "connected"
  | "reconnecting";

interface QueuedMessage {
  data: string;
  timestamp: number;
}

/** Shared WebSocket with jittered retries, queued messages and a heartbeat. */
export class NativeSocketClient {
  private static instance: NativeSocketClient | null = null;

  private ws: WebSocket | null = null;
  private config: SocketConfig;
  private state: ConnectionState = "disconnected";
  private reconnectAttempts = 0;
  private reconnectTimer: ReturnType<typeof setTimeout> | null = null;
  private heartbeatTimer: ReturnType<typeof setInterval> | null = null;
  private heartbeatTimeoutTimer: ReturnType<typeof setTimeout> | null = null;

  private messageQueue: QueuedMessage[] = [];
  private readonly maxQueueSize = 100;

  private eventListeners = new Map<string, Set<EventCallback>>();
  private onConnectHandlers = new Set<ConnectionHandler>();
  private onDisconnectHandlers = new Set<ConnectionHandler>();
  private onErrorHandlers = new Set<ErrorHandler>();
  private onStateChangeHandlers = new Set<EventCallback<ConnectionState>>();

  private constructor(config: Partial<SocketConfig> = {}) {
    this.config = { ...DEFAULT_CONFIG, ...config };
  }

  // Singleton
  static getInstance(config?: Partial<SocketConfig>): NativeSocketClient {
    if (!NativeSocketClient.instance) {
      NativeSocketClient.instance = new NativeSocketClient(config);
    }
    return NativeSocketClient.instance;
  }

  static resetInstance(): void {
    NativeSocketClient.instance?.disconnect();
    NativeSocketClient.instance = null;
  }

  connect(): void {
    if (
      this.ws?.readyState === WebSocket.OPEN ||
      this.ws?.readyState === WebSocket.CONNECTING
    ) {
      return;
    }

    this.setState("connecting");
    this.ws = new WebSocket(this.config.url + "/ws/" + crypto.randomUUID());

    this.ws.onopen = () => {
      this.setState("connected");
      this.reconnectAttempts = 0;
      this.flushQueue();
      this.startHeartbeat();
      this.onConnectHandlers.forEach((h) => h());
    };

    this.ws.onclose = () => {
      this.stopHeartbeat();
      this.onDisconnectHandlers.forEach((h) => h());

      if (
        this.config.reconnect &&
        this.reconnectAttempts < this.config.reconnectMaxAttempts
      ) {
        this.scheduleReconnect();
      } else {
        this.setState("disconnected");
      }
    };

    this.ws.onerror = (event) => {
      this.onErrorHandlers.forEach((h) => h(event));
    };

    this.ws.onmessage = (event) => {
      this.handleMessage(event.data);
    };
  }

  disconnect(): void {
    this.config.reconnect = false;
    this.clearReconnectTimer();
    this.stopHeartbeat();

    if (this.ws) {
      this.ws.onclose = null;
      this.ws.close(1000, "Client disconnect");
      this.ws = null;
    }

    this.setState("disconnected");
    this.config.reconnect = true;
  }

  subscription(matchId: string, active: boolean) {
    if (this.ws?.readyState === WebSocket.OPEN) {
      this.ws.send((active ? 'SUB:' : 'UNSUB:') + matchId);
    }
  }

  send(type: string, payload: unknown): void {
    const message = JSON.stringify({ type, payload });

    if (this.ws?.readyState === WebSocket.OPEN) {
      this.ws.send(message);
    } else {
      this.enqueue(message);
    }
  }

  on<T extends WSEventType>(
    event: T,
    callback: EventCallback<WSEventPayloadMap[T]>,
  ): () => void {
    if (!this.eventListeners.has(event)) {
      this.eventListeners.set(event, new Set());
    }
    const listeners = this.eventListeners.get(event)!;
    listeners.add(callback as EventCallback);

    return () => {
      listeners.delete(callback as EventCallback);
      if (listeners.size === 0) {
        this.eventListeners.delete(event);
      }
    };
  }

  onAny(callback: EventCallback<WSEvent>): () => void {
    return this.on("*" as WSEventType, callback as EventCallback);
  }

  onConnect(handler: ConnectionHandler): () => void {
    this.onConnectHandlers.add(handler);
    return () => this.onConnectHandlers.delete(handler);
  }

  onDisconnect(handler: ConnectionHandler): () => void {
    this.onDisconnectHandlers.add(handler);
    return () => this.onDisconnectHandlers.delete(handler);
  }

  onError(handler: ErrorHandler): () => void {
    this.onErrorHandlers.add(handler);
    return () => this.onErrorHandlers.delete(handler);
  }

  onStateChange(handler: EventCallback<ConnectionState>): () => void {
    this.onStateChangeHandlers.add(handler);
    return () => this.onStateChangeHandlers.delete(handler);
  }

  get connectionState(): ConnectionState {
    return this.state;
  }

  get isConnected(): boolean {
    return this.state === "connected";
  }

  get queueSize(): number {
    return this.messageQueue.length;
  }

  private handleMessage(raw: string): void {
    if (raw.startsWith('SUBSCRIBED ') || raw.startsWith('UNSUBSCRIBED ')) return;
    if (raw === "pong") {
      this.clearHeartbeatTimeout();
      return;
    }

    try {
      const message = JSON.parse(raw);
      if (message.type === 'ODDS_UPDATE') {
        const odds = Number(message.odds);
        if (Number.isFinite(odds) && odds >= 1) {
          this.eventListeners.get('odds:updated')?.forEach(cb =>
            cb({ match_id: message.match_id, odds, timestamp: Date.now() }));
        }
        return;
      }
      const event = message as WSEvent;

      const listeners = this.eventListeners.get(event.type);
      if (listeners) {
        listeners.forEach((cb) => cb(event.payload));
      }

      const wildcardListeners = this.eventListeners.get("*");
      if (wildcardListeners) {
        wildcardListeners.forEach((cb) => cb(event));
      }
    } catch {
      console.warn("[WS] Unrecognized message:", raw);
    }
  }

  private scheduleReconnect(): void {
    this.setState("reconnecting");
    this.reconnectAttempts++;

    const exponentialDelay =
      this.config.reconnectBaseDelay * Math.pow(2, this.reconnectAttempts - 1);
    const jitter = Math.random() * this.config.reconnectBaseDelay;
    const delay = Math.min(
      exponentialDelay + jitter,
      this.config.reconnectMaxDelay,
    );

    console.info(
      `[WS] Reconnecting in ${Math.round(delay)}ms (attempt ${this.reconnectAttempts}/${this.config.reconnectMaxAttempts})`,
    );

    this.reconnectTimer = setTimeout(() => {
      this.connect();
    }, delay);
  }

  private clearReconnectTimer(): void {
    if (this.reconnectTimer) {
      clearTimeout(this.reconnectTimer);
      this.reconnectTimer = null;
    }
    this.reconnectAttempts = 0;
  }

  private startHeartbeat(): void {
    this.stopHeartbeat();
    this.heartbeatTimer = setInterval(() => {
      if (this.ws?.readyState === WebSocket.OPEN) {
        this.ws.send("ping");
        this.heartbeatTimeoutTimer = setTimeout(() => {
          console.warn("[WS] Heartbeat timeout — closing inactive connection");
          this.ws?.close(4000, "Heartbeat timeout");
        }, this.config.heartbeatTimeout);
      }
    }, this.config.heartbeatInterval);
  }

  private stopHeartbeat(): void {
    if (this.heartbeatTimer) {
      clearInterval(this.heartbeatTimer);
      this.heartbeatTimer = null;
    }
    this.clearHeartbeatTimeout();
  }

  private clearHeartbeatTimeout(): void {
    if (this.heartbeatTimeoutTimer) {
      clearTimeout(this.heartbeatTimeoutTimer);
      this.heartbeatTimeoutTimer = null;
    }
  }

  // Message queue
  private enqueue(data: string): void {
    if (this.messageQueue.length >= this.maxQueueSize) {
      this.messageQueue.shift();
    }
    this.messageQueue.push({ data, timestamp: Date.now() });
  }

  private flushQueue(): void {
    if (
      this.messageQueue.length === 0 ||
      this.ws?.readyState !== WebSocket.OPEN
    )
      return;

    console.info(
      `[WS] Flushing ${this.messageQueue.length} queued messages`,
    );
    const queue = [...this.messageQueue];
    this.messageQueue = [];

    for (const msg of queue) {
      if (Date.now() - msg.timestamp < 60_000) {
        this.ws!.send(msg.data);
      }
    }
  }

  private setState(newState: ConnectionState): void {
    if (this.state === newState) return;
    this.state = newState;
    this.onStateChangeHandlers.forEach((h) => h(newState));
  }
}

export function getSocketClient(
  config?: Partial<SocketConfig>,
): NativeSocketClient {
  return NativeSocketClient.getInstance(config);
}
