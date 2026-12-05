// Состояние сессии (T-005.3, docs/01_ARCHITECTURE.md §5): активный профиль и уровень UI.
// Экземпляр создаёт корневой `+layout.svelte` и кладёт в context (`setSessionContext`).
// Последний выбранный профиль хранится в настройке `global` / `session.last_profile_id`:
// при запуске он предвыбран на экране выбора, но сам по себе не активируется.

import { createContext } from 'svelte';
import { call, commands, type ProfileDto, type UiLevelDto } from '#lib/ipc/client.js';

export const SESSION_SCOPE = 'global';
export const LAST_PROFILE_KEY = 'session.last_profile_id';

export class SessionState {
  #active = $state<ProfileDto | null>(null);
  readonly #root: HTMLElement | undefined;

  /** `root` получает атрибут `data-ui-level`; по умолчанию — `<html>`. */
  constructor(root: HTMLElement | undefined = defaultRoot()) {
    this.#root = root;
  }

  /** Активный профиль; `null` — профиль не выбран (показывается экран выбора). */
  get active(): ProfileDto | null {
    return this.#active;
  }

  /** Уровень UI активного профиля; `null` — профиль не выбран. */
  get uiLevel(): UiLevelDto | null {
    return this.#active?.uiLevel ?? null;
  }

  /**
   * Делает профиль активным сразу (мгновенная обратная связь) и запоминает его как последний.
   * Сбой записи настройки не мешает работе: в худшем случае при следующем запуске предвыбор
   * будет прежним. Возвращает, удалось ли сохранить настройку.
   */
  async select(profile: ProfileDto): Promise<boolean> {
    this.#active = profile;
    this.#root?.setAttribute('data-ui-level', profile.uiLevel);
    const result = await call(() =>
      commands.settingsSet(SESSION_SCOPE, LAST_PROFILE_KEY, profile.id),
    );
    return result.ok;
  }

  /** Снимает активный профиль: снова показывается экран выбора (смена профиля). */
  clear(): void {
    this.#active = null;
    this.#root?.removeAttribute('data-ui-level');
  }

  /** Id последнего профиля из настроек; `null` — не задан, не строка или ошибка чтения. */
  async lastProfileId(): Promise<string | null> {
    const result = await call(() => commands.settingsGet(SESSION_SCOPE, LAST_PROFILE_KEY));
    return result.ok && typeof result.data === 'string' ? result.data : null;
  }
}

function defaultRoot(): HTMLElement | undefined {
  return typeof document === 'undefined' ? undefined : document.documentElement;
}

/** Контекст сессии: доступен всем маршрутам, включая `/dev`. */
export const [getSessionContext, setSessionContext, hasSessionContext] =
  createContext<SessionState>();
