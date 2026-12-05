// Состояние библиотеки курсов (T-202): список, импорт по нативному диалогу и удаление.
// Экземпляр создаёт корневой `+layout.svelte` и кладёт в context, чтобы список и страница
// курса пользовались одними данными.

import { createContext } from 'svelte';
import {
  libraryImport,
  libraryList,
  libraryRemove,
  pickCoursePackage,
  type AppErrorCode,
  type ImportProgressDto,
  type ImportResultDto,
  type LibraryCourseDto,
} from '#lib/ipc/client.js';

export type ImportStage =
  | { kind: 'idle' }
  | { kind: 'picking' }
  | { kind: 'importing'; progress: ImportProgressDto | null }
  | { kind: 'done'; result: ImportResultDto }
  | { kind: 'failed'; code: AppErrorCode };

interface LibraryDeps {
  pick?: typeof pickCoursePackage;
  importer?: typeof libraryImport;
  list?: typeof libraryList;
  remove?: typeof libraryRemove;
}

export class LibraryState {
  courses = $state<LibraryCourseDto[]>([]);
  loading = $state(false);
  loadError = $state<AppErrorCode | null>(null);
  importStage = $state<ImportStage>({ kind: 'idle' });
  /** Id курса, который сейчас удаляется. */
  removing = $state<string | null>(null);

  readonly #pick: typeof pickCoursePackage;
  readonly #importer: typeof libraryImport;
  readonly #list: typeof libraryList;
  readonly #remove: typeof libraryRemove;

  constructor(deps: LibraryDeps = {}) {
    this.#pick = deps.pick ?? pickCoursePackage;
    this.#importer = deps.importer ?? libraryImport;
    this.#list = deps.list ?? libraryList;
    this.#remove = deps.remove ?? libraryRemove;
  }

  /** Перечитывает список курсов профиля; ошибка остаётся кодом для `errorMessage`. */
  async load(profileId: string): Promise<void> {
    this.loading = true;
    this.loadError = null;
    const result = await this.#list(profileId);
    if (result.ok) this.courses = result.data;
    else this.loadError = result.error.code;
    this.loading = false;
  }

  course(id: string): LibraryCourseDto | undefined {
    return this.courses.find((course) => course.id === id);
  }

  /**
   * Импорт пакета: нативный диалог → путь → канал прогресса → перезагрузка списка.
   * Повторный вызов, пока диалог открыт или идёт импорт, ничего не делает.
   */
  async importCourse(profileId: string, title: string, filterName: string): Promise<void> {
    if (this.importStage.kind === 'picking' || this.importStage.kind === 'importing') return;

    this.importStage = { kind: 'picking' };
    const picked = await this.#pick(title, filterName);
    if (!picked.ok) {
      this.importStage = { kind: 'failed', code: picked.error.code };
      return;
    }
    if (picked.data === null) {
      this.importStage = { kind: 'idle' };
      return;
    }

    this.importStage = { kind: 'importing', progress: null };
    const result = await this.#importer(picked.data, (progress) => {
      this.importStage = { kind: 'importing', progress };
    });
    if (result.ok) {
      this.importStage = { kind: 'done', result: result.data };
      await this.load(profileId);
    } else {
      this.importStage = { kind: 'failed', code: result.error.code };
    }
  }

  /** Удаляет курс и перезагружает список; ошибка удаления — в `loadError`. */
  async remove(profileId: string, courseId: string): Promise<boolean> {
    this.removing = courseId;
    const result = await this.#remove(courseId);
    let removed = false;
    if (result.ok) {
      await this.load(profileId);
      removed = true;
    } else {
      this.loadError = result.error.code;
    }
    this.removing = null;
    return removed;
  }

  resetImport(): void {
    this.importStage = { kind: 'idle' };
  }
}

/** Контекст библиотеки: один экземпляр на приложение (`+layout.svelte`). */
export const [getLibraryContext, setLibraryContext, hasLibraryContext] =
  createContext<LibraryState>();
