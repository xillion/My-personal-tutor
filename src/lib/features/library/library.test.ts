import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { parentGate } from '#lib/features/parent-gate/gate-state.svelte.js';
import { changeLocale } from '#lib/i18n/locale.js';
import {
  type AppErrorCode,
  type ImportProgressDto,
  type ImportResultDto,
  type LibraryCourseDto,
  type ProfileDto,
  type Result,
} from '#lib/ipc/client.js';
import { baseLocale } from '#lib/paraglide/runtime.js';
import LibraryHarness from '../../../test/LibraryHarness.svelte';
import { rejectWith } from '../../../test/ipc.js';
import { LibraryState } from './library-state.svelte.js';
import { pickText } from './localized.js';

const navigation = vi.hoisted(() => ({ goto: vi.fn() }));
vi.mock('$app/navigation', () => ({ goto: navigation.goto }));

const route = vi.hoisted(() => ({ params: { courseId: '' } }));
vi.mock('$app/state', () => ({ page: route }));

const PROFILE: ProfileDto = {
  id: 'profile-1',
  displayName: 'Аня',
  avatar: 'fox',
  uiLevel: 'middle',
  createdAtMs: 1,
};

function course(overrides: Partial<LibraryCourseDto> = {}): LibraryCourseDto {
  return {
    id: 'dev.rnd-center.sample-en',
    version: '0.1.0',
    title: { ru: 'Английский A1', en: 'English A1' },
    subject: 'english',
    contentLang: 'en',
    uiLang: 'ru',
    ageMin: 8,
    ageMax: 11,
    license: 'CC-BY-4.0',
    authors: ['My Personal Tutor contributors'],
    ttsVoices: [
      {
        id: 'en_GB-alba-medium',
        license: 'CC-BY-4.0',
        attribution: 'Synthesized speech: Piper voice en_GB-alba-medium',
      },
    ],
    lessons: [
      { id: 'pets', title: { ru: 'Мои питомцы' }, status: 'completed' },
      { id: 'park', title: { ru: 'Утро в парке' }, status: 'started' },
      { id: 'school', title: { ru: 'В школе' }, status: 'new' },
    ],
    installedAtMs: 1,
    updatedAtMs: 1,
    ...overrides,
  };
}

function importResult(
  imported: LibraryCourseDto,
  outcome: ImportResultDto['outcome'] = 'installed',
): ImportResultDto {
  return { course: imported, outcome, retiredItems: 0, retiredLessons: 0 };
}

interface BackendOptions {
  courses?: LibraryCourseDto[];
  pick?: string | null;
  progress?: ImportProgressDto | null;
  imported?: LibraryCourseDto;
  outcome?: ImportResultDto['outcome'];
  listError?: AppErrorCode;
  importError?: AppErrorCode;
  removeError?: AppErrorCode;
  hold?: Promise<void> | null;
}

/** Мок IPC библиотеки: `library_*`, диалог плагина и служебные настройки сессии. */
function mockBackend(options: BackendOptions = {}) {
  const state = {
    courses: options.courses ?? [],
    pick: options.pick === undefined ? '/tmp/course.mpt' : options.pick,
    progress: options.progress === undefined ? null : options.progress,
    imported: options.imported ?? null,
    outcome: options.outcome ?? 'installed',
    listError: options.listError ?? null,
    importError: options.importError ?? null,
    removeError: options.removeError ?? null,
    hold: options.hold ?? null,
  };
  const calls = {
    list: [] as string[],
    picks: 0,
    imports: [] as string[],
    removes: [] as string[],
  };

  mockIPC(async (cmd, rawArgs) => {
    const args = rawArgs as {
      profileId?: string;
      path?: string;
      courseId?: string;
      onProgress?: { onmessage: (progress: ImportProgressDto) => void };
    };
    switch (cmd) {
      case 'settings_set':
        return null;
      case 'settings_get':
        return null;
      case 'library_list':
        calls.list.push(args.profileId ?? '');
        if (state.listError !== null) {
          return rejectWith({ code: state.listError, message: 'library_list failed' });
        }
        return state.courses;
      case 'plugin:dialog|open':
        calls.picks += 1;
        return state.pick;
      case 'library_import': {
        calls.imports.push(args.path ?? '');
        const onProgress = args.onProgress?.onmessage;
        if (state.progress !== null && onProgress !== undefined) onProgress(state.progress);
        if (state.hold !== null) await state.hold;
        if (state.importError !== null) {
          return rejectWith({ code: state.importError, message: 'library_import failed' });
        }
        const imported = state.imported ?? course();
        if (!state.courses.some((item) => item.id === imported.id)) {
          state.courses = [...state.courses, imported];
        }
        return importResult(imported, state.outcome);
      }
      case 'library_remove':
        calls.removes.push(args.courseId ?? '');
        if (state.removeError !== null) {
          return rejectWith({ code: state.removeError, message: 'library_remove failed' });
        }
        state.courses = state.courses.filter((item) => item.id !== args.courseId);
        return null;
      default:
        return rejectWith(`Command ${cmd} not found`);
    }
  });

  return { state, calls };
}

/** Маршруты библиотеки получают общий контекст так же, как от `+layout.svelte`. */
async function renderLibrary(
  library = new LibraryState(),
  mode: 'list' | 'detail' = 'list',
): Promise<LibraryState> {
  const { SessionState } = await import('#lib/features/profile/session.svelte.js');
  const session = new SessionState();
  await session.select(PROFILE);
  render(LibraryHarness, { library, session, detail: mode === 'detail' });
  return library;
}

async function unlockGate(): Promise<void> {
  const user = userEvent.setup();
  const answer = String(parentGate.challenge.a * parentGate.challenge.b);
  for (const digit of answer) {
    await user.click(screen.getByTestId(`parent-gate-key-${digit}`));
  }
  await user.click(screen.getByTestId('parent-gate-key-ok'));
}

async function openImportDialog(): Promise<void> {
  const user = userEvent.setup();
  await user.click(screen.getByTestId('library-add'));
  await screen.findByTestId('parent-gate-question');
  await unlockGate();
  await screen.findByTestId('library-pick');
}

const IMPORT_ERRORS: ReadonlyArray<readonly [AppErrorCode, string]> = [
  [
    'import.io_failed',
    'Не получилось прочитать файл курса или сохранить его. Проверьте, что файл на месте и на диске есть свободное место.',
  ],
  ['import.not_a_package', 'Это не файл курса. Выберите файл с расширением .mpt.'],
  [
    'import.too_large',
    'Файл курса слишком большой или подозрительно сжат. Такой курс установить нельзя.',
  ],
  ['import.unsafe_entry', 'В файле курса есть недопустимые файлы. Такой курс установить нельзя.'],
  ['import.bad_manifest', 'Файл курса повреждён: не читается описание курса.'],
  ['import.unsupported_format', 'Этот курс собран в формате, который приложение не поддерживает.'],
  [
    'import.app_too_old',
    'Для этого курса нужна более новая версия приложения. Обновите приложение.',
  ],
  ['import.integrity', 'Файл курса повреждён или изменён после сборки. Скачайте его заново.'],
  ['import.bad_content', 'Файл курса повреждён: часть уроков не читается.'],
  ['import.downgrade', 'Уже установлена более новая версия этого курса.'],
];

afterEach(async () => {
  clearMocks();
  parentGate.lock();
  route.params.courseId = '';
  navigation.goto.mockClear();
  document.documentElement.removeAttribute('data-ui-level');
  await changeLocale(baseLocale, { reload: false });
  localStorage.clear();
});

describe('library routes', () => {
  it('shows the empty state and the add button for an empty library', async () => {
    const backend = mockBackend();
    await renderLibrary();

    expect(screen.getByRole('heading', { level: 1, name: 'Курсы' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { level: 2, name: 'Курсов пока нет' })).toBeInTheDocument();
    expect(screen.getByTestId('library-add')).toBeInTheDocument();
    expect(screen.getByTestId('library-add-empty')).toBeInTheDocument();
    await waitFor(() => {
      expect(backend.calls.list).toEqual([PROFILE.id]);
    });
  });

  it('renders two course cards with localised titles and completed progress', async () => {
    const english = course({ lessons: course().lessons });
    const math = course({
      id: 'dev.rnd-center.sample-math',
      title: { ru: 'Математика: дроби', en: 'Math: fractions' },
      subject: 'math',
      lessons: [{ id: 'fractions', title: { ru: 'Что такое дробь' }, status: 'new' }],
    });
    mockBackend({ courses: [english, math] });
    await renderLibrary();

    const cards = await screen.findAllByTestId('course-card');
    expect(cards).toHaveLength(2);
    expect(cards[0]).toHaveAttribute('href', '/courses/dev.rnd-center.sample-en');
    expect(
      within(cards[0] as HTMLElement).getByRole('heading', { name: 'Английский A1' }),
    ).toBeInTheDocument();
    expect(within(cards[0] as HTMLElement).getByText('Пройдено 1 из 3')).toBeInTheDocument();
    expect(within(cards[1] as HTMLElement).getByText('Математика')).toBeInTheDocument();
    expect(within(cards[1] as HTMLElement).getByText('Пройдено 0 из 1')).toBeInTheDocument();
  });

  it('shows the parent gate before the file picker', async () => {
    mockBackend();
    await renderLibrary();
    const user = userEvent.setup();

    await user.click(screen.getByTestId('library-add'));

    expect(await screen.findByTestId('parent-gate-question')).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Только для взрослых' })).toBeInTheDocument();
    expect(screen.queryByTestId('library-pick')).not.toBeInTheDocument();
  });

  it('imports a picked package, shows progress and reloads the list', async () => {
    let release: () => void = () => undefined;
    const hold = new Promise<void>((resolve) => {
      release = resolve;
    });
    const imported = course({ id: 'dev.rnd-center.sample-en', title: { ru: 'Новый курс' } });
    const backend = mockBackend({
      pick: '/tmp/new-course.mpt',
      imported,
      progress: { phase: 'extracting', done: 50, total: 100 },
      hold,
    });
    const user = userEvent.setup();
    await renderLibrary();

    await user.click(screen.getByTestId('library-add'));
    await screen.findByTestId('parent-gate-question');
    await unlockGate();
    await user.click(await screen.findByTestId('library-pick'));

    const progress = await screen.findByTestId('library-import-progress');
    expect(progress).toHaveTextContent('Распаковываем…');
    expect(progress).toHaveTextContent('50 / 100');
    expect(screen.getByRole('progressbar')).toHaveAttribute('aria-valuenow', '50');
    expect(backend.calls.imports).toEqual(['/tmp/new-course.mpt']);

    release();
    const done = await screen.findByTestId('library-import-done');
    expect(done).toHaveTextContent('Курс «Новый курс» добавлен');
    await waitFor(() => {
      expect(backend.calls.list).toHaveLength(2);
    });

    await user.click(screen.getByTestId('library-done'));
    await waitFor(() => {
      expect(screen.queryByTestId('library-import-done')).not.toBeInTheDocument();
    });
  });

  it('does nothing when the dialog is cancelled', async () => {
    const backend = mockBackend({ pick: null });
    const library = await renderLibrary();
    const user = userEvent.setup();

    await user.click(screen.getByTestId('library-add'));
    await screen.findByTestId('parent-gate-question');
    await unlockGate();
    await user.click(await screen.findByTestId('library-pick'));

    await waitFor(() => {
      expect(backend.calls.picks).toBe(1);
    });
    expect(backend.calls.imports).toEqual([]);
    expect(library.importStage).toEqual({ kind: 'idle' });
    expect(screen.getByTestId('library-pick')).toBeInTheDocument();
  });

  it('maps every import error code to its message', async () => {
    const backend = mockBackend({ pick: '/tmp/broken.mpt', importError: 'import.io_failed' });
    await renderLibrary();
    const user = userEvent.setup();

    await openImportDialog();
    await user.click(screen.getByTestId('library-pick'));

    for (const [code, message] of IMPORT_ERRORS) {
      backend.state.importError = code;
      if (code !== 'import.io_failed') {
        await user.click(await screen.findByTestId('library-import-again'));
      }
      await waitFor(() => {
        expect(screen.getByRole('alert')).toHaveTextContent(message);
      });
    }
    expect(screen.getByTestId('library-import-error')).toHaveTextContent('Выбрать другой файл');
  });

  it('shows the updated and unchanged outcomes', async () => {
    const imported = course({ id: 'dev.rnd-center.sample-en' });
    const backend = mockBackend({ pick: '/tmp/course.mpt', imported });
    const user = userEvent.setup();
    await renderLibrary();

    await openImportDialog();
    backend.state.outcome = 'updated';
    await user.click(screen.getByTestId('library-pick'));
    expect(await screen.findByTestId('library-import-done')).toHaveTextContent(
      'Курс «Английский A1» обновлён',
    );
    await user.click(screen.getByTestId('library-done'));
    await waitFor(() => {
      expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    });

    await fireEvent.click(screen.getByTestId('library-add'));
    backend.state.outcome = 'unchanged';
    await user.click(await screen.findByTestId('library-pick'));
    expect(await screen.findByTestId('library-import-done')).toHaveTextContent(
      'Курс «Английский A1» уже установлен',
    );
  });

  it('removes a course after confirmation and returns to the list', async () => {
    const target = course({ id: 'course-1', title: { ru: 'Мой курс' } });
    const backend = mockBackend({ courses: [target] });
    route.params.courseId = target.id;
    await renderLibrary(new LibraryState(), 'detail');
    const user = userEvent.setup();

    expect(await screen.findByRole('heading', { level: 1, name: 'Мой курс' })).toBeInTheDocument();
    await user.click(screen.getByTestId('library-remove'));
    await screen.findByTestId('parent-gate-question');
    await unlockGate();
    await user.click(await screen.findByTestId('library-remove-confirm'));

    await waitFor(() => {
      expect(backend.calls.removes).toEqual([target.id]);
    });
    expect(navigation.goto).toHaveBeenCalledWith('/courses');
  });

  it('does not remove anything when the confirmation is cancelled', async () => {
    const target = course({ id: 'course-1', title: { ru: 'Мой курс' } });
    const backend = mockBackend({ courses: [target] });
    route.params.courseId = target.id;
    await renderLibrary(new LibraryState(), 'detail');
    const user = userEvent.setup();

    await screen.findByRole('heading', { level: 1, name: 'Мой курс' });
    await user.click(screen.getByTestId('library-remove'));
    await screen.findByTestId('parent-gate-question');
    await unlockGate();
    await user.click(screen.getByRole('button', { name: 'Отмена' }));

    await waitFor(() => {
      expect(screen.queryByTestId('library-remove-confirm')).not.toBeInTheDocument();
    });
    expect(backend.calls.removes).toEqual([]);
  });

  it('renders lessons in manifest order, their statuses and voice attribution', async () => {
    const target = course({
      id: 'course-1',
      lessons: [
        { id: 'one', title: { ru: 'Первый урок' }, status: 'new' },
        { id: 'two', title: { ru: 'Второй урок' }, status: 'started' },
        { id: 'three', title: { ru: 'Третий урок' }, status: 'completed' },
      ],
    });
    mockBackend({ courses: [target] });
    route.params.courseId = target.id;
    await renderLibrary(new LibraryState(), 'detail');

    const rows = await screen.findAllByTestId('lesson-row');
    expect(rows.map((row) => row.textContent.trim())).toEqual([
      expect.stringContaining('Первый урок'),
      expect.stringContaining('Второй урок'),
      expect.stringContaining('Третий урок'),
    ]);
    expect(within(rows[0] as HTMLElement).getByText('Новый')).toBeInTheDocument();
    expect(within(rows[1] as HTMLElement).getByText('Начат')).toBeInTheDocument();
    expect(within(rows[2] as HTMLElement).getByText('Пройден')).toBeInTheDocument();
    expect(
      screen.getByText('Synthesized speech: Piper voice en_GB-alba-medium'),
    ).toBeInTheDocument();
    expect(screen.getByText('CC-BY-4.0')).toBeInTheDocument();
  });

  it('shows a load error as an alert', async () => {
    mockBackend({ listError: 'db.failed' });
    await renderLibrary();

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Не получилось сохранить или прочитать данные. Попроси взрослого перезапустить приложение.',
    );
  });

  it('shows a friendly empty state for an unknown course id', async () => {
    mockBackend({ courses: [] });
    route.params.courseId = 'missing';
    await renderLibrary(new LibraryState(), 'detail');

    expect(await screen.findByRole('heading', { name: 'Курс не найден' })).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'К курсам' })).toHaveAttribute('href', '/courses');
  });
});

describe('LibraryState', () => {
  it('ignores a repeated import while the picker is open', async () => {
    let resolvePick: (value: Result<string | null>) => void = () => undefined;
    const pick = vi.fn(
      (_title: string, _filterName: string) =>
        new Promise<Result<string | null>>((resolve) => {
          resolvePick = resolve;
        }),
    );
    const importer = vi.fn(
      (
        _path: string,
        _onProgress: (progress: ImportProgressDto) => void,
      ): Promise<Result<ImportResultDto>> =>
        Promise.resolve({ ok: true, data: importResult(course()) }),
    );
    const list = vi.fn((): Promise<Result<LibraryCourseDto[]>> =>
      Promise.resolve({ ok: true, data: [] }),
    );
    const state = new LibraryState({ pick, importer, list });

    const first = state.importCourse(PROFILE.id, 'Файл курса', 'Курс');
    expect(state.importStage).toEqual({ kind: 'picking' });
    const second = state.importCourse(PROFILE.id, 'Файл курса', 'Курс');
    expect(pick).toHaveBeenCalledTimes(1);

    resolvePick({ ok: true, data: '/tmp/course.mpt' });
    await first;
    await second;

    expect(importer).toHaveBeenCalledTimes(1);
    expect(state.importStage.kind).toBe('done');
  });
});

describe('pickText', () => {
  it('prefers the current locale, then the course UI language, then the first text', () => {
    const map = { ru: 'Привет', en: 'Hello', de: 'Hallo' };
    expect(pickText(map, 'en', ['ru'])).toBe('Hello');
    expect(pickText(map, 'fr', ['ru'])).toBe('Привет');
    expect(pickText(map, 'fr')).toBe('Привет');
    expect(pickText({}, 'ru')).toBe('');
  });
});
