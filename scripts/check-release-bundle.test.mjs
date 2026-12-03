// @vitest-environment node
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { FORBIDDEN_MARKERS, REQUIRED_SPIKES_MARKER, findMarkers } from './check-release-bundle.mjs';

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), 'utf8');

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

  it('reports the /dev/ui showcase markup (open only in the E2E build)', () => {
    expect(findMarkers('<section data-testid="dev-ui-buttons">')).toEqual(['dev-ui-buttons']);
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
describe('FORBIDDEN_MARKERS stay in sync with the sources they guard', () => {
  it('every marker still occurs in the guarded source files', () => {
    const sources = [
      read('src/routes/dev/+page.svelte'),
      read('src/routes/dev/ui/+page.svelte'),
      read('src/routes/dev/spikes/+page.svelte'),
      read('src/lib/ipc/bindings.spikes.ts'),
    ].join('\n');
    for (const marker of FORBIDDEN_MARKERS) expect(sources).toContain(marker);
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
