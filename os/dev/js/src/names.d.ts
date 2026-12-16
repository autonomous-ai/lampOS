import type { ListenOptions, Listener, Subscription } from "./client.js";

/** A topic by name, over the connection last made; `T` its message. */
export declare class Topic<N extends string = string, T = unknown> {
  readonly name: N;
  readonly info: Record<string, unknown>;
  latest(options?: { timeout?: number }): Promise<T | null>;
  listen(options?: ListenOptions): Listener<T>;
  subscribe(fn: (message: T) => unknown, options?: { queueSize?: number }): Subscription;
  publish(msg: T, options?: { latest?: boolean }): void;
}

/** A service by name, over the connection last made; `Req` its request, `Res` its answer. */
export declare class Service<N extends string = string, Req = Record<string, unknown>, Res = unknown> {
  readonly name: N;
  readonly info: Record<string, unknown>;
  call(request?: Req, options?: { timeout?: number | null }): Promise<Res>;
}
