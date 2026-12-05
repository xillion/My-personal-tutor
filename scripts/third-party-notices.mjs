#!/usr/bin/env node
// THIRD_PARTY_NOTICES.txt предварительного релиза (ADR-26, GPL-3.0 §4–6): лицензия приложения,
// ссылка на исходники тега, пакеты Ubuntu внутри AppImage (точные версии и ссылки на исходники),
// Rust-крейты (вывод cargo-about), npm prod-пакеты (тексты лицензий из node_modules), шрифты.
//
// Использование:
//   node scripts/third-party-notices.mjs --tag vX --repo owner/name --rust rust.txt
//     --npm npm-licenses.json --packages appimage-packages.tsv [--copyrights copyright.txt]
//     > THIRD_PARTY_NOTICES.txt
// `appimage-packages.tsv` — строки `пакет<TAB>версия<TAB>исходный пакет<TAB>версия исходника`.
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const RULE = '='.repeat(80);
// Обязательная атрибуция faad2 (Debian copyright, ADR-24, T-004.6) — дословно.
export const FAAD2_ATTRIBUTION = 'Code from FAAD2 is copyright (c) Nero AG, www.nero.com';
const FONTS = [
  ['Andika', 'static/fonts/andika/OFL.txt'],
  ['OpenDyslexic', 'static/fonts/opendyslexic/OFL.txt'],
];
const LICENSE_FILE = /^(licen[cs]e|copying|notice)(\.(md|txt|markdown))?$/i;

/**
 * @param {string} tsv
 * @returns {{ name: string, version: string, source: string, sourceVersion: string }[]}
 */
export function parsePackages(tsv) {
  return tsv
    .split(/\r?\n/)
    .filter((line) => line.trim() !== '')
    .map((line) => {
      const [name = '', version = '', source, sourceVersion] = line.split('\t');
      return { name, version, source: source || name, sourceVersion: sourceVersion || version };
    });
}

/** Страница исходного пакета Ubuntu с точной версией (Launchpad хранит все опубликованные). */
export function launchpadUrl(source, version) {
  return `https://launchpad.net/ubuntu/+source/${source}/${version}`;
}

/** Имя архива исходников пакетов Ubuntu из AppImage (ассет релиза, job `sources`). */
export function sourcesArchiveName(version) {
  return `MyPersonalTutor-${version}-linux-appimage-sources.tar`;
}

/**
 * @param {{ name: string, version: string, source: string, sourceVersion: string }[]} packages
 * @param {string} appVersion версия приложения (имя архива исходников)
 * @returns {string}
 */
export function packagesSection(packages, appVersion) {
  const lines = [
    'Пакеты Ubuntu 24.04 внутри AppImage (библиотеки WebKitGTK, GTK, GStreamer и плагины,',
    'AAC — faad/FAAD2, без FFmpeg). Лицензии — в /usr/share/doc/<пакет>/copyright каждого пакета',
    'и на странице исходника. Исходный код точных версий всех этих пакетов лежит рядом с',
    `установщиками в архиве ${sourcesArchiveName(appVersion)};`,
    'он же доступен в архиве Ubuntu по ссылке:',
    '',
  ];
  for (const p of packages) {
    lines.push(`  ${p.name} ${p.version} — ${launchpadUrl(p.source, p.sourceVersion)}`);
  }
  lines.push(
    '',
    'Декодер AAC в AppImage — плагин faad (libgstfaad.so) из gstreamer1.0-plugins-bad на основе FAAD2.',
    FAAD2_ATTRIBUTION,
  );
  return lines.join('\n');
}

/**
 * @param {Record<string, { name: string, versions: string[], paths: string[], license: string }[]>} npm
 * @param {(dir: string) => string | null} readLicense
 * @returns {string}
 */
export function npmSection(npm, readLicense) {
  const out = [];
  const packages = Object.values(npm)
    .flat()
    .sort((a, b) => a.name.localeCompare(b.name));
  for (const pkg of packages) {
    const text = pkg.paths.map(readLicense).find((t) => t !== null) ?? null;
    out.push(RULE, `${pkg.name} ${pkg.versions.join(', ')} (${pkg.license})`, '-'.repeat(80));
    out.push(text ?? `Текст лицензии в пакете не найден; лицензия: ${pkg.license}.`);
  }
  return out.join('\n');
}

/** @param {string} dir @returns {string | null} */
function readLicenseFile(dir) {
  try {
    const file = readdirSync(dir).find((name) => LICENSE_FILE.test(name));
    return file ? readFileSync(join(dir, file), 'utf8').trim() : null;
  } catch {
    return null;
  }
}

function main() {
  /** @type {Record<string, string>} */
  const flags = {};
  const argv = process.argv.slice(2);
  for (let i = 0; i < argv.length; i += 2)
    flags[(argv[i] ?? '').replace(/^--/, '')] = argv[i + 1] ?? '';
  const { tag, repo, rust, npm, packages } = flags;
  if (!tag || !repo || !rust || !npm || !packages) {
    throw new Error('нужны --tag --repo --rust --npm --packages');
  }
  const parts = [
    `My Personal Tutor ${tag.replace(/^v/, '')} — сведения о лицензиях`,
    '',
    'Приложение распространяется под GNU GPL версии 3 или более поздней (GPL-3.0-or-later),',
    'полный текст — файл LICENSE в исходниках. Исходный код этой версии:',
    `  https://github.com/${repo}/tree/${tag}`,
    `  https://github.com/${repo}/archive/refs/tags/${tag}.tar.gz`,
    'Сторонние компоненты сохраняют свои лицензии; их тексты и источники перечислены ниже.',
    '',
    RULE,
    'ЧАСТЬ 1. Системные библиотеки в AppImage (Linux)',
    RULE,
    packagesSection(parsePackages(readFileSync(packages, 'utf8')), tag.replace(/^v/, '')),
    '',
    // Файлы /usr/share/doc/<пакет>/copyright этих пакетов с раннера сборки (необязательно).
    ...(flags['copyrights'] ? [readFileSync(flags['copyrights'], 'utf8').trim(), ''] : []),
    RULE,
    'ЧАСТЬ 2. Rust-крейты (все установщики)',
    RULE,
    readFileSync(rust, 'utf8').trim(),
    '',
    RULE,
    'ЧАСТЬ 3. npm-пакеты интерфейса (все установщики)',
    RULE,
    npmSection(JSON.parse(readFileSync(npm, 'utf8')), readLicenseFile),
    '',
    RULE,
    'ЧАСТЬ 4. Шрифты (SIL Open Font License 1.1)',
    RULE,
    ...FONTS.flatMap(([name, path]) => [`${name}:`, readFileSync(path, 'utf8').trim(), '']),
  ];
  process.stdout.write(`${parts.join('\n')}\n`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    main();
  } catch (error) {
    console.error(`third-party-notices: ${error instanceof Error ? error.message : String(error)}`);
    process.exitCode = 1;
  }
}
