// Родительский шлюз: пример на умножение + крупная клавиатура. Это UX-барьер для ребёнка,
// а не защита от атакующего: команды Rust им не закрываются.

export const UNLOCK_MS = 10 * 60 * 1000; // 600_000
export const LOCKOUT_MS = 30 * 1000; // 30_000
export const MAX_FAILURES = 3;
export const MAX_INPUT_DIGITS = 4;

export interface Challenge {
  a: number;
  b: number;
}

export type SubmitResult = 'unlocked' | 'wrong' | 'locked-out' | 'empty' | 'locked';

export interface GateDeps {
  now?: () => number;
  random?: () => number;
}

/**
 * Состояние одного шлюза. Время читается через инжектируемые `now`/`random`, поэтому
 * состояние детерминированно в тестах; геттеры дополнительно читают реактивную копию
 * часов (`#nowMs`), чтобы компонент перерисовывался после `refresh()`.
 */
export class ParentGateState {
  #now: () => number;
  #random: () => number;
  /** Реактивная копия `#now()`, обновляется только `refresh()`. */
  #nowMs = $state(0);
  #unlockedUntil = $state<number | null>(null);
  #lockedUntil = $state<number | null>(null);

  challenge = $state<Challenge>({ a: 0, b: 0 });
  input = $state('');
  /** Подряд неверных ответов с последней разблокировки/блокировки. */
  failures = $state(0);

  constructor(deps: GateDeps = {}) {
    this.#now = deps.now ?? Date.now;
    this.#random = deps.random ?? Math.random;
    this.refresh();
    this.#newChallenge();
  }

  /** Перечитывает `now()` в реактивный `#nowMs`, чтобы компоненты перерисовались. */
  refresh(): void {
    this.#nowMs = this.#now();
  }

  // Чтение `#nowMs` подписывает геттер на `refresh()`; само значение не используется —
  // время берётся из `#now()` напрямую, чтобы работали инжектируемые/фейковые часы.
  get unlocked(): boolean {
    const _nowMs = this.#nowMs;
    const until = this.#unlockedUntil;
    return until !== null && this.#now() < until;
  }

  get lockedOut(): boolean {
    const _nowMs = this.#nowMs;
    const until = this.#lockedUntil;
    return until !== null && this.#now() < until;
  }

  get lockRemainingSec(): number {
    const _nowMs = this.#nowMs;
    const until = this.#lockedUntil;
    if (until === null) return 0;
    return Math.max(0, Math.ceil((until - this.#now()) / 1000));
  }

  press(digit: number): void {
    if (this.lockedOut || this.unlocked) return;
    if (this.input.length >= MAX_INPUT_DIGITS) return;
    if (!Number.isInteger(digit) || digit < 0 || digit > 9) return;
    this.input += String(digit);
  }

  backspace(): void {
    this.input = this.input.slice(0, -1);
  }

  clear(): void {
    this.input = '';
  }

  submit(): SubmitResult {
    if (this.lockedOut) return 'locked';
    if (this.unlocked) return 'unlocked';
    if (this.input === '') return 'empty';

    const answer = this.challenge.a * this.challenge.b;
    if (Number(this.input) === answer) {
      this.#unlockedUntil = this.#now() + UNLOCK_MS;
      this.failures = 0;
      this.input = '';
      return 'unlocked';
    }

    this.failures += 1;
    if (this.failures >= MAX_FAILURES) {
      this.#lockedUntil = this.#now() + LOCKOUT_MS;
      this.failures = 0;
      this.#newChallenge();
      return 'locked-out';
    }

    this.#newChallenge();
    return 'wrong';
  }

  /** Завершает разблокировку прямо сейчас и выдаёт новый пример. */
  lock(): void {
    this.#unlockedUntil = null;
    this.#newChallenge();
  }

  /** Новый пример (`a` ∈ 10..99, `b` ∈ 2..9) и очистка ввода. */
  #newChallenge(): void {
    this.challenge = {
      a: 10 + Math.floor(this.#random() * 90),
      b: 2 + Math.floor(this.#random() * 8),
    };
    this.input = '';
  }
}

/** Общий для всего приложения шлюз: разблокировка действует сразу на все гейты. */
export const parentGate = new ParentGateState();
