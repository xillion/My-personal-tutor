// @vitest-environment node
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { afterEach, describe, expect, it } from 'vitest';
import { FORBIDDEN_MARKERS, REQUIRED_MARKERS, findMarkers } from './check-release-bundle.mjs';

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), 'utf8');
const SCRIPT = fileURLToPath(new URL('./check-release-bundle.mjs', import.meta.url));
/** Временные каталоги сборок — внутри рабочей копии, чтобы не зависеть от прав /tmp. */
const tempDirs = [];

afterEach(() => {
  for (const dir of tempDirs.splice(0)) rmSync(dir, { recursive: true, force: true });
});

/**
 * Запускает проверку на фикстуре `files` (`имя → содержимое`).
 * @param {Record<string, string>} files
 * @param {string[]} [args]
 */
function runBundle(files, args = []) {
  const dir = mkdtempSync(join(process.cwd(), '.tmp-release-bundle-'));
  tempDirs.push(dir);
  for (const [name, text] of Object.entries(files)) writeFileSync(join(dir, name), text);
  const result = spawnSync(process.execPath, [SCRIPT, dir, ...args], { encoding: 'utf8' });
  return { status: result.status, stdout: result.stdout, stderr: result.stderr };
}

describe('findMarkers', () => {
  it('reports the /dev page markup (open only in dev and the E2E build)', () => {
    expect(findMarkers('<p aria-live="polite" data-testid="ping-output">')).toEqual([
      'ping-output',
    ]);
  });

  it('accepts the author pages markup (present in every build)', () => {
    expect(
      findMarkers('<section data-testid="showcase-buttons"><main data-testid="platform-stand">'),
    ).toEqual([]);
  });

  it('accepts release code without dev page markers', () => {
    expect(findMarkers('invoke("app_ping"); const devPageEnabled = !1;')).toEqual([]);
  });
});

// Маркер, который исчез из исходников, молча делает гейт всегда зелёным (ревью T-007).
describe('markers stay in sync with the sources they guard', () => {
  it('every forbidden marker still occurs in the guarded source file', () => {
    const source = [read('src/routes/dev/+page.svelte'), read('src/lib/ipc/client.ts')].join('\n');
    for (const marker of FORBIDDEN_MARKERS) expect(source).toContain(marker);
  });

  it('every required marker occurs in the author page sources', () => {
    const source = [
      read('src/routes/author/ui/+page.svelte'),
      read('src/lib/features/spikes/SpikesStand.svelte'),
    ].join('\n');
    for (const marker of REQUIRED_MARKERS) expect(source).toContain(marker);
  });
});

describe('check-release-bundle exit codes', () => {
  it('fails on the /dev page markup even when both author markers are present', () => {
    const result = runBundle({
      'app.js': 'const a = "showcase-buttons"; const b = "platform-stand"; b + "ping-output";',
    });
    expect(result.status).toBe(1);
    expect(result.stderr).toContain('ping-output');
  });

  it('passes with both author markers and without the /dev page markup', () => {
    const result = runBundle({
      'app.js': 'const a = "showcase-buttons"; const b = "platform-stand";',
    });
    expect(result.status).toBe(0);
    expect(result.stdout).toContain('страницы автора есть');
  });

  it('fails when the platform stand marker is missing', () => {
    const result = runBundle({ 'app.js': 'const id = "showcase-buttons";' });
    expect(result.status).toBe(1);
    expect(result.stderr).toContain(
      'check-release-bundle: в сборке нет страницы автора (маркер "platform-stand")',
    );
  });

  it('ignores an unknown --allow-spikes flag: the /dev markup stays forbidden', () => {
    const result = runBundle(
      { 'app.js': 'const a = "showcase-buttons"; const b = "platform-stand"; b + "ping-output";' },
      ['--allow-spikes'],
    );
    expect(result.status).toBe(1);
    expect(result.stderr).toContain('ping-output');
  });
});

// tauri.e2e.conf.json заменяет массив `windows` целиком (JSON Merge Patch): окно E2E должно
// совпадать с основным во всём, кроме аргументов браузера (ревью T-007).
describe('tauri.e2e.conf.json', () => {
  it('copies the main window config except additionalBrowserArgs', () => {
    const main = JSON.parse(read('src-tauri/tauri.conf.json')).app.windows;
    const e2e = JSON.parse(read('src-tauri/tauri.e2e.conf.json')).app.windows;
    expect(e2e).toHaveLength(main.length);
    const strip = ({ additionalBrowserArgs: _args, ...rest }) => rest;
    expect(e2e.map(strip)).toEqual(main.map(strip));
  });
});
