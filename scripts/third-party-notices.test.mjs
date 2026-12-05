// @vitest-environment node
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import {
  FAAD2_ATTRIBUTION,
  launchpadUrl,
  npmSection,
  packagesSection,
  parsePackages,
  sourcesArchiveName,
} from './third-party-notices.mjs';

describe('parsePackages', () => {
  it('falls back to the binary package when dpkg has no source fields', () => {
    expect(parsePackages('libfoo1\t1.0-1\t\t\nlibav\t7:6.1-3\tffmpeg\t7:6.1-3\n')).toEqual([
      { name: 'libfoo1', version: '1.0-1', source: 'libfoo1', sourceVersion: '1.0-1' },
      { name: 'libav', version: '7:6.1-3', source: 'ffmpeg', sourceVersion: '7:6.1-3' },
    ]);
  });
});

describe('packagesSection', () => {
  it('links every package to the exact source version on Launchpad', () => {
    const text = packagesSection(
      parsePackages('gstreamer1.0-libav\t1.24.1-1build1\tgst-libav1.0\t1.24.1-1build1\n'),
      '0.1.0-alpha.1',
    );
    expect(text).toContain('MyPersonalTutor-0.1.0-alpha.1-linux-appimage-sources.tar');
    expect(text).toContain(
      'gstreamer1.0-libav 1.24.1-1build1 — https://launchpad.net/ubuntu/+source/gst-libav1.0/1.24.1-1build1',
    );
    // ADR-24, T-004.6: обязательная атрибуция FAAD2 в уведомлениях AppImage.
    expect(text).toContain('faad (libgstfaad.so)');
    expect(text).toContain(FAAD2_ATTRIBUTION);
    expect(launchpadUrl('ffmpeg', '7:6.1.1-3ubuntu5')).toBe(
      'https://launchpad.net/ubuntu/+source/ffmpeg/7:6.1.1-3ubuntu5',
    );
  });
});

describe('npmSection', () => {
  it('includes the license text or says that it is missing', () => {
    const npm = {
      MIT: [
        { name: 'b', versions: ['2.0.0'], paths: ['/b'], license: 'MIT' },
        { name: 'a', versions: ['1.0.0'], paths: ['/a'], license: 'MIT' },
      ],
    };
    const text = npmSection(npm, (dir) => (dir === '/a' ? 'MIT text' : null));
    expect(text.indexOf('a 1.0.0')).toBeLessThan(text.indexOf('b 2.0.0'));
    expect(text).toContain('MIT text');
    expect(text).toContain('Текст лицензии в пакете не найден; лицензия: MIT.');
  });
});

// AppImage с белым списком GStreamer (ADR-24, T-004.6): витрина перед сборкой и проверки состава.
describe('prerelease.yml GStreamer', () => {
  const workflow = readFileSync(
    new URL('../.github/workflows/prerelease.yml', import.meta.url),
    'utf8',
  );

  it('stages the whitelist into GITHUB_ENV before the Tauri build', () => {
    expect(workflow).toContain('scripts/stage-gst-plugins.sh "$RUNNER_TEMP/gst" >> "$GITHUB_ENV"');
    expect(workflow).toContain('gstreamer1.0-plugins-bad');
    expect(workflow).toContain('gstreamer1.0-alsa');
  });

  it('checks required and forbidden plugins and the AppImage size', () => {
    for (const plugin of ['libgstfaad.so', 'libgstisomp4.so', 'libgstaudiofx.so']) {
      expect(workflow).toContain(plugin);
    }
    for (const pattern of ['libgstlibav.so', 'libgstfdkaac.so', 'libx264*', 'libx265*']) {
      expect(workflow).toContain(pattern);
    }
    expect(workflow).toContain('::error::AppImage is $size_mb MB (> 120 MB)');
  });
});

// Конвейер prerelease.yml (T-409.1): атрибуция библиотек AppImage и архив исходников GPL/LGPL.
describe('prerelease.yml licenses', () => {
  const workflow = readFileSync(
    new URL('../.github/workflows/prerelease.yml', import.meta.url),
    'utf8',
  );

  it('attributes AppImage libraries only to system library paths, never /opt', () => {
    expect(workflow).toContain(`grep -E ': /(usr/)?lib(32|64|x32)?/'`);
    expect(workflow).toMatch(/grep -E '\^\(google-chrome\|microsoft-edge\)'/);
  });

  it('downloads exact source versions into a release artifact', () => {
    expect(workflow).toContain('Types: deb deb-src');
    expect(workflow).toContain('apt-get source --download-only');
    expect(workflow).toContain('"dist/$name.tar"');
    expect(workflow).toContain(`name="${sourcesArchiveName('$VERSION').replace(/\.tar$/, '')}"`);
    // Публикация берёт артефакты `prerelease-<канал>-*`: архив попадает в ассеты и SHA256SUMS.
    expect(workflow).toContain('name: prerelease-${{ needs.meta.outputs.channel }}-sources');
    expect(workflow).toContain('needs: [meta, build, notices, sources]');
  });

  it('release notes name the sources archive', () => {
    const notes = readFileSync(new URL('../.github/prerelease-notes.md', import.meta.url), 'utf8');
    expect(notes).toContain(sourcesArchiveName('{{version}}'));
    expect(notes).not.toMatch(/три года|трёх лет/);
  });
});
