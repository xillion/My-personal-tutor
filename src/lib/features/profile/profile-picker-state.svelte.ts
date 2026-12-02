// Экран выбора и создания профиля (T-005.3): список активных профилей, предвыбор последнего,
// форма создания и дружелюбные тексты ошибок.

import {
  call,
  commands,
  errorMessage,
  type AppError,
  type ProfileDto,
  type UiLevelDto,
} from '#lib/ipc/client.js';
import { m } from '#lib/paraglide/messages.js';
import { DEFAULT_AVATAR_ID } from './avatars.js';
import type { SessionState } from './session.svelte.js';

/** Значения `UiLevelDto` в порядке показа (младший → старший). */
export const UI_LEVELS = ['junior', 'middle', 'senior'] as const satisfies readonly UiLevelDto[];

/** Уровень UI нового профиля по умолчанию (как `DEFAULT` колонки `profiles.ui_level`). */
export const DEFAULT_UI_LEVEL: UiLevelDto = 'middle';

/** Максимум символов имени (`DISPLAY_NAME_MAX_CHARS` в `mpt-core`); точную проверку делает Rust. */
export const NAME_MAX_CHARS = 40;

export type PickerStatus = 'loading' | 'ready' | 'failed';

function detailsReason(details: unknown): { reason?: unknown; max?: unknown } {
  return typeof details === 'object' && details !== null ? details : {};
}

/** Текст ошибки профиля для ребёнка: для `profile.invalid_name` — по причине из `details`. */
export function profileErrorText(error: AppError): string {
  if (error.code !== 'profile.invalid_name') return errorMessage(error.code);
  const { reason, max } = detailsReason(error.details);
  switch (reason) {
    case 'empty':
      return m.profile_error_name_empty();
    case 'too_long':
      return m.profile_error_name_too_long({
        max: typeof max === 'number' ? max : NAME_MAX_CHARS,
      });
    case 'forbidden_char':
      return m.profile_error_name_forbidden_char();
    default:
      return errorMessage(error.code);
  }
}

export class ProfilePickerState {
  readonly #session: SessionState;

  status = $state<PickerStatus>('loading');
  profiles = $state<ProfileDto[]>([]);
  /** Id предвыбранного (последнего) профиля, если он среди активных. */
  preselectedId = $state<string | null>(null);
  loadError = $state<AppError | null>(null);
  /** Открыта форма создания вместо списка. */
  creating = $state(false);

  name = $state('');
  avatar = $state(DEFAULT_AVATAR_ID);
  uiLevel = $state<UiLevelDto>(DEFAULT_UI_LEVEL);
  busy = $state(false);
  createError = $state<AppError | null>(null);

  constructor(session: SessionState) {
    this.#session = session;
  }

  /** Форму можно закрыть, только если есть из чего выбирать. */
  get canCancelCreate(): boolean {
    return this.profiles.length > 0;
  }

  /** Читает профили и последний профиль. Без профилей сразу открывается форма создания. */
  async load(): Promise<void> {
    this.status = 'loading';
    const [list, lastId] = await Promise.all([
      call(() => commands.profileList()),
      this.#session.lastProfileId(),
    ]);
    if (!list.ok) {
      this.loadError = list.error;
      this.status = 'failed';
      return;
    }
    this.loadError = null;
    this.profiles = list.data;
    // Архивный или удалённый профиль в списке отсутствует: тогда предвыбора нет, без ошибки.
    this.preselectedId = list.data.some((p) => p.id === lastId) ? lastId : null;
    this.creating = list.data.length === 0;
    this.status = 'ready';
  }

  async choose(profile: ProfileDto): Promise<void> {
    await this.#session.select(profile);
  }

  openCreate(): void {
    this.createError = null;
    this.creating = true;
  }

  cancelCreate(): void {
    if (!this.canCancelCreate) return;
    this.createError = null;
    this.creating = false;
  }

  /** Создаёт профиль и делает его активным. Возвращает успех. */
  async create(): Promise<boolean> {
    if (this.busy) return false;
    this.busy = true;
    try {
      const input = { displayName: this.name, avatar: this.avatar, uiLevel: this.uiLevel };
      const result = await call(() => commands.profileCreate(input));
      if (!result.ok) {
        this.createError = result.error;
        return false;
      }
      this.createError = null;
      this.profiles = [...this.profiles, result.data];
      this.name = '';
      await this.#session.select(result.data);
      return true;
    } finally {
      this.busy = false;
    }
  }
}
