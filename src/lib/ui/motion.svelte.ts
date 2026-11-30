// Состояние отключаемых анимаций (ADR-15, T-005.1). Читает атрибут `data-motion` на <html>
// и системную настройку `prefers-reduced-motion`; синглтон `motion` используется компонентами,
// чтобы добавлять transition/animate-классы только при включённых анимациях.

export type MotionMode = 'reduced' | 'full' | 'system';

function readMode(): MotionMode {
  const value =
    typeof document !== 'undefined' ? document.documentElement.getAttribute('data-motion') : null;
  return value === 'reduced' || value === 'full' ? value : 'system';
}

function systemPrefersReduced(): boolean {
  // jsdom может не иметь matchMedia — трактуем как «не уменьшено».
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return false;
  return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
}

export class MotionState {
  #mode = $state<MotionMode>(readMode());
  /** Значение системной настройки; обновляется событием `change` media query. */
  #system = $state<boolean>(systemPrefersReduced());

  constructor() {
    if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return;
    const query = window.matchMedia('(prefers-reduced-motion: reduce)');
    if (typeof query.addEventListener !== 'function') return;
    query.addEventListener('change', () => {
      this.#system = query.matches;
    });
  }

  /**
   * true, когда анимации должны быть выключены: `<html data-motion="reduced">`, либо ОС просит
   * уменьшить движение, а атрибут не равен `full`.
   */
  get reduced(): boolean {
    if (this.#mode === 'reduced') return true;
    if (this.#mode === 'full') return false;
    return this.#system;
  }

  /** Устанавливает `<html data-motion>` в 'reduced' | 'full' или снимает его для 'system'. */
  set(mode: MotionMode): void {
    this.#mode = mode;
    if (typeof document === 'undefined') return;
    if (mode === 'system') {
      document.documentElement.removeAttribute('data-motion');
    } else {
      document.documentElement.setAttribute('data-motion', mode);
    }
  }
}

/** Синглтон состояния анимаций. */
export const motion = new MotionState();
