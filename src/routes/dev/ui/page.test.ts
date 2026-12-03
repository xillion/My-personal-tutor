// QA T-005.1, T-005.4: витрина `/dev/ui` открыта там же, где `/dev` (docs/01_ARCHITECTURE.md §4a):
// в dev и в E2E-сборке `just build-e2e` (`VITE_MPT_E2E=1`), где её кнопки меряет E2E.
import { isHttpError } from '@sveltejs/kit';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { load } from './+page.js';

afterEach(() => {
  vi.unstubAllEnvs();
});

function loadError(): unknown {
  try {
    load();
  } catch (err: unknown) {
    return err;
  }
  return undefined;
}

describe('/dev/ui page', () => {
  it('is available in dev mode', () => {
    expect(loadError()).toBeUndefined();
  });

  it('responds with 404 when import.meta.env.DEV is false', () => {
    vi.stubEnv('DEV', false);
    expect(isHttpError(loadError(), 404)).toBe(true);
  });

  it('is available in the E2E build (VITE_MPT_E2E=1)', () => {
    vi.stubEnv('DEV', false);
    vi.stubEnv('VITE_MPT_E2E', '1');
    expect(loadError()).toBeUndefined();
  });

  it('stays closed for flag values other than "1"', () => {
    vi.stubEnv('DEV', false);
    for (const value of ['', '0', 'true', ' 1']) {
      vi.stubEnv('VITE_MPT_E2E', value);
      expect(isHttpError(loadError(), 404)).toBe(true);
    }
  });

  it('is not opened by the spikes build flag', () => {
    vi.stubEnv('DEV', false);
    vi.stubEnv('VITE_MPT_SPIKES', '1');
    expect(isHttpError(loadError(), 404)).toBe(true);
  });
});
