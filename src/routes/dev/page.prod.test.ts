// QA T-002, T-007: `/dev` недоступен в релизной сборке и открыт в E2E-сборке
// `just build-e2e` (`VITE_MPT_E2E=1`, docs/01_ARCHITECTURE.md §4a).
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

describe('/dev page outside vite dev', () => {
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
