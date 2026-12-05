// Единая точка входа фронтенда в IPC (CLAUDE.md, правило 5; ADR-10, ADR-11).
//
// Фичи импортируют только `#lib/ipc/client.js`: сгенерированный `bindings.ts` напрямую не
// используется, чтобы все вызовы проходили через `call()` и нормализацию ошибок.
import { Channel, convertFileSrc } from '@tauri-apps/api/core';
import { open } from '@tauri-apps/plugin-dialog';
import { m } from '#lib/paraglide/messages.js';
import {
  commands,
  type AppError,
  type AppErrorCode,
  type AppInfoDto,
  type ImportProgressDto,
  type ImportResultDto,
  type JsonValue,
  type LibraryCourseDto,
  type LibraryLessonDto,
  type NewProfileDto,
  type PlatformMediaDto,
  type PlatformMediaFileDto,
  type ProfileDto,
  type ProfilePatchDto,
  type UiLevelDto,
} from './bindings.js';

export { commands };
export type {
  AppError,
  AppErrorCode,
  AppInfoDto,
  ImportProgressDto,
  ImportResultDto,
  JsonValue,
  LibraryCourseDto,
  LibraryLessonDto,
  NewProfileDto,
  PlatformMediaDto,
  PlatformMediaFileDto,
  ProfileDto,
  ProfilePatchDto,
  UiLevelDto,
};

/** Результат команды для фич: успех с данными или типизированная ошибка. */
export type Result<T> = { ok: true; data: T } | { ok: false; error: AppError };

/** Форма результата, которую возвращают команды `tauri-specta` из `bindings.ts`. */
export type CommandResult<T> = { status: 'ok'; data: T } | { status: 'error'; error: AppError };

/**
 * Известные коды. `satisfies` требует ключ для каждого варианта `AppErrorCode`, поэтому
 * новый код без записи здесь (как и без ветки в `errorMessage`) ломает `pnpm check`.
 */
const KNOWN_CODES = {
  'app.internal': true,
  'app.invalid_argument': true,
  'db.failed': true,
  'db.not_found': true,
  'db.migration_failed': true,
  'profile.invalid_name': true,
  'import.io_failed': true,
  'import.not_a_package': true,
  'import.too_large': true,
  'import.unsafe_entry': true,
  'import.bad_manifest': true,
  'import.unsupported_format': true,
  'import.app_too_old': true,
  'import.integrity': true,
  'import.bad_content': true,
  'import.downgrade': true,
  'review.session_expired': true,
} as const satisfies Record<AppErrorCode, true>;

function isAppErrorCode(value: unknown): value is AppErrorCode {
  return typeof value === 'string' && Object.hasOwn(KNOWN_CODES, value);
}

/**
 * Приводит значение из ветки ошибки к `AppError`.
 *
 * Типизированы только ошибки наших команд. Ошибки фреймворка (неизвестная команда, неверные
 * аргументы, отказ ACL) приходят строкой, хотя `bindings.ts` объявляет их как `AppError`;
 * они и объекты с неизвестным кодом сводятся к `app.internal`.
 */
export function toAppError(raw: unknown): AppError {
  if (typeof raw === 'object' && raw !== null && 'code' in raw && isAppErrorCode(raw.code)) {
    const message = 'message' in raw && typeof raw.message === 'string' ? raw.message : '';
    const error: AppError = { code: raw.code, message };
    if ('details' in raw && raw.details !== undefined) error.details = raw.details;
    return error;
  }
  if (raw instanceof Error) return { code: 'app.internal', message: raw.message };
  if (typeof raw === 'object' && raw !== null) {
    return { code: 'app.internal', message: JSON.stringify(raw) };
  }
  return { code: 'app.internal', message: String(raw) };
}

/**
 * Выполняет команду и возвращает `{ ok: true, data } | { ok: false, error }`. Никогда не
 * отклоняется: исключения (в том числе `Error`, который пробрасывает рантайм `tauri-specta`)
 * становятся `app.internal`.
 *
 * @example
 * const result = await call(() => commands.appPing('hello'));
 * if (result.ok) console.log(result.data);
 * else showToast(errorMessage(result.error.code));
 */
export async function call<T>(command: () => Promise<CommandResult<T>>): Promise<Result<T>> {
  try {
    const result = await command();
    if (result.status === 'ok') return { ok: true, data: result.data };
    return { ok: false, error: toAppError(result.error) };
  } catch (thrown: unknown) {
    return { ok: false, error: toAppError(thrown) };
  }
}

/**
 * Дружелюбный текст для ребёнка по коду ошибки (на текущем языке UI). Технический
 * `AppError.message` пользователю не показывается.
 */
export function errorMessage(code: AppErrorCode): string {
  switch (code) {
    case 'app.internal':
      return m.error_app_internal();
    case 'app.invalid_argument':
      return m.error_app_invalid_argument();
    case 'db.failed':
      return m.error_db_failed();
    case 'db.not_found':
      return m.error_db_not_found();
    case 'db.migration_failed':
      return m.error_db_migration_failed();
    case 'profile.invalid_name':
      return m.error_profile_invalid_name();
    case 'import.io_failed':
      return m.error_import_io_failed();
    case 'import.not_a_package':
      return m.error_import_not_a_package();
    case 'import.too_large':
      return m.error_import_too_large();
    case 'import.unsafe_entry':
      return m.error_import_unsafe_entry();
    case 'import.bad_manifest':
      return m.error_import_bad_manifest();
    case 'import.unsupported_format':
      return m.error_import_unsupported_format();
    case 'import.app_too_old':
      return m.error_import_app_too_old();
    case 'import.integrity':
      return m.error_import_integrity();
    case 'import.bad_content':
      return m.error_import_bad_content();
    case 'import.downgrade':
      return m.error_import_downgrade();
    case 'review.session_expired':
      return m.error_review_session_expired();
    default: {
      // Новый вариант `AppErrorCode` без ветки здесь — ошибка типов в `pnpm check`.
      const exhaustive: never = code;
      return exhaustive;
    }
  }
}

/**
 * URL медиафайла для `<audio>`/`<img>` по абсолютному пути, который вернул Rust (ADR-11).
 * Работает только для путей внутри asset scope (`$APPDATA/courses/**`, §4a).
 */
export function mediaSrc(path: string): string {
  return convertFileSrc(path);
}

/** Копирует тестовое аудио стенда в `$APPDATA/courses/_spike/` и возвращает путь (ADR-30). */
export function platformPrepareMedia(): Promise<Result<PlatformMediaDto>> {
  return call(() => commands.platformPrepareMedia());
}

/** Байты встроенного тестового аудио (`speech.m4a`) для Blob URL. */
export function platformMediaBytes(name: string): Promise<Result<ArrayBuffer>> {
  return call(() => commands.platformMediaBytes(name));
}

/**
 * Диалог выбора пакета курса `.mpt` (только `dialog:allow-open`, ADR-35). `data: null` —
 * пользователь закрыл диалог. `title` и `filterName` — строки i18n вызывающего.
 *
 * Только в сборке `just build-e2e` (`VITE_MPT_E2E=1`): если тест положил путь в
 * `window.__MPT_E2E_PICK__`, диалог не открывается, а путь забирается (одноразово) — нативный
 * диалог WebDriver не видит. В релизе ветка вырезается, маркер проверяет
 * `pnpm check:release-bundle`. Путь всё равно проверяет Rust (`library_import`).
 */
export async function pickCoursePackage(
  title: string,
  filterName: string,
): Promise<Result<string | null>> {
  if (import.meta.env.VITE_MPT_E2E === '1') {
    const slot = globalThis as { __MPT_E2E_PICK__?: unknown };
    const injected = slot.__MPT_E2E_PICK__;
    delete slot.__MPT_E2E_PICK__;
    if (typeof injected === 'string') return { ok: true, data: injected };
  }
  try {
    const picked = await open({
      title,
      multiple: false,
      directory: false,
      filters: [{ name: filterName, extensions: ['mpt'] }],
    });
    return { ok: true, data: typeof picked === 'string' ? picked : null };
  } catch (thrown: unknown) {
    return { ok: false, error: toAppError(thrown) };
  }
}

/** Импорт пакета по абсолютному пути; `onProgress` получает этапы из канала (ADR-31 п. 6). */
export function libraryImport(
  path: string,
  onProgress: (progress: ImportProgressDto) => void,
): Promise<Result<ImportResultDto>> {
  const channel = new Channel<ImportProgressDto>();
  channel.onmessage = onProgress;
  return call(() => commands.libraryImport(path, channel));
}

/** Установленные курсы со статусами уроков профиля. */
export function libraryList(profileId: string): Promise<Result<LibraryCourseDto[]>> {
  return call(() => commands.libraryList(profileId));
}

/** Удаляет курс; прогресс сохраняется и вернётся при повторном импорте (ADR-31 п. 9). */
export function libraryRemove(courseId: string): Promise<Result<null>> {
  return call(() => commands.libraryRemove(courseId));
}
