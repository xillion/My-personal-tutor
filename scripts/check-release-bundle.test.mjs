// @vitest-environment node
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { afterEach, describe, expect, it } from 'vitest';
import {
  FORBIDDEN_MARKERS,
  REQUIRED_MARKERS,
  REQUIRED_SPIKES_MARKER,
  findMarkers,
} from './check-release-bundle.mjs';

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
  it('reports spike command names and the stand component', () => {
    expect(findMarkers('invoke("spike_tts_speak")')).toEqual(['spike_']);
    expect(findMarkers('import("./SpikesStand.js")')).toEqual(['SpikesStand']);
  });

  it('reports the /dev page markup (open only in the E2E build)', () => {
    expect(findMarkers('<p aria-live="polite" data-testid="ping-output">')).toEqual([
      'ping-output',
    ]);
  });

  it('accepts the author showcase markup (present in every build)', () => {
    expect(findMarkers('<section data-testid="showcase-buttons">')).toEqual([]);
  });

  it('accepts release code without stand markers', () => {
    expect(findMarkers('invoke("app_ping"); const spikesPageEnabled = !1;')).toEqual([]);
  });
});

// alpha-сборка (ADR-26): стенд разрешён, страница /dev — нет.
describe('findMarkers with allowSpikes', () => {
  it('accepts the spikes stand', () => {
    expect(findMarkers('invoke("spike_tts_speak"); SpikesStand', { allowSpikes: true })).toEqual(
      [],
    );
  });

  it('still reports the /dev page markup', () => {
    expect(findMarkers('data-testid="ping-output"', { allowSpikes: true })).toEqual([
      'ping-output',
    ]);
  });

  it('requires a marker that the stand bindings actually contain', () => {
    expect(read('src/lib/ipc/bindings.spikes.ts')).toContain(REQUIRED_SPIKES_MARKER);
  });
});

// Маркер, который исчез из исходников, молча делает гейт всегда зелёным (ревью T-007).
describe('markers stay in sync with the sources they guard', () => {
  it('every forbidden marker still occurs in the guarded source files', () => {
    const sources = [
      read('src/routes/dev/+page.svelte'),
      read('src/routes/dev/spikes/+page.svelte'),
      read('src/lib/ipc/bindings.spikes.ts'),
    ].join('\n');
    for (const marker of FORBIDDEN_MARKERS) expect(sources).toContain(marker);
  });

  it('every required marker occurs in the author showcase source', () => {
    const source = read('src/routes/author/ui/+page.svelte');
    for (const marker of REQUIRED_MARKERS) expect(source).toContain(marker);
  });
});

describe('check-release-bundle exit codes', () => {
  it('fails when the showcase marker is missing', () => {
    const result = runBundle({ 'app.js': 'console.log("no showcase here")' });
    expect(result.status).toBe(1);
    expect(result.stderr).toContain(
      'check-release-bundle: в сборке нет витрины /author/ui (маркер "showcase-buttons")',
    );
  });

  it('passes with the showcase and without the /dev page markup', () => {
    const result = runBundle({ 'app.js': 'const id = "showcase-buttons";' });
    expect(result.status).toBe(0);
    expect(result.stdout).toContain('витрина /author/ui есть');
  });

  it('still fails on the /dev page markup', () => {
    const result = runBundle({
      'app.js': 'const id = "showcase-buttons"; const ping = "ping-output";',
    });
    expect(result.status).toBe(1);
    expect(result.stderr).toContain('ping-output');
  });

  it('requires the showcase in the --allow-spikes build too', () => {
    const result = runBundle({ 'app.js': 'invoke("spike_tts_speak");' }, ['--allow-spikes']);
    expect(result.status).toBe(1);
    expect(result.stderr).toContain(
      'check-release-bundle: в сборке нет витрины /author/ui (маркер "showcase-buttons")',
    );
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
