// QA T-005.1: маршрут `/dev/ui` доступен только в dev, как и `/dev` (docs/01_ARCHITECTURE.md §4a).
import { isHttpError } from '@sveltejs/kit';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { load } from './+page.js';

afterEach(() => {
  vi.unstubAllEnvs();
});

describe('/dev/ui page', () => {
  it('is available in dev mode', () => {
    expect(() => {
      load();
    }).not.toThrow();
  });

  it('responds with 404 when import.meta.env.DEV is false', () => {
    vi.stubEnv('DEV', false);
    let thrown: unknown;
    try {
      load();
    } catch (err: unknown) {
      thrown = err;
    }
    expect(isHttpError(thrown, 404)).toBe(true);
  });
});
