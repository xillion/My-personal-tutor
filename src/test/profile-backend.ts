// Мок бэкенда профилей и настроек для `mockIPC` (T-005.3): данные в памяти, журнал вызовов.
import { mockIPC } from '@tauri-apps/api/mocks';
import type { AppError, NewProfileDto, ProfileDto } from '#lib/ipc/client.js';
import { rejectWith } from './ipc.js';

export type IpcCall = { cmd: string; payload: unknown };

export interface ProfileBackendOptions {
  profiles?: ProfileDto[];
  /** Начальные настройки: ключ `scope/key` → значение. */
  settings?: Record<string, unknown>;
  /** Ошибка, которой ответит следующий `profile_create`. */
  createError?: AppError;
  /** Ошибка, которой отвечает `profile_list`. */
  listError?: AppError;
}

export interface ProfileBackend {
  calls: IpcCall[];
  settings: Map<string, unknown>;
  /** Вызовы команды `cmd` по порядку. */
  callsOf(cmd: string): unknown[];
  setListError(error: AppError | undefined): void;
}

export function profile(id: string, displayName: string, avatar = 'fox'): ProfileDto {
  return { id, displayName, avatar, uiLevel: 'middle', createdAtMs: 0 };
}

export function mockProfileBackend(options: ProfileBackendOptions = {}): ProfileBackend {
  const calls: IpcCall[] = [];
  let profiles = [...(options.profiles ?? [])];
  const settings = new Map(Object.entries(options.settings ?? {}));
  let createError = options.createError;
  let listError = options.listError;
  mockIPC((cmd, payload) => {
    calls.push({ cmd, payload });
    switch (cmd) {
      case 'profile_list':
        return listError ? rejectWith(listError) : profiles;
      case 'profile_create': {
        if (createError) {
          const error = createError;
          createError = undefined;
          return rejectWith(error);
        }
        const { input } = payload as { input: NewProfileDto };
        const created: ProfileDto = {
          id: `id-${String(profiles.length + 1)}`,
          displayName: input.displayName.trim(),
          avatar: input.avatar,
          uiLevel: input.uiLevel,
          createdAtMs: 0,
        };
        profiles = [...profiles, created];
        return created;
      }
      case 'settings_get': {
        const { scope, key } = payload as { scope: string; key: string };
        return settings.get(`${scope}/${key}`) ?? null;
      }
      case 'settings_set': {
        const { scope, key, value } = payload as { scope: string; key: string; value: unknown };
        settings.set(`${scope}/${key}`, value);
        return null;
      }
      default:
        return rejectWith(`Command ${cmd} not found`);
    }
  });
  return {
    calls,
    settings,
    callsOf: (cmd) => calls.filter((c) => c.cmd === cmd).map((c) => c.payload),
    setListError: (error) => {
      listError = error;
    },
  };
}
