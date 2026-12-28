import { describe, expect, it } from 'vitest';
import { chatModelLabel, diskNote, formatBytes, percent, pollInterval, progressLine, toErrorInfo } from './view';
import type { AiStatus } from './types';

describe('formatBytes', () => {
  it('uses decimal units as downloads are quoted', () => {
    expect(formatBytes(9_550_500_107)).toBe('9.6 GB');
    expect(formatBytes(274_302_030)).toBe('274 MB');
    expect(formatBytes(1500)).toBe('2 KB');
    expect(formatBytes(1)).toBe('1 KB');
  });
});

describe('percent', () => {
  it('is whole, clamped, and safe on a zero total', () => {
    expect(percent(50, 200)).toBe(25);
    expect(percent(999, 1000)).toBe(99);
    expect(percent(5, 0)).toBe(0);
    expect(percent(300, 200)).toBe(100);
    expect(percent(-3, 200)).toBe(0);
  });
});

describe('pollInterval', () => {
  const s = (x: object) => x as AiStatus;
  it('polls while waiting on the user outside the app, and only then', () => {
    expect(pollInterval(s({ state: 'needs_setup', step: 'install_ollama', download_url: 'u' }))).toBe(2000);
    expect(pollInterval(s({ state: 'needs_setup', step: 'start_ollama', can_auto_start: true }))).toBe(2000);
    expect(pollInterval(s({ state: 'needs_setup', step: 'update_ollama', found: '0.1', download_url: 'u' }))).toBe(2000);
    expect(pollInterval(s({ state: 'needs_setup', step: 'download_models', models: [], total_bytes: 1, free_disk_bytes: null }))).toBeNull();
    expect(pollInterval(s({ state: 'ready', embedding_id: 'x' }))).toBeNull();
    expect(pollInterval(s({ state: 'unavailable', reason: 'port_in_use' }))).toBeNull();
    expect(pollInterval(null)).toBeNull();
  });
});

describe('progressLine', () => {
  const ev = (phase: 'preparing' | 'downloading' | 'verifying', role: 'embedding' | 'chat') =>
    ({ kind: 'progress', role, phase, completed: 1, total: 2, overall_completed: 1, overall_total: 2 }) as const;
  it('says what is happening in plain words, without model names', () => {
    expect(progressLine(ev('preparing', 'chat'))).toBe('Getting ready…');
    expect(progressLine(ev('downloading', 'embedding'))).toBe('Downloading the reading model…');
    expect(progressLine(ev('downloading', 'chat'))).toBe('Downloading the answering model…');
    expect(progressLine(ev('verifying', 'chat'))).toBe('Checking the answering model…');
  });
});

describe('toErrorInfo', () => {
  it('keeps the plain message and the raw details apart', () => {
    expect(toErrorInfo({ code: 'offline', message: 'Check you are online', detail: 'dial tcp' })).toEqual({ code: 'offline', message: 'Check you are online', detail: 'dial tcp' });
  });
  it('turns anything else into a generic message, never raw text as the headline', () => {
    expect(toErrorInfo('boom')).toEqual({ code: 'internal', message: 'Something went wrong with the local AI.', detail: 'boom' });
    expect(toErrorInfo(null).message).toBe('Something went wrong with the local AI.');
    expect(toErrorInfo(new Error('x')).message).toBe('x');
  });
});

describe('diskNote', () => {
  it('blocks the download when there is not room, with headroom for verifying', () => {
    expect(diskNote(9.5e9, 5e9).enough).toBe(false);
    expect(diskNote(9.5e9, 5e9).text).toMatch(/only 5\.0 GB is free/);
    expect(diskNote(9.5e9, 50e9).enough).toBe(true);
    expect(diskNote(9.5e9, null).enough).toBe(true);
  });
});

describe('chatModelLabel', () => {
  it('names the model and size, and marks the recommended one', () => {
    const rec = chatModelLabel({ tag: 'qwen3:8b', size_bytes: 5_225_387_677, recommended: true });
    expect(rec).toContain('qwen3:8b');
    expect(rec).toContain(formatBytes(5_225_387_677));
    expect(rec).toContain('recommended for this computer');
    const other = chatModelLabel({ tag: 'llama3.1:8b', size_bytes: 4_920_000_000, recommended: false });
    expect(other).toContain('llama3.1:8b');
    expect(other).not.toContain('recommended for this computer');
  });
});
