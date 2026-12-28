/**
 * The message protocol between an extension's frame and the host, and the limits on it. The frame never sees Tauri:
 * it posts {@link Request}s over a MessagePort and gets {@link Response}s and {@link Event}s back. Nothing in a request
 * is ever used as a command name, a path or a query fragment; `method` is looked up in a fixed table.
 */

export const LIMITS = {
  /** Largest request, measured as serialised JSON. */
  requestBytes: 1_000_000,
  /** Largest response; large data is paged instead. */
  responseBytes: 8_000_000,
  inFlight: 64,
  /** Requests per second, sustained. */
  perSecond: 200,
  /** Rule violations after which the channel is closed and the user told. */
  abuseStrikes: 25,
  /** A chapter or entry body is returned in pages of at most this many characters. */
  textPage: 200_000,
} as const;

export type ErrorCode =
  | 'unknown_method'
  | 'permission_denied'
  | 'scope_denied'
  | 'invalid_params'
  | 'not_found'
  | 'too_large'
  | 'rate_limited'
  | 'unavailable'
  | 'internal';

export class BrokerError extends Error {
  constructor(public code: ErrorCode, message: string) {
    super(message);
  }
}

export interface Request { t: 'req'; id: number; method: string; params?: unknown }
export type Response =
  | { t: 'res'; id: number; ok: true; result: unknown }
  | { t: 'res'; id: number; ok: false; error: { code: ErrorCode; message: string } };
export interface Event { t: 'evt'; name: string; data: unknown }
export type Outgoing = Response | Event;

/** What the registry says an extension may do. Mirrors the Rust `Grant`. */
export type Scope = { kind: 'all' } | { kind: 'chosen'; worlds: string[] };
export type PermissionName = 'book.read' | 'book.changes' | 'storage' | 'ai' | 'ui';
export interface Grant { permission: PermissionName; scope: Scope }

// ------------------------------------------------------------------ parameter checks (the only way params are read)

type Params = Record<string, unknown>;

export function asParams(p: unknown): Params {
  if (p === undefined || p === null) return {};
  if (typeof p !== 'object' || Array.isArray(p)) throw new BrokerError('invalid_params', 'The request needs an object of parameters.');
  return p as Params;
}

const bad = (name: string, why: string) => new BrokerError('invalid_params', `"${name}" ${why}.`);

export function str(p: Params, name: string, max = 200): string {
  const v = p[name];
  if (typeof v !== 'string' || v.length === 0) throw bad(name, 'must be a non-empty string');
  if (v.length > max) throw bad(name, `must be at most ${max} characters`);
  return v;
}

export function optStr(p: Params, name: string, max = 200): string | undefined {
  return p[name] === undefined || p[name] === null ? undefined : str(p, name, max);
}

/** An id: short, and only the characters the app's ids use. */
export function id(p: Params, name: string): string {
  const v = str(p, name, 64);
  if (!/^[A-Za-z0-9_-]+$/.test(v)) throw bad(name, 'is not a valid id');
  return v;
}

export function optId(p: Params, name: string): string | undefined {
  return p[name] === undefined || p[name] === null ? undefined : id(p, name);
}

export function int(p: Params, name: string, o: { min: number; max: number; def?: number }): number {
  const v = p[name];
  if (v === undefined || v === null) {
    if (o.def !== undefined) return o.def;
    throw bad(name, 'is required');
  }
  if (typeof v !== 'number' || !Number.isInteger(v) || v < o.min || v > o.max) throw bad(name, `must be a whole number from ${o.min} to ${o.max}`);
  return v;
}

export function oneOf<T extends string>(p: Params, name: string, allowed: readonly T[]): T | undefined {
  const v = p[name];
  if (v === undefined || v === null) return undefined;
  if (typeof v !== 'string' || !(allowed as readonly string[]).includes(v)) throw bad(name, `must be one of ${allowed.join(', ')}`);
  return v as T;
}

/** Size of a value as it would travel, without building a huge string twice. Unserialisable values count as too big. */
export function jsonSize(v: unknown): number {
  try {
    return JSON.stringify(v)?.length ?? 0;
  } catch {
    return Infinity;
  }
}
