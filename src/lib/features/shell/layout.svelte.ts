// Раскладка оболочки (T-005.2): боковая панель навигации при ширине окна ≥ 900 px, нижняя — уже.
// Ширина читается через `matchMedia`, а не только CSS-медиазапросом: от раскладки зависит
// разметка (порядок nav/main, отступ под нижнюю панель), и её нужно проверять в тестах.

import { createContext } from 'svelte';

/** Порог боковой панели (docs/01_ARCHITECTURE.md §6). */
export const NAV_SIDE_MIN_WIDTH = 900;
export const WIDE_QUERY = `(min-width: ${NAV_SIDE_MIN_WIDTH}px)`;

export type NavLayout = 'side' | 'bottom';

type MatchMediaFn = (query: string) => MediaQueryList;

function defaultMatchMedia(): MatchMediaFn | undefined {
  // jsdom может не иметь matchMedia (как в motion.svelte.ts).
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return undefined;
  return window.matchMedia.bind(window);
}

export class LayoutState {
  readonly #query: MediaQueryList | undefined;
  /** Без matchMedia считаем окно широким: десктопное окно Tauri по умолчанию ≥ 900 px. */
  #wide = $state(true);

  constructor(matchMedia: MatchMediaFn | undefined = defaultMatchMedia()) {
    this.#query = matchMedia?.(WIDE_QUERY);
    if (this.#query) this.#wide = this.#query.matches;
  }

  get layout(): NavLayout {
    return this.#wide ? 'side' : 'bottom';
  }

  /** Подписка на изменение ширины; вызывается из `$effect`, возвращает отписку. */
  listen(): () => void {
    const query = this.#query;
    if (!query || typeof query.addEventListener !== 'function') return () => {};
    const onChange = (): void => {
      this.#wide = query.matches;
    };
    query.addEventListener('change', onChange);
    // Значение могло измениться между конструктором и подпиской.
    onChange();
    return () => {
      query.removeEventListener('change', onChange);
    };
  }
}

/** Контекст раскладки для страниц внутри оболочки. */
export const [getLayoutState, setLayoutState] = createContext<LayoutState>();
