// T-004.5: стенд «Проверка платформы» (`/author/platform`) есть во всех сборках, вход — роль
// автора (ADR-30). Медиа приходит из `platform_prepare_media`; отчёт — JSON без TTS.
import { isRedirect } from '@sveltejs/kit';
import { clearMocks, mockConvertFileSrc, mockIPC } from '@tauri-apps/api/mocks';
import { fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { rejectWith } from '../../../test/ipc.js';
import Page from './+page.svelte';
import { load } from './+page.js';

const MEDIA = {
  dir: '/data/courses/_spike',
  files: [
    {
      name: 'speech.m4a',
      mime: 'audio/mp4',
      path: '/data/courses/_spike/speech.m4a',
      sizeBytes: 4,
    },
  ],
};

/** Роль из настроек: `null` — записи нет, как на свежей установке. */
function mockBackend(role: unknown): void {
  mockIPC((cmd) => {
    switch (cmd) {
      case 'settings_get':
        return role;
      case 'platform_prepare_media':
        return MEDIA;
      case 'platform_media_bytes':
        return new Uint8Array([1, 2, 3, 4]).buffer;
      default:
        return rejectWith(`Command ${cmd} not found`);
    }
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

const createObjectURL = vi.fn(() => 'blob:x/platform');
const revokeObjectURL = vi.fn(() => undefined);
const originalUrl: Partial<Record<string, PropertyDescriptor>> =
  Object.getOwnPropertyDescriptors(URL);

beforeEach(() => {
  mockConvertFileSrc('linux');
  URL.createObjectURL = createObjectURL;
  URL.revokeObjectURL = revokeObjectURL;
  // jsdom не загружает медиа и не ходит в сеть: asset-URL сразу «недоступен».
  vi.stubGlobal(
    'fetch',
    vi.fn(() => Promise.reject(new TypeError('Load failed'))),
  );
  vi.stubGlobal('matchMedia', () => ({ matches: false }));
});

afterEach(() => {
  clearMocks();
  vi.unstubAllGlobals();
  createObjectURL.mockClear();
  revokeObjectURL.mockClear();
  for (const key of ['createObjectURL', 'revokeObjectURL'] as const) {
    const descriptor = originalUrl[key];
    if (descriptor === undefined) Reflect.deleteProperty(URL, key);
    else Object.defineProperty(URL, key, descriptor);
  }
});

describe('/author/platform page', () => {
  it('redirects a student to the start page with status 307', async () => {
    mockBackend(null);
    const error = await loadError();
    expect(isRedirect(error)).toBe(true);
    if (!isRedirect(error)) throw new Error('ожидался redirect');
    expect(error.status).toBe(307);
    expect(error.location).toBe('/');
  });

  it('opens for the author and renders all six sections', async () => {
    mockBackend('author');
    await expect(load()).resolves.toBeUndefined();
    render(Page);
    await screen.findByTestId('spike-audio-result', {}, { timeout: 10_000 });
    for (const id of ['audio', 'jitter', 'karaoke', 'pointer', 'katex', 'csp']) {
      expect(screen.getByTestId(`spike-${id}-result`)).toBeInTheDocument();
    }
    expect(screen.getByText('Слов с таймкодами: 67 из 68')).toBeInTheDocument();
  });

  it('shows a clicked formula part and copies a report without TTS', async () => {
    mockBackend('author');
    render(Page);
    await screen.findByTestId('spike-audio-result', {}, { timeout: 10_000 });
    const part = document.querySelector('[data-t="t2"]');
    expect(part).not.toBeNull();
    if (part !== null) await fireEvent.click(part);
    expect(screen.getByTestId('katex-clicked')).toHaveTextContent('data-t = t2');

    await fireEvent.click(screen.getByRole('button', { name: 'Скопировать результат в JSON' }));
    const textarea = await screen.findByRole('textbox', { name: 'Результат в JSON' });
    const report = JSON.parse((textarea as HTMLTextAreaElement).value) as Record<string, unknown>;
    expect(report).toMatchObject({ task: 'T-004.5', karaoke: { words: 68 } });
    expect(report).not.toHaveProperty('tts');
  });
});
