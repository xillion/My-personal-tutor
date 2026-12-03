#!/usr/bin/env node
// Релизная сборка фронтенда не должна содержать стенд спайков (T-004.1) и разметку страницы
// `/dev` (T-007, 01_ARCHITECTURE §4a), но обязана содержать витрину `/author/ui` (ADR-30,
// T-008): страницы автора есть во всех сборках и открываются только ролью. Страховка для
// плагина `stubSpikesStandInRelease` в vite.config.ts (он привязан к пути файла и при
// переименовании молча перестал бы работать) и для условия сборки в
// `src/routes/dev/+page.svelte`: страница открыта в `just build-e2e` (`VITE_MPT_E2E=1`),
// а в `pnpm build` её шаблон должен вырезаться целиком.
//
// alpha-сборка (ADR-26, `--allow-spikes`): стенд спайков в ней есть намеренно — маркеры стенда
// разрешены и обязательны (хотя бы `spike_`), а разметки `/dev` по-прежнему быть не должно.
// Обязательные маркеры витрины проверяются в обоих режимах.
//
// Использование: node scripts/check-release-bundle.mjs [каталог=build] [--allow-spikes]
// Код выхода: 0 — чисто, 1 — найдены запрещённые маркеры, нет стенда при --allow-spikes или
// нет витрины `/author/ui`, 2 — каталог не найден / нет JS.
import { readdir, readFile, stat } from 'node:fs/promises';
import { extname, join, relative } from 'node:path';
import { pathToFileURL } from 'node:url';

/** Маркеры стенда спайков: имена команд `spike_*` и компонент стенда. */
export const SPIKES_MARKERS = ['spike_', 'SpikesStand'];
/** `ping-output` — `data-testid` вывода `app_ping` на `/dev` (смоук E2E). */
export const DEV_PAGE_MARKERS = ['ping-output'];
export const FORBIDDEN_MARKERS = [...SPIKES_MARKERS, ...DEV_PAGE_MARKERS];
/** Маркеры, которые обязаны быть в любой сборке: без них витрина молча выпала бы из неё. */
export const REQUIRED_MARKERS = ['showcase-buttons'];
/** Маркер, который обязан быть в alpha-сборке: без него стенд молча выпал бы из неё. */
export const REQUIRED_SPIKES_MARKER = 'spike_';

/**
 * @param {string} text
 * @param {{ allowSpikes?: boolean }} [options]
 * @returns {string[]}
 */
export function findMarkers(text, { allowSpikes = false } = {}) {
  const forbidden = allowSpikes ? DEV_PAGE_MARKERS : FORBIDDEN_MARKERS;
  return forbidden.filter((marker) => text.includes(marker));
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
  const allowSpikes = args.includes('--allow-spikes');
  const root = args.find((arg) => !arg.startsWith('--')) ?? 'build';
  const info = await stat(root).catch(() => null);
  if (!info?.isDirectory()) {
    console.error(`check-release-bundle: каталог "${root}" не найден — сначала pnpm build`);
    return 2;
  }
  let files = 0;
  let problems = 0;
  let standFound = false;
  const requiredFound = new Set();
  for await (const file of walk(root)) {
    files += 1;
    const text = await readFile(file, 'utf8');
    if (text.includes(REQUIRED_SPIKES_MARKER)) standFound = true;
    for (const marker of REQUIRED_MARKERS) {
      if (text.includes(marker)) requiredFound.add(marker);
    }
    for (const marker of findMarkers(text, { allowSpikes })) {
      problems += 1;
      console.error(`${relative(process.cwd(), file)}: найден маркер dev-кода "${marker}"`);
    }
  }
  if (files === 0) {
    console.error(`check-release-bundle: в "${root}" нет файлов .js/.html`);
    return 2;
  }
  if (problems > 0) {
    console.error(
      allowSpikes
        ? 'check-release-bundle: страница /dev попала в alpha-сборку'
        : 'check-release-bundle: стенд спайков или страница /dev попали в релизную сборку',
    );
    return 1;
  }
  const missing = REQUIRED_MARKERS.filter((marker) => !requiredFound.has(marker));
  if (missing.length > 0) {
    console.error(`check-release-bundle: в сборке нет витрины /author/ui (маркер "${missing[0]}")`);
    return 1;
  }
  if (allowSpikes) {
    if (!standFound) {
      console.error(
        `check-release-bundle: в alpha-сборке нет стенда спайков (маркер "${REQUIRED_SPIKES_MARKER}") — собрано без VITE_MPT_SPIKES=1?`,
      );
      return 1;
    }
    console.log(
      `check-release-bundle: OK (${files} файлов, стенд спайков есть, страницы /dev нет, витрина /author/ui есть)`,
    );
    return 0;
  }
  console.log(
    `check-release-bundle: OK (${files} файлов без стенда спайков и страницы /dev, витрина /author/ui есть)`,
  );
  return 0;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  process.exitCode = await main().catch((/** @type {unknown} */ error) => {
    console.error('check-release-bundle: ошибка чтения:', error);
    return 2;
  });
}
