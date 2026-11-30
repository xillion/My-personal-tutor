import { createRawSnippet, flushSync, type Snippet } from 'svelte';
import { render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import Button from './Button.svelte';
import Dialog from './Dialog.svelte';
import IconButton from './IconButton.svelte';
import Popover from './Popover.svelte';
import ProgressBar from './ProgressBar.svelte';
import Sheet from './Sheet.svelte';
import Toast from './Toast.svelte';
import { motion } from './motion.svelte.js';

function textSnippet(text: string): Snippet {
  return createRawSnippet(() => ({ render: () => `<span>${text}</span>` }));
}

function triggerSnippet(label: string): Snippet<[{ props: Record<string, unknown> }]> {
  return createRawSnippet<[{ props: Record<string, unknown> }]>(() => ({
    render: () => `<button type="button">${label}</button>`,
  }));
}

const ANIMATION_CLASS = /\b(transition|animate|duration)-?|\bui-fade-in\b/;

function animatedElements(root: ParentNode): Element[] {
  return Array.from(root.querySelectorAll('*')).filter((el) =>
    ANIMATION_CLASS.test(el.getAttribute('class') ?? ''),
  );
}

afterEach(() => {
  motion.set('system');
});

describe('motion state', () => {
  it('set("reduced") sets the attribute and reduced=true', () => {
    motion.set('reduced');
    expect(document.documentElement.getAttribute('data-motion')).toBe('reduced');
    expect(motion.reduced).toBe(true);
  });

  it('set("system") removes the attribute and reduced=false when OS is not reduced', () => {
    motion.set('reduced');
    motion.set('system');
    expect(document.documentElement.hasAttribute('data-motion')).toBe(false);
    expect(motion.reduced).toBe(false);
  });

  it('exposes only `reduced` and `set()` publicly', () => {
    expect(Object.keys(motion)).toEqual([]);
  });
});

describe('motion applied to rendered components', () => {
  it('Button, IconButton, ProgressBar and Toast toggle classes without re-rendering', () => {
    motion.set('full');
    const button = render(Button, { children: textSnippet('x') });
    const icon = render(IconButton, { label: 'Поиск', icon: textSnippet('?') });
    const progress = render(ProgressBar, { value: 50, label: 'Урок' });
    const toast = render(Toast, { message: 'x', onclose: () => undefined });
    const containers = [button, icon, progress, toast].map((r) => r.container);

    const buttonEl = screen.getByRole('button', { name: 'x' });
    const iconEl = screen.getByRole('button', { name: 'Поиск' });
    expect(buttonEl.className).toMatch(ANIMATION_CLASS);
    expect(iconEl.className).toMatch(ANIMATION_CLASS);
    expect(toast.container.querySelector('.ui-fade-in')).not.toBeNull();

    motion.set('reduced');
    flushSync();
    for (const c of containers) expect(animatedElements(c)).toEqual([]);
    // Те же DOM-узлы: классы сменились на месте, а не после перерендера.
    expect(screen.getByRole('button', { name: 'x' })).toBe(buttonEl);
    expect(screen.getByRole('button', { name: 'Поиск' })).toBe(iconEl);

    motion.set('full');
    flushSync();
    expect(buttonEl.className).toMatch(ANIMATION_CLASS);
    expect(iconEl.className).toMatch(ANIMATION_CLASS);
    expect(toast.container.querySelector('.ui-fade-in')).not.toBeNull();
  });

  const overlays: Record<string, () => void> = {
    Dialog: () => render(Dialog, { title: 'Заголовок', open: true, children: textSnippet('Тело') }),
    Sheet: () => render(Sheet, { title: 'Шторка', open: true, children: textSnippet('Тело') }),
    Popover: () =>
      render(Popover, {
        label: 'Подсказка',
        open: true,
        trigger: triggerSnippet('Открыть'),
        children: textSnippet('Тело'),
      }),
  };

  it.each(Object.keys(overlays))(
    'open %s drops and restores fade classes reactively',
    async (name) => {
      motion.set('full');
      overlays[name]?.();

      const body = await screen.findByText('Тело');
      expect(animatedElements(document.body).length).toBeGreaterThan(0);

      motion.set('reduced');
      flushSync();
      expect(animatedElements(document.body)).toEqual([]);
      expect(screen.getByText('Тело')).toBe(body);

      motion.set('full');
      flushSync();
      expect(animatedElements(document.body).length).toBeGreaterThan(0);
      expect(body.isConnected).toBe(true);
    },
  );
});
