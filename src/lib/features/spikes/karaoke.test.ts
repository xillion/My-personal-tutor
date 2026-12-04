// Разбор `speech.json` и подсветка слов по таймкодам (T-004.5): чистые функции без DOM.
import { describe, expect, it } from 'vitest';
import speech from '../../../../src-tauri/spikes/speech.json';
import { KaraokeSpike, parseSayDocument, wordAt, type KaraokeWord } from './karaoke.svelte.js';

const WORDS: KaraokeWord[] = [
  { tid: 'w0', text: 'one', start: 0.1, end: 0.4 },
  { tid: 'w1', text: 'two', start: 0.5, end: 0.8 },
  { tid: 'w2', text: 'three', start: 0.9, end: 1.2 },
];

/** Экземпляр с коротким документом: разбор настоящего `speech.json` проверяется отдельно. */
function spikeWith(words: KaraokeWord[]): KaraokeSpike {
  const spike = new KaraokeSpike();
  Object.assign(spike, {
    doc: {
      duration: 2,
      coverage: { matched: words.length, total: words.length },
      words,
      tokens: [],
    },
  });
  return spike;
}

describe('wordAt', () => {
  it('returns the last word whose start is not after the time', () => {
    expect(wordAt(WORDS, 0.05)).toBe(-1);
    expect(wordAt(WORDS, 0.1)).toBe(0);
    expect(wordAt(WORDS, 0.7)).toBe(1);
    expect(wordAt(WORDS, 5)).toBe(2);
  });

  it('returns -1 for an empty list', () => {
    expect(wordAt([], 1)).toBe(-1);
  });
});

describe('KaraokeSpike.tick', () => {
  it('changes the highlight in order and records the lag in ms', () => {
    const spike = spikeWith(WORDS);
    const sequence = [0, 0.2, 0.6, 0.6, 1].map((time) => {
      spike.tick(time);
      return spike.current;
    });
    expect(sequence).toEqual([-1, 0, 1, 1, 2]);
    const report = spike.report();
    expect(report.changes).toBe(3);
    expect(report.order).toBe(true);
    expect(report.lagMs.count).toBe(3);
    expect(report.lagMs.p50).toBeCloseTo(100);
    expect(report.lagMs.p95).toBeCloseTo(100);
    expect(report.lagMs.max).toBeCloseTo(100);
  });

  it('restarts order tracking after a seek', () => {
    const spike = spikeWith(WORDS);
    spike.tick(0.2);
    spike.tick(0.6);
    spike.seek(0);
    spike.tick(0.2);
    expect(spike.current).toBe(0);
    expect(spike.report().changes).toBe(3);
    expect(spike.report().order).toBe(true);
  });

  it('reports words, coverage, duration, changes, order and lag summary', () => {
    const spike = spikeWith(WORDS);
    spike.tick(0.2);
    expect(spike.report()).toEqual({
      words: 3,
      coverage: { matched: 3, total: 3 },
      duration: 2,
      changes: 1,
      order: true,
      lagMs: { count: 1, p50: 100, p95: 100, max: 100 },
    });
  });
});

describe('parseSayDocument', () => {
  it('parses the committed Piper document', () => {
    const doc = parseSayDocument(speech);
    expect(doc.words).toHaveLength(68);
    expect(doc.coverage).toEqual({ matched: 67, total: 68 });
    expect(doc.words[0]).toEqual({ tid: 's0.w0', text: 'Mr', start: 0.174, end: 0.708 });
    expect(doc.tokens.slice(0, 3)).toEqual([
      { kind: 'word', index: 0, text: 'Mr' },
      { kind: 'text', text: '.' },
      { kind: 'text', text: ' ' },
    ]);
  });

  it('throws on an unsupported format', () => {
    expect(() => parseSayDocument({ format: 2 })).toThrow();
  });
});
