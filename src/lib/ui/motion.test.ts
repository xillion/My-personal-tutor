import { createRawSnippet, type Snippet } from 'svelte';
import { render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import Button from './Button.svelte';
import ProgressBar from './ProgressBar.svelte';
import Toast from './Toast.svelte';
import { motion } from './motion.svelte.js';

function textSnippet(text: string): Snippet {
  return createRawSnippet(() => ({ render: () => `<span>${text}</span>` }));
}

const ANIMATION_CLASS = /\b(transition|animate|duration)-?/;

function assertNoAnimationClasses(container: HTMLElement): void {
  for (const el of [container, ...Array.from(container.querySelectorAll('*'))]) {
    expect(el.className, `<${el.tagName.toLowerCase()}>`).not.toMatch(ANIMATION_CLASS);
  }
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
});

describe('motion applied to components', () => {
  it('strips animation classes when reduced and restores them when full', () => {
    motion.set('reduced');
    const button = render(Button, { children: textSnippet('x') });
    const progress = render(ProgressBar, { value: 50, label: 'Урок' });
    const toast = render(Toast, { message: 'x', onclose: () => undefined });

    assertNoAnimationClasses(button.container);
    assertNoAnimationClasses(progress.container);
    assertNoAnimationClasses(toast.container);
    expect(toast.container.querySelector('.ui-fade-in')).toBeNull();

    motion.set('full');
    render(Button, { children: textSnippet('y') });
    expect(screen.getByRole('button', { name: 'y' }).className).toMatch(ANIMATION_CLASS);
  });

  it('applies the fade class to a toast when animations are full', () => {
    motion.set('full');
    const toast = render(Toast, { message: 'x', onclose: () => undefined });
    expect(toast.container.querySelector('.ui-fade-in')).not.toBeNull();
  });
});
