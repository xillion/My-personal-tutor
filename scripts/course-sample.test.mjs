// @vitest-environment node
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { FIXTURES_DIR, listSources, sourcesHash, staleCourses } from './course-sample.mjs';

let repo;

function write(rel, content) {
  const file = path.join(repo, rel);
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, content);
}

beforeEach(() => {
  repo = fs.mkdtempSync(path.join(os.tmpdir(), 'mpt-course-sample-'));
  write('courses/c/course.yaml', 'id: c\n');
  write('courses/c/lessons/01/lesson.md', 'hello\n');
  write('courses/c/.mptc-cache/tts/x.wav', 'cache');
});

afterEach(() => {
  fs.rmSync(repo, { recursive: true, force: true });
});

describe('sourcesHash', () => {
  it('lists sources in byte order and skips hidden entries', () => {
    expect(listSources(path.join(repo, 'courses/c'))).toEqual([
      'course.yaml',
      'lessons/01/lesson.md',
    ]);
  });

  it('ignores the build cache but sees content and path changes', () => {
    const root = path.join(repo, 'courses/c');
    const before = sourcesHash(root);
    expect(before).toMatch(/^sha256:[0-9a-f]{64}$/);
    write('courses/c/.mptc-cache/media/y.m4a', 'more cache');
    expect(sourcesHash(root)).toBe(before);
    write('courses/c/lessons/01/lesson.md', 'hello!\n');
    expect(sourcesHash(root)).not.toBe(before);
  });
});

describe('staleCourses', () => {
  it('reports a missing package, then a stale stamp, then nothing', () => {
    expect(staleCourses(repo, ['c'])).toEqual(['c']);
    write(`${FIXTURES_DIR}/c.mpt`, 'zip');
    write(`${FIXTURES_DIR}/c.mpt.sources`, 'sha256:old\n');
    expect(staleCourses(repo, ['c'])).toEqual(['c']);
    write(`${FIXTURES_DIR}/c.mpt.sources`, `${sourcesHash(path.join(repo, 'courses/c'))}\n`);
    expect(staleCourses(repo, ['c'])).toEqual([]);
  });
});
