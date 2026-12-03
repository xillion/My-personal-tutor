// T-008: витрина `/author/ui` есть во всех сборках, но открывается только ролью автора (ADR-30).
import { isRedirect } from '@sveltejs/kit';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, describe, expect, it } from 'vitest';
import { rejectWith } from '../../../test/ipc.js';
import { load } from './+page.js';

/** Роль из настроек: `null` — записи нет, как на свежей установке. */
function mockRole(value: unknown): void {
  mockIPC((cmd) => {
    if (cmd === 'settings_get') return value;
    return rejectWith(`Command ${cmd} not found`);
  });
}

async function loadError(): Promise<unknown> {
  try {
    await load();
  } catch (error: unknown) {
    return error;
  }
  return undefined;
}

afterEach(() => {
  clearMocks();
});

describe('/author/ui page', () => {
  it('redirects a student to the start page with status 307', async () => {
    mockRole(null);
    const error = await loadError();
    expect(isRedirect(error)).toBe(true);
    if (!isRedirect(error)) throw new Error('ожидался redirect');
    expect(error.status).toBe(307);
    expect(error.location).toBe('/');
  });

  it('opens for the author role', async () => {
    mockRole('author');
    await expect(load()).resolves.toBeUndefined();
  });
});
