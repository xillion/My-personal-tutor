// Раздел (3): караоке по таймкодам слов из `speech.json` (формат `mptc tts --say`, §2.3).
//
// Разбор документа и поиск слова по времени — чистые функции, тестируемые без DOM; класс
// проигрывает аудио и в каждом кадре rAF сравнивает `currentTime` с таймкодами. Задержка
// подсветки = время аудио в момент смены слова минус `start` слова.
import speech from '../../../../src-tauri/spikes/speech.json';
import { summarize, type Summary } from './stats.js';

export interface KaraokeWord {
  tid: string;
  text: string;
  start: number;
  end: number;
}

export type KaraokeToken =
  { kind: 'word'; index: number; text: string } | { kind: 'text'; text: string };

export interface KaraokeDoc {
  duration: number;
  coverage: { matched: number; total: number };
  words: KaraokeWord[];
  tokens: KaraokeToken[];
}

/** Отчёт раздела: что записано за прогон и задержка подсветки, мс. */
export interface KaraokeReport {
  words: number;
  coverage: { matched: number; total: number };
  duration: number;
  changes: number;
  order: boolean;
  lagMs: Summary;
}

function record(value: unknown, what: string): Record<string, unknown> {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) {
    throw new Error(`${what} must be an object`);
  }
  return value as Record<string, unknown>;
}

function finiteNumber(value: unknown, what: string): number {
  if (typeof value !== 'number' || !Number.isFinite(value)) {
    throw new Error(`${what} must be a finite number`);
  }
  return value;
}

function text(value: unknown, what: string): string {
  if (typeof value !== 'string') throw new Error(`${what} must be a string`);
  return value;
}

/**
 * Разбор `speech.json` (формат `--say` 1).
 *
 * `sentences[].inlines[]` — `word` (`tid`, `text`, `t: [start, end]`), `space` или `punct`
 * (`text`). Слова нумеруются сквозь весь документ; предложения в тексте разделяются пробелом.
 *
 * @throws {Error} если документ не соответствует формату.
 */
export function parseSayDocument(value: unknown): KaraokeDoc {
  const doc = record(value, 'speech document');
  if (doc.format !== 1) throw new Error(`unsupported speech format ${String(doc.format)}`);
  const audio = record(doc.audio, 'audio');
  const coverage = record(doc.coverage, 'coverage');
  const sentences = doc.sentences;
  if (!Array.isArray(sentences)) throw new Error('sentences must be an array');

  const words: KaraokeWord[] = [];
  const tokens: KaraokeToken[] = [];
  for (const [sentenceIndex, rawSentence] of sentences.entries()) {
    if (sentenceIndex > 0) tokens.push({ kind: 'text', text: ' ' });
    const sentence = record(rawSentence, `sentences[${sentenceIndex}]`);
    const inlines = sentence.inlines;
    if (!Array.isArray(inlines)) {
      throw new Error(`sentences[${sentenceIndex}].inlines must be an array`);
    }
    for (const [inlineIndex, rawInline] of inlines.entries()) {
      const where = `sentences[${sentenceIndex}].inlines[${inlineIndex}]`;
      const inline = record(rawInline, where);
      switch (inline.type) {
        case 'word': {
          const t = inline.t;
          if (!Array.isArray(t) || t.length !== 2) {
            throw new Error(`${where}.t must be [start, end]`);
          }
          const start = finiteNumber(t[0], `${where}.t[0]`);
          const end = finiteNumber(t[1], `${where}.t[1]`);
          const index = words.length;
          words.push({
            tid: text(inline.tid, `${where}.tid`),
            text: text(inline.text, `${where}.text`),
            start,
            end,
          });
          tokens.push({ kind: 'word', index, text: text(inline.text, `${where}.text`) });
          break;
        }
        case 'space':
          tokens.push({ kind: 'text', text: ' ' });
          break;
        case 'punct':
          tokens.push({ kind: 'text', text: text(inline.text, `${where}.text`) });
          break;
        default:
          throw new Error(`${where}.type ${JSON.stringify(inline.type)} is not supported`);
      }
    }
  }

  return {
    duration: finiteNumber(audio.duration, 'audio.duration'),
    coverage: {
      matched: finiteNumber(coverage.matched, 'coverage.matched'),
      total: finiteNumber(coverage.total, 'coverage.total'),
    },
    words,
    tokens,
  };
}

/**
 * Индекс последнего слова с `start <= time`; `-1` до первого слова.
 * Бинарный поиск, O(log n).
 */
export function wordAt(words: readonly KaraokeWord[], time: number): number {
  let low = 0;
  let high = words.length - 1;
  let found = -1;
  while (low <= high) {
    const middle = (low + high) >> 1;
    const word = words[middle];
    if (word === undefined) break;
    if (word.start <= time) {
      found = middle;
      low = middle + 1;
    } else {
      high = middle - 1;
    }
  }
  return found;
}

export class KaraokeSpike {
  readonly doc: KaraokeDoc = parseSayDocument(speech);
  /** Индекс подсвеченного слова. */
  current = $state(-1);
  /** Идёт ли воспроизведение: Play/Stop и отчёт читают это поле. */
  playing = $state(false);
  /** Число смен подсветки и задержки — состояние, чтобы отчёт обновлял раздел. */
  changes = $state(0);
  order = $state(true);
  lagMs = $state<Summary>(summarize([]));

  #orderIndex: number | null = null;
  #lags: number[] = [];
  #audio: HTMLAudioElement | null = null;
  #frame: number | null = null;

  /**
   * Один кадр: время аудио (с) → смена подсветки; при смене пишет задержку
   * `(time - word.start) * 1000` мс.
   */
  tick(time: number): void {
    const index = wordAt(this.doc.words, time);
    if (index === this.current) return;
    this.current = index;
    const word = this.doc.words[index];
    if (word === undefined) return;
    this.changes += 1;
    this.#lags.push((time - word.start) * 1000);
    if (this.#orderIndex !== null && index <= this.#orderIndex) this.order = false;
    this.#orderIndex = index;
    this.lagMs = summarize(this.#lags);
  }

  /** Начинает воспроизведение `src` и цикл rAF, вызывающий `tick(audio.currentTime)`. */
  async start(src: string): Promise<void> {
    this.stop();
    this.#resetMeasurement();
    this.playing = true;
    const audio = new Audio(src);
    this.#audio = audio;
    audio.preload = 'auto';
    audio.addEventListener('ended', () => {
      if (this.#audio === audio) this.playing = false;
    });
    try {
      await audio.play();
    } catch (error: unknown) {
      this.playing = false;
      throw error;
    }
    const loop = (): void => {
      if (this.#audio !== audio) return;
      this.tick(audio.currentTime);
      this.#frame = requestAnimationFrame(loop);
    };
    this.#frame = requestAnimationFrame(loop);
  }

  /** Перемотка к слову `index`; воспроизведение продолжается, если было на паузе. */
  seek(index: number): void {
    const word = this.doc.words[index];
    if (word === undefined) return;
    // Перемотка — не нарушение естественного порядка: сравнение начинается заново.
    this.#orderIndex = null;
    if (this.#audio === null) return;
    this.#audio.currentTime = word.start;
    if (this.#audio.paused) void this.#audio.play();
  }

  stop(): void {
    if (this.#frame !== null) cancelAnimationFrame(this.#frame);
    this.#frame = null;
    this.#audio?.pause();
    this.playing = false;
  }

  dispose(): void {
    this.stop();
    this.#audio?.removeAttribute('src');
    this.#audio = null;
  }

  report(): KaraokeReport {
    return {
      words: this.doc.words.length,
      coverage: this.doc.coverage,
      duration: this.doc.duration,
      changes: this.changes,
      order: this.order,
      lagMs: this.lagMs,
    };
  }

  /** Новый прогон: отчёт и порядок подсветки считаются с нуля. */
  #resetMeasurement(): void {
    this.current = -1;
    this.changes = 0;
    this.order = true;
    this.lagMs = summarize([]);
    this.#orderIndex = null;
    this.#lags = [];
  }
}
