// jsdom не загружает `tokens.css` сам: читаем текст CSS с диска (как fonts.test.ts) и
// превращаем блок `@theme { … }` в `:root { … }`, который jsdom понимает, а затем сравниваем
// вычисленные значения `--font-reading` и шрифта `.katex` до и после `data-font="dyslexic"`.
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
  const block = /@theme\s*\{([\s\S]*?)\}/.exec(css)?.[1] ?? '';
  return `:root {${block}}`;
}

function dyslexicRule(css: string): string {
  return /:root\[data-font=['"]dyslexic['"]\]\s*\{[^}]*\}/.exec(css)?.[0] ?? '';
}

const style = document.createElement('style');
style.textContent = `${flattenTheme(tokensCss)}\n${dyslexicRule(tokensCss)}
.katex { font-family: KaTeX_Main, 'Times New Roman', serif; }`;
document.head.appendChild(style);

const katex = document.createElement('span');
katex.className = 'katex';
document.body.appendChild(katex);

afterEach(() => {
  document.documentElement.removeAttribute('data-font');
});

describe('reading font tokens (computed)', () => {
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
