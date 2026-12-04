import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, describe, expect, it } from 'vitest';
import { rejectWith } from '../../test/ipc.js';
import { platformMediaBytes, platformPrepareMedia, type PlatformMediaDto } from './client.js';

const MEDIA: PlatformMediaDto = {
  dir: '/data/courses/_spike',
  files: [
    {
      name: 'speech.m4a',
      mime: 'audio/mp4',
      path: '/data/courses/_spike/speech.m4a',
      sizeBytes: 10,
    },
  ],
};

afterEach(() => {
  clearMocks();
});

describe('platform IPC wrappers', () => {
  it('platformPrepareMedia returns the media path', async () => {
    mockIPC((cmd) => (cmd === 'platform_prepare_media' ? MEDIA : undefined));
    await expect(platformPrepareMedia()).resolves.toEqual({ ok: true, data: MEDIA });
  });

  it('platformPrepareMedia returns a typed error', async () => {
    mockIPC(() => rejectWith({ code: 'app.internal', message: 'no data dir' }));
    await expect(platformPrepareMedia()).resolves.toEqual({
      ok: false,
      error: { code: 'app.internal', message: 'no data dir' },
    });
  });

  it('platformMediaBytes returns raw bytes as an ArrayBuffer', async () => {
    let payload: unknown;
    mockIPC((cmd, args) => {
      payload = { cmd, args };
      return new Uint8Array([7, 8, 9]).buffer;
    });
    const result = await platformMediaBytes('speech.m4a');
    expect(payload).toEqual({ cmd: 'platform_media_bytes', args: { name: 'speech.m4a' } });
    expect(result.ok).toBe(true);
    if (result.ok) {
      expect(result.data).toBeInstanceOf(ArrayBuffer);
      expect(result.data.byteLength).toBe(3);
    }
  });

  it('platformMediaBytes returns invalid_argument for an unknown name', async () => {
    mockIPC(() => rejectWith({ code: 'app.invalid_argument', message: 'unknown platform media' }));
    await expect(platformMediaBytes('../etc/passwd')).resolves.toEqual({
      ok: false,
      error: { code: 'app.invalid_argument', message: 'unknown platform media' },
    });
  });
});
