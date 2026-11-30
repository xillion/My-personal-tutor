// @vitest-environment node
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { cargoWorkspaceVersion, channelOf, renderNotes, resolveMeta } from './release-meta.mjs';

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), 'utf8');

describe('cargoWorkspaceVersion', () => {
  it('reads the version from [workspace.package] only', () => {
    const toml = '[package]\nversion = "9.9.9"\n\n[workspace.package]\nversion = "0.1.0-alpha.1"\n';
    expect(cargoWorkspaceVersion(toml)).toBe('0.1.0-alpha.1');
  });

  it('rejects a manifest without a workspace version', () => {
    expect(() => cargoWorkspaceVersion('[package]\nversion = "1.0.0"\n')).toThrow();
  });
});

describe('channelOf', () => {
  it('derives alpha and beta from the pre-release identifier', () => {
    expect(channelOf('0.1.0-alpha.1')).toBe('alpha');
    expect(channelOf('0.1.0-beta.12')).toBe('beta');
  });

  it('rejects releases and other pre-release forms', () => {
    expect(channelOf('0.1.0')).toBeNull();
    expect(channelOf('0.1.0-rc.1')).toBeNull();
    expect(channelOf('0.1.0-alpha')).toBeNull();
    expect(channelOf('0.1.0-alpha.1+build')).toBeNull();
  });
});

describe('resolveMeta', () => {
  const same = { cargo: '0.1.0-alpha.1', npm: '0.1.0-alpha.1' };

  it('publishes a tag that matches the version', () => {
    expect(resolveMeta({ ...same, tag: 'v0.1.0-alpha.1' })).toEqual({
      version: '0.1.0-alpha.1',
      channel: 'alpha',
      tag: 'v0.1.0-alpha.1',
      publish: true,
    });
  });

  it('fails fast when the tag and the version differ', () => {
    expect(() => resolveMeta({ ...same, tag: 'v0.1.0-alpha.2' })).toThrow(/не совпадает/);
    expect(() => resolveMeta({ ...same, tag: '0.1.0-alpha.1' })).toThrow(/не совпадает/);
  });

  it('refuses to tag a non-prerelease version', () => {
    expect(() => resolveMeta({ cargo: '0.1.0', npm: '0.1.0', tag: 'v0.1.0' })).toThrow(
      /pre-release/,
    );
  });

  it('fails when Cargo.toml and package.json disagree', () => {
    expect(() => resolveMeta({ cargo: '0.1.0-alpha.1', npm: '0.0.0' })).toThrow(/расходятся/);
  });

  it('never publishes a dry run and lets it pick the channel', () => {
    expect(resolveMeta({ ...same })).toMatchObject({ channel: 'alpha', publish: false, tag: '' });
    expect(resolveMeta({ ...same, channel: 'beta' })).toMatchObject({
      channel: 'beta',
      publish: false,
    });
    expect(() => resolveMeta({ ...same, channel: 'gamma' })).toThrow(/канал/);
    expect(() => resolveMeta({ ...same, tag: 'v0.1.0-alpha.1', channel: 'beta' })).toThrow();
  });
});

describe('renderNotes', () => {
  const template =
    '<!-- header -->\n\n# {{version}}\n<!-- alpha -->\nA\n<!-- /alpha -->\n<!-- beta -->\nB\n<!-- /beta -->\nend\n';

  it('keeps only the blocks of its channel', () => {
    expect(renderNotes(template, { version: '0.1.0-alpha.1', channel: 'alpha' })).toBe(
      '# 0.1.0-alpha.1\nA\nend\n',
    );
    expect(renderNotes(template, { version: '0.1.0-beta.1', channel: 'beta' })).toBe(
      '# 0.1.0-beta.1\nB\nend\n',
    );
  });

  it('rejects unknown placeholders', () => {
    expect(() => renderNotes('{{owner}}', { version: '1', channel: 'alpha' })).toThrow();
  });

  it('renders the repository template for both channels', () => {
    const real = read('.github/prerelease-notes.md');
    for (const channel of ['alpha', 'beta']) {
      const notes = renderNotes(real, { version: `0.1.0-${channel}.1`, channel });
      expect(notes).toContain(`0.1.0-${channel}.1`);
      expect(notes).not.toMatch(/\{\{|<!--/);
    }
  });
});

// tauri.alpha.conf.json заменяет массив `depends` целиком (JSON Merge Patch): зависимости .deb
// alpha-сборки = зависимости dist-сборки + libspeechd (крейт `tts` за feature `spikes`).
describe('tauri.alpha.conf.json', () => {
  it('keeps every .deb dependency of the dist overlay', () => {
    const deps = (path) => JSON.parse(read(path)).bundle.linux.deb.depends;
    const dist = deps('src-tauri/tauri.dist.conf.json');
    expect(deps('src-tauri/tauri.alpha.conf.json')).toEqual([...dist, 'libspeechd2']);
  });
});
