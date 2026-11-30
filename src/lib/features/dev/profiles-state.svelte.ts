// Состояние раздела «Профили и настройки» dev-страницы `/dev` (T-006).
import {
  call,
  commands,
  type AppError,
  type ProfileDto,
  type Result,
  type UiLevelDto,
} from '#lib/ipc/client.js';

export const UI_LEVELS: readonly UiLevelDto[] = ['junior', 'middle', 'senior'];

/** Список активных профилей, создание, переименование и архивация. */
export class ProfilesState {
  profiles = $state<ProfileDto[]>([]);
  loaded = $state(false);
  busy = $state(false);
  /** Ошибка последнего действия; `null` — ошибки нет. */
  error = $state<AppError | null>(null);
  /** Черновики новых имён по id профиля. */
  drafts = $state<Record<string, string>>({});
  newName = $state('');
  newAvatar = $state('fox');
  newLevel = $state<UiLevelDto>('middle');

  /** Перечитывает список. Возвращает успех. */
  async load(): Promise<boolean> {
    const result = await call(() => commands.profileList());
    this.loaded = true;
    if (!result.ok) {
      this.error = result.error;
      return false;
    }
    this.profiles = result.data;
    this.drafts = Object.fromEntries(result.data.map((p) => [p.id, p.displayName]));
    return true;
  }

  async create(): Promise<void> {
    const input = { displayName: this.newName, avatar: this.newAvatar, uiLevel: this.newLevel };
    if (await this.run(() => call(() => commands.profileCreate(input)))) this.newName = '';
  }

  async rename(id: string): Promise<void> {
    const displayName = this.drafts[id] ?? '';
    await this.run(() => call(() => commands.profileUpdate(id, { displayName })));
  }

  async archive(id: string): Promise<void> {
    await this.run(() => call(() => commands.profileArchive(id)));
  }

  /** Выполняет действие и при успехе перечитывает список. Возвращает успех. */
  private async run<T>(action: () => Promise<Result<T>>): Promise<boolean> {
    if (this.busy) return false;
    this.busy = true;
    try {
      const result = await action();
      if (!result.ok) {
        this.error = result.error;
        return false;
      }
      this.error = null;
      return await this.load();
    } finally {
      this.busy = false;
    }
  }
}

/** Ошибка раздела настроек: невалидный JSON (локально) или ошибка команды. */
export type SettingsError = { kind: 'json' } | { kind: 'app'; error: AppError };

/** Чтение и запись одной настройки `scope`/`key` как JSON-текста. */
export class SettingsState {
  scope = $state('global');
  key = $state('');
  value = $state('');
  busy = $state(false);
  error = $state<SettingsError | null>(null);
  saved = $state(false);
  /** Прочитанное значение как JSON-текст; `null` — не задано; `undefined` — ещё не читали. */
  read = $state<string | null | undefined>(undefined);

  async save(): Promise<void> {
    let parsed: unknown;
    try {
      parsed = JSON.parse(this.value);
    } catch {
      this.saved = false;
      this.error = { kind: 'json' };
      return;
    }
    const { scope, key } = this;
    await this.run(
      () => call(() => commands.settingsSet(scope, key, parsed)),
      () => {
        this.saved = true;
      },
    );
  }

  async load(): Promise<void> {
    const { scope, key } = this;
    await this.run(
      () => call(() => commands.settingsGet(scope, key)),
      (data) => {
        this.read = data === null ? null : JSON.stringify(data, null, 2);
      },
    );
  }

  private async run<T>(action: () => Promise<Result<T>>, onOk: (data: T) => void): Promise<void> {
    if (this.busy) return;
    this.busy = true;
    this.saved = false;
    try {
      const result = await action();
      if (result.ok) {
        this.error = null;
        onOk(result.data);
      } else {
        this.error = { kind: 'app', error: result.error };
      }
    } finally {
      this.busy = false;
    }
  }
}
