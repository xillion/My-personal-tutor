// @vitest-environment node
import { describe, expect, it } from 'vitest';
import {
  launchpadUrl,
  npmSection,
  packagesSection,
  parsePackages,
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
    );
    expect(text).toContain(
      'gstreamer1.0-libav 1.24.1-1build1 — https://launchpad.net/ubuntu/+source/gst-libav1.0/1.24.1-1build1',
    );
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
