// jsdom не загружает `tokens.css` сам: читаем текст CSS с диска (как fonts.test.ts),
// заменяем `@theme { … }` на `:root { … }`, который jsdom понимает, и подключаем файл целиком.
// Затем сравниваем вычисленные `--font-reading` и шрифт `.katex` до и после
// `data-font="dyslexic"`: правило `.katex` эмулирует стили KaTeX, а tokens.css не должен
// содержать селекторов `.katex` (проверяется явно).
import { afterEach, describe, expect, it } from 'vitest';

interface NodeFs {
  readFileSync(path: string, encoding: 'utf8'): string;
}
interface NodeProcess {
  getBuiltinModule(id: 'node:fs'): NodeFs;
  cwd(): string;
}
const nodeProcess = (globalThis as unknown as { process: NodeProcess }).process;
const fs = nodeProcess.getBuiltinModule('node:fs');

// В jsdom `import.meta.url` имеет схему http://, поэтому путь берём от cwd проекта.
const tokensCss = fs.readFileSync(`${nodeProcess.cwd()}/src/lib/ui/tokens.css`, 'utf8');

function flattenTheme(css: string): string {
  return css.replace(/@theme\s*\{/, ':root {');
}

const style = document.createElement('style');
style.textContent = `.katex { font-family: KaTeX_Main, 'Times New Roman', serif; }
${flattenTheme(tokensCss)}`;
document.head.appendChild(style);

const katex = document.createElement('span');
katex.className = 'katex';
document.body.appendChild(katex);

afterEach(() => {
  document.documentElement.removeAttribute('data-font');
});

describe('reading font tokens (computed)', () => {
  it('tokens.css has no .katex selectors and the whole file is applied', () => {
    expect(tokensCss).not.toMatch(/\.katex/);
    expect(tokensCss).toMatch(/@theme\s*\{/);
    expect(flattenTheme(tokensCss)).not.toMatch(/@theme\s*\{/);
    const root = getComputedStyle(document.documentElement);
    expect(root.getPropertyValue('--color-accent-hover')).not.toBe('');
    expect(root.getPropertyValue('--focus-width').trim()).toBe('2px');
  });

  it('data-font="dyslexic" switches --font-reading but leaves .katex alone', () => {
    const root = getComputedStyle(document.documentElement);

    expect(root.getPropertyValue('--font-reading')).toContain('Andika');
    expect(getComputedStyle(katex).fontFamily).toBe('KaTeX_Main, Times New Roman, serif');

    document.documentElement.setAttribute('data-font', 'dyslexic');

    expect(getComputedStyle(document.documentElement).getPropertyValue('--font-reading')).toContain(
      'OpenDyslexic',
    );
    expect(getComputedStyle(katex).fontFamily).toBe('KaTeX_Main, Times New Roman, serif');
  });
});
