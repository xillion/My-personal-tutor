#!/usr/bin/env node
// Релизная сборка фронтенда не должна содержать разметку страницы `/dev` (T-007, 01_ARCHITECTURE
// §4a), но обязана содержать страницы автора (ADR-30, T-008, T-004.5): витрину `/author/ui` и
// стенд «Проверка платформы» `/author/platform`. Страницы автора есть во всех сборках и
// открываются только ролью, поэтому их маркеры обязательны в каждом бандле — иначе страница
// молча выпала бы из релиза.
//
// `/dev` открыт в `vite dev` и в `just build-e2e` (`VITE_MPT_E2E=1`), а в `pnpm build` его
// шаблон должен вырезаться целиком: маркер `ping-output` — `data-testid` вывода `app_ping`.
//
// Использование: node scripts/check-release-bundle.mjs [каталог=build]
// Код выхода: 0 — чисто, 1 — найдена разметка `/dev` или нет страницы автора,
// 2 — каталог не найден / нет JS.
import { readdir, readFile, stat } from 'node:fs/promises';
import { extname, join, relative } from 'node:path';
import { pathToFileURL } from 'node:url';

/**
 * `ping-output` — `data-testid` вывода `app_ping` на `/dev` (смоук E2E); `__MPT_E2E_PICK__` —
 * подмена диалога выбора файла в E2E (`pickCoursePackage`, `src/lib/ipc/client.ts`, ADR-35).
 */
export const FORBIDDEN_MARKERS = ['ping-output', '__MPT_E2E_PICK__'];
/** Маркеры страниц автора, которые обязаны быть в любой сборке. */
export const REQUIRED_MARKERS = ['showcase-buttons', 'platform-stand'];

/**
 * @param {string} text
 * @returns {string[]}
 */
export function findMarkers(text) {
  return FORBIDDEN_MARKERS.filter((marker) => text.includes(marker));
}

/** @param {string} dir @returns {AsyncGenerator<string>} */
async function* walk(dir) {
  for (const entry of await readdir(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) yield* walk(path);
    else if (entry.isFile() && ['.js', '.html'].includes(extname(entry.name))) yield path;
  }
}

async function main() {
  const args = process.argv.slice(2);
  const root = args.find((arg) => !arg.startsWith('--')) ?? 'build';
  const info = await stat(root).catch(() => null);
  if (!info?.isDirectory()) {
    console.error(`check-release-bundle: каталог "${root}" не найден — сначала pnpm build`);
    return 2;
  }
  let files = 0;
  let problems = 0;
  const requiredFound = new Set();
  for await (const file of walk(root)) {
    files += 1;
    const text = await readFile(file, 'utf8');
    for (const marker of REQUIRED_MARKERS) {
      if (text.includes(marker)) requiredFound.add(marker);
    }
    for (const marker of findMarkers(text)) {
      problems += 1;
      console.error(`${relative(process.cwd(), file)}: найден маркер dev-кода "${marker}"`);
    }
  }
  if (files === 0) {
    console.error(`check-release-bundle: в "${root}" нет файлов .js/.html`);
    return 2;
  }
  if (problems > 0) {
    console.error('check-release-bundle: страница /dev попала в релизную сборку');
    return 1;
  }
  const missing = REQUIRED_MARKERS.filter((marker) => !requiredFound.has(marker));
  if (missing.length > 0) {
    console.error(`check-release-bundle: в сборке нет страницы автора (маркер "${missing[0]}")`);
    return 1;
  }
  console.log(`check-release-bundle: OK (${files} файлов без страницы /dev, страницы автора есть)`);
  return 0;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  process.exitCode = await main().catch((/** @type {unknown} */ error) => {
    console.error('check-release-bundle: ошибка чтения:', error);
    return 2;
  });
}
