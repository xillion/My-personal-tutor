#!/usr/bin/env node
// Метаданные предварительной сборки (ADR-26, T-409) для `.github/workflows/prerelease.yml`.
//
//   node scripts/release-meta.mjs check [--tag vX.Y.Z-alpha.N] [--channel alpha|beta]
//     Сверяет версию в Cargo.toml (`[workspace.package]`, единый источник) и package.json,
//     а с `--tag` — что тег равен `v<версия>` и версия — pre-release `-alpha.N`/`-beta.N`.
//     Печатает `version=`, `channel=`, `tag=`, `publish=` и дописывает их в $GITHUB_OUTPUT.
//     Без `--tag` — пробный прогон (dry-run): канал из `--channel` или из версии, publish=false.
//   node scripts/release-meta.mjs notes --version V --channel C [--template путь]
//     Печатает описание релиза из шаблона `.github/prerelease-notes.md`.
//
// Код выхода: 0 — успех, 1 — ошибка проверки или аргументов.
import { appendFileSync, readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

export const CHANNELS = /** @type {const} */ (['alpha', 'beta']);
const PRERELEASE = /^(\d+)\.(\d+)\.(\d+)-(alpha|beta)\.(\d+)$/;
const DEFAULT_TEMPLATE = '.github/prerelease-notes.md';

/**
 * Версия из секции `[workspace.package]` корневого Cargo.toml.
 * @param {string} toml
 * @returns {string}
 */
export function cargoWorkspaceVersion(toml) {
  const section = toml.split(/^\[/m).find((part) => part.startsWith('workspace.package]'));
  const match = section?.match(/^version\s*=\s*"([^"]+)"/m);
  if (!match?.[1]) throw new Error('Cargo.toml: нет version в [workspace.package]');
  return match[1];
}

/**
 * Канал pre-release версии (`0.1.0-alpha.1` → `alpha`) или `null`, если версия не pre-release
 * поддерживаемого вида.
 * @param {string} version
 * @returns {'alpha' | 'beta' | null}
 */
export function channelOf(version) {
  const match = PRERELEASE.exec(version);
  return match ? /** @type {'alpha' | 'beta'} */ (match[4]) : null;
}

/**
 * @param {{ cargo: string, npm: string, tag?: string, channel?: string }} input
 * @returns {{ version: string, channel: string, tag: string, publish: boolean }}
 */
export function resolveMeta({ cargo, npm, tag, channel }) {
  if (cargo !== npm) {
    throw new Error(`версии расходятся: Cargo.toml ${cargo}, package.json ${npm}`);
  }
  const version = cargo;
  const derived = channelOf(version);
  if (channel !== undefined && !CHANNELS.includes(/** @type {never} */ (channel))) {
    throw new Error(`неизвестный канал "${channel}" (ожидается ${CHANNELS.join(' или ')})`);
  }
  if (tag !== undefined) {
    if (channel !== undefined) throw new Error('--channel не задаётся вместе с --tag');
    if (tag !== `v${version}`) {
      throw new Error(`тег ${tag} не совпадает с версией ${version} (ожидается v${version})`);
    }
    if (derived === null) {
      throw new Error(`версия ${version} — не pre-release вида X.Y.Z-alpha.N или X.Y.Z-beta.N`);
    }
    return { version, channel: derived, tag, publish: true };
  }
  const resolved = channel ?? derived;
  if (resolved === null) {
    throw new Error(`версия ${version} не pre-release: укажите --channel alpha|beta`);
  }
  return { version, channel: resolved, tag: '', publish: false };
}

/**
 * Подставляет `{{version}}`/`{{channel}}` и оставляет только блоки своего канала:
 * `<!-- alpha -->…<!-- /alpha -->`, `<!-- beta -->…<!-- /beta -->`.
 * @param {string} template
 * @param {{ version: string, channel: string }} meta
 * @returns {string}
 */
export function renderNotes(template, { version, channel }) {
  let text = template;
  for (const name of CHANNELS) {
    const block = new RegExp(`<!-- ${name} -->\\n?([\\s\\S]*?)<!-- /${name} -->\\n?`, 'g');
    text = text.replace(block, (_all, body) => (name === channel ? body : ''));
  }
  text = text.replaceAll('{{version}}', version).replaceAll('{{channel}}', channel);
  // Комментарий-заголовок шаблона (для сопровождающих) в описание релиза не попадает.
  text = text.replace(/^<!--[\s\S]*?-->\n+/, '');
  const leftover = /\{\{[^}]*\}\}|<!-- \/?(alpha|beta) -->/.exec(text);
  if (leftover) throw new Error(`шаблон: не разобрано "${leftover[0]}"`);
  return text;
}

/**
 * @param {string[]} argv
 * @returns {Record<string, string>}
 */
function parseFlags(argv) {
  /** @type {Record<string, string>} */
  const flags = {};
  for (let i = 0; i < argv.length; i += 2) {
    const key = argv[i];
    const value = argv[i + 1];
    if (!key?.startsWith('--') || value === undefined)
      throw new Error(`аргументы: ${argv.join(' ')}`);
    // Пустое значение (`--channel ""` из пустого input workflow) равно отсутствию флага.
    if (value !== '') flags[key.slice(2)] = value;
  }
  return flags;
}

function main() {
  const [command, ...rest] = process.argv.slice(2);
  const flags = parseFlags(rest);
  if (command === 'check') {
    const meta = resolveMeta({
      cargo: cargoWorkspaceVersion(readFileSync('Cargo.toml', 'utf8')),
      npm: JSON.parse(readFileSync('package.json', 'utf8')).version,
      tag: flags['tag'],
      channel: flags['channel'],
    });
    const lines = Object.entries(meta).map(([key, value]) => `${key}=${value}`);
    console.log(lines.join('\n'));
    const output = process.env['GITHUB_OUTPUT'];
    if (output) appendFileSync(output, `${lines.join('\n')}\n`);
    return;
  }
  if (command === 'notes') {
    const { version, channel } = flags;
    if (!version || !channel) throw new Error('notes: нужны --version и --channel');
    const template = readFileSync(flags['template'] ?? DEFAULT_TEMPLATE, 'utf8');
    process.stdout.write(renderNotes(template, { version, channel }));
    return;
  }
  throw new Error('команда: check или notes');
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    main();
  } catch (error) {
    console.error(`release-meta: ${error instanceof Error ? error.message : String(error)}`);
    process.exitCode = 1;
  }
}
