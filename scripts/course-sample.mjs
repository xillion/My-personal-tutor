#!/usr/bin/env node
// Эталонные курсы (T-107): `just course-sample` собирает courses/sample-* в dist/courses/*.mpt и
// копирует пакеты в tests/e2e/fixtures/courses/ — их коммитят (решение владельца 2026-12-03):
// CI не ставит Python и голоса Piper. Рядом с пакетом — `<id>.mpt.sources`: хеш исходников, из
// которых он собран. `--check` (входит в `just check`) сверяет хеш с текущими исходниками и
// падает, если курс изменили, а пакет не пересобрали.
//
// Хеш исходников — SHA-256 по файлам курса в порядке путей (`/`, побайтно): путь, `\0`,
// содержимое, `\0`. Каталоги и файлы, начинающиеся с точки (`.mptc-cache`), не входят.
// Изменение компилятора или формата хеш не меняет: тогда пакеты пересобирают вручную.
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export const COURSES = ['sample-en', 'sample-math'];
export const FIXTURES_DIR = 'tests/e2e/fixtures/courses';

/** Файлы курса: пути от `root` через `/`, без скрытых, в порядке побайтного сравнения. */
export function listSources(root) {
  const out = [];
  const walk = (dir, rel) => {
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
      if (entry.name.startsWith('.')) continue;
      const relPath = rel ? `${rel}/${entry.name}` : entry.name;
      const full = path.join(dir, entry.name);
      if (entry.isDirectory()) walk(full, relPath);
      else if (entry.isFile()) out.push(relPath);
    }
  };
  walk(root, '');
  return out.sort((a, b) => Buffer.compare(Buffer.from(a), Buffer.from(b)));
}

/** `sha256:<hex>` исходников курса в каталоге `root`. */
export function sourcesHash(root) {
  const hash = createHash('sha256');
  for (const rel of listSources(root)) {
    hash.update(rel);
    hash.update('\0');
    hash.update(fs.readFileSync(path.join(root, rel)));
    hash.update('\0');
  }
  return `sha256:${hash.digest('hex')}`;
}

/** Курсы, чей закоммиченный пакет отсутствует или собран не из текущих исходников. */
export function staleCourses(repo, courses = COURSES) {
  const stale = [];
  for (const course of courses) {
    const mpt = path.join(repo, FIXTURES_DIR, `${course}.mpt`);
    const stamp = `${mpt}.sources`;
    const expected = sourcesHash(path.join(repo, 'courses', course));
    const actual = fs.existsSync(stamp) ? fs.readFileSync(stamp, 'utf8').trim() : null;
    if (!fs.existsSync(mpt) || actual !== expected) stale.push(course);
  }
  return stale;
}

function build(repo) {
  const env = { ...process.env };
  // Piper из `just tts-setup`, если автор не указал свой.
  const venvPython =
    process.platform === 'win32'
      ? path.join(repo, '.venv-tts', 'Scripts', 'python.exe')
      : path.join(repo, '.venv-tts', 'bin', 'python');
  if (!env.MPTC_PYTHON && fs.existsSync(venvPython)) env.MPTC_PYTHON = venvPython;
  const voices = path.join(repo, '.mptc-voices');
  if (!env.MPTC_TTS_VOICES && fs.existsSync(voices)) env.MPTC_TTS_VOICES = voices;

  fs.mkdirSync(path.join(repo, FIXTURES_DIR), { recursive: true });
  for (const course of COURSES) {
    const out = path.join('dist', 'courses', `${course}.mpt`);
    const result = spawnSync(
      'cargo',
      [
        'run',
        '-q',
        '--locked',
        '-p',
        'mptc',
        '--',
        'build',
        path.join('courses', course),
        '-o',
        out,
      ],
      { cwd: repo, env, stdio: 'inherit' },
    );
    if (result.error || result.status !== 0) {
      const reason = result.error ? `: ${result.error.message}` : '';
      console.error(`course-sample: mptc build ${course} failed${reason}`);
      process.exit(result.status || 1);
    }
    const fixture = path.join(repo, FIXTURES_DIR, `${course}.mpt`);
    fs.copyFileSync(path.join(repo, out), fixture);
    fs.writeFileSync(`${fixture}.sources`, `${sourcesHash(path.join(repo, 'courses', course))}\n`);
    console.log(`course-sample: ${course} -> ${path.relative(repo, fixture)}`);
  }
}

const isMain = process.argv[1] && fileURLToPath(import.meta.url) === path.resolve(process.argv[1]);
if (isMain) {
  const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
  if (process.argv.includes('--check')) {
    const stale = staleCourses(repo);
    if (stale.length > 0) {
      console.error(
        `course-sample: packages in ${FIXTURES_DIR} are out of date for: ${stale.join(', ')}. ` +
          'Rebuild them with `just course-sample` (needs `just tts-setup`) and commit.',
      );
      process.exit(1);
    }
    console.log('course-sample: committed packages match course sources');
  } else {
    build(repo);
  }
}
