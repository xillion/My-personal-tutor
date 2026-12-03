// Роль приложения (ADR-30): «Ученик» по умолчанию, «Автор курсов» — режим, а не профиль.
// Роль хранится в настройке `global` / `app.role`; нет записи или другое значение — ученик.

import { redirect } from '@sveltejs/kit';
import { call, commands } from '#lib/ipc/client.js';

export type AppRole = 'student' | 'author';

export const ROLE_SCOPE = 'global';
export const ROLE_KEY = 'app.role';

/** Чистая функция: значение настройки → роль. Только строка 'author' даёт автора. */
export function parseRole(value: unknown): AppRole {
  return value === 'author' ? 'author' : 'student';
}

export class AppRoleState {
  /** Текущая роль; до первого `load()` — 'student'. */
  #role = $state<AppRole>('student');

  get role(): AppRole {
    return this.#role;
  }

  get isAuthor(): boolean {
    return this.#role === 'author';
  }

  /** Перечитывает настройку (каждый вызов — новый `settings_get`). Ошибка IPC → 'student'. */
  async load(): Promise<AppRole> {
    const result = await call(() => commands.settingsGet(ROLE_SCOPE, ROLE_KEY));
    this.#role = result.ok ? parseRole(result.data) : 'student';
    return this.#role;
  }

  /**
   * Записывает роль; при успехе обновляет `role`. При ошибке роль не меняется.
   * Возвращает `result.ok`.
   */
  async set(role: AppRole): Promise<boolean> {
    const result = await call(() => commands.settingsSet(ROLE_SCOPE, ROLE_KEY, role));
    if (result.ok) this.#role = role;
    return result.ok;
  }
}

/** Синглтон приложения (как `parentGate`): навигация и настройки читают его. */
export const appRole = new AppRoleState();

/**
 * Гейт для `load()` маршрутов `/author/**`: перечитывает роль и перенаправляет ученика на `/`.
 * Перечитывание, а не геттер, — чтобы запись роли в соседней вкладке/экране применялась сразу.
 */
export async function requireAuthor(state: AppRoleState = appRole): Promise<void> {
  const role = await state.load();
  if (role !== 'author') redirect(307, '/');
}
