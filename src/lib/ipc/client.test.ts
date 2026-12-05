import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, describe, expect, it } from 'vitest';
import { rejectWith } from '../../test/ipc.js';
import { changeLocale } from '#lib/i18n/locale.js';
import { baseLocale } from '#lib/paraglide/runtime.js';
import { call, commands, errorMessage, toAppError, type AppErrorCode } from './client.js';

afterEach(async () => {
  clearMocks();
  await changeLocale(baseLocale, { reload: false });
  localStorage.clear();
});

describe('call()', () => {
  it('returns ok with data for app_ping', async () => {
    let received: unknown;
    mockIPC((cmd, payload) => {
      received = { cmd, payload };
      if (cmd === 'app_ping') return (payload as { message: string }).message;
      return undefined;
    });
    await expect(call(() => commands.appPing('hello'))).resolves.toEqual({
      ok: true,
      data: 'hello',
    });
    expect(received).toEqual({ cmd: 'app_ping', payload: { message: 'hello' } });
  });

  it('returns a typed AppError rejected by the command', async () => {
    mockIPC(() =>
      rejectWith({
        code: 'app.invalid_argument',
        message: 'message must not be empty',
        details: { field: 'message' },
      }),
    );
    await expect(call(() => commands.appPing(''))).resolves.toEqual({
      ok: false,
      error: {
        code: 'app.invalid_argument',
        message: 'message must not be empty',
        details: { field: 'message' },
      },
    });
  });

  it('turns a framework string error into app.internal', async () => {
    mockIPC(() => rejectWith('Command app_nope not found'));
    await expect(call(() => commands.appPing('x'))).resolves.toEqual({
      ok: false,
      error: { code: 'app.internal', message: 'Command app_nope not found' },
    });
  });

  it('turns an object with an unknown code into app.internal', async () => {
    mockIPC(() => rejectWith({ code: 'db.unknown', message: 'nope' }));
    const result = await call(() => commands.appPing('x'));
    expect(result.ok).toBe(false);
    if (!result.ok) expect(result.error.code).toBe('app.internal');
  });

  it('turns a thrown Error into app.internal instead of rejecting', async () => {
    mockIPC(() => {
      throw new Error('IPC bridge is gone');
    });
    await expect(call(() => commands.appInfo())).resolves.toEqual({
      ok: false,
      error: { code: 'app.internal', message: 'IPC bridge is gone' },
    });
  });

  it('turns a throwing command function into app.internal', async () => {
    const result = await call<string>(() => {
      throw new TypeError('not a function');
    });
    expect(result).toEqual({
      ok: false,
      error: { code: 'app.internal', message: 'not a function' },
    });
  });
});

describe('toAppError()', () => {
  it('keeps a well-formed AppError without details', () => {
    expect(toAppError({ code: 'app.internal', message: 'boom' })).toEqual({
      code: 'app.internal',
      message: 'boom',
    });
  });

  it('stringifies null and non-AppError objects', () => {
    expect(toAppError(null)).toEqual({ code: 'app.internal', message: 'null' });
    expect(toAppError({ reason: 'x' })).toEqual({
      code: 'app.internal',
      message: '{"reason":"x"}',
    });
  });
});

describe('errorMessage()', () => {
  const expected: Record<'ru' | 'en', Record<AppErrorCode, string>> = {
    ru: {
      'app.internal': 'Ой, что-то пошло не так. Попробуй ещё раз чуть позже.',
      'app.invalid_argument': 'Кажется, тут чего-то не хватает. Проверь и попробуй ещё раз.',
      'db.failed':
        'Не получилось сохранить или прочитать данные. Попроси взрослого перезапустить приложение.',
      'db.not_found': 'Не нашли то, что ты ищешь. Возможно, это уже удалили.',
      'db.migration_failed':
        'Не получилось подготовить данные приложения. Попроси взрослого обновить приложение.',
      'profile.invalid_name': 'Такое имя не подходит. Напиши имя покороче, без лишних значков.',
      'import.io_failed':
        'Не получилось прочитать файл курса или сохранить его. Проверьте, что файл на месте и на диске есть свободное место.',
      'import.not_a_package': 'Это не файл курса. Выберите файл с расширением .mpt.',
      'import.too_large':
        'Файл курса слишком большой или подозрительно сжат. Такой курс установить нельзя.',
      'import.unsafe_entry': 'В файле курса есть недопустимые файлы. Такой курс установить нельзя.',
      'import.bad_manifest': 'Файл курса повреждён: не читается описание курса.',
      'import.unsupported_format':
        'Этот курс собран в формате, который приложение не поддерживает.',
      'import.app_too_old':
        'Для этого курса нужна более новая версия приложения. Обновите приложение.',
      'import.integrity': 'Файл курса повреждён или изменён после сборки. Скачайте его заново.',
      'import.bad_content': 'Файл курса повреждён: часть уроков не читается.',
      'import.downgrade': 'Уже установлена более новая версия этого курса.',
      'review.session_expired': 'Эта тренировка закончилась. Давай начнём новую!',
    },
    en: {
      'app.internal': 'Oops, something went wrong. Please try again a little later.',
      'app.invalid_argument': 'Looks like something is missing here. Check it and try again.',
      'db.failed': 'Could not save or read your data. Ask a grown-up to restart the app.',
      'db.not_found': 'We could not find that. Maybe it was removed.',
      'db.migration_failed': 'Could not prepare the app data. Ask a grown-up to update the app.',
      'profile.invalid_name': 'This name does not fit. Try a shorter name without extra symbols.',
      'import.io_failed':
        'Could not read the course file or save the course. Check that the file is still there and the disk has free space.',
      'import.not_a_package': 'This is not a course file. Choose a file with the .mpt extension.',
      'import.too_large':
        'The course file is too large or suspiciously compressed. It cannot be installed.',
      'import.unsafe_entry':
        'The course file contains files that are not allowed. It cannot be installed.',
      'import.bad_manifest': 'The course file is damaged: the course description cannot be read.',
      'import.unsupported_format': 'This course uses a format the app does not support.',
      'import.app_too_old': 'This course needs a newer version of the app. Please update the app.',
      'import.integrity':
        'The course file is damaged or was changed after it was built. Download it again.',
      'import.bad_content': 'The course file is damaged: some lessons cannot be read.',
      'import.downgrade': 'A newer version of this course is already installed.',
      'review.session_expired': 'This practice round has ended. Let’s start a new one!',
    },
  };

  for (const locale of ['ru', 'en'] as const) {
    for (const [code, text] of Object.entries(expected[locale]) as [AppErrorCode, string][]) {
      it(`translates ${code} in ${locale}`, async () => {
        await changeLocale(locale, { reload: false });
        expect(errorMessage(code)).toBe(text);
      });
    }
  }
});
