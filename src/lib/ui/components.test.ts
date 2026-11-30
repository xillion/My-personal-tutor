import { createRawSnippet, type Snippet } from 'svelte';
import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import Button from './Button.svelte';
import Card from './Card.svelte';
import EmptyState from './EmptyState.svelte';
import IconButton from './IconButton.svelte';
import ProgressBar from './ProgressBar.svelte';
import Toast from './Toast.svelte';

/** Программный сниппет с текстом (Svelte 5: только `createRawSnippet`, а не сырые функции). */
function textSnippet(text: string): Snippet {
  return createRawSnippet(() => ({ render: () => `<span>${text}</span>` }));
}

describe('Button', () => {
  it('renders a native button with children', () => {
    render(Button, { children: textSnippet('Сохранить') });
    const button = screen.getByRole('button', { name: 'Сохранить' });
    expect(button).toBeInstanceOf(HTMLButtonElement);
    expect(button).toHaveAttribute('type', 'button');
  });

  it('activates onclick with Enter and Space, but not when disabled', async () => {
    const user = userEvent.setup();
    const onclick = vi.fn();
    render(Button, { children: textSnippet('Сохранить'), onclick });

    const button = screen.getByRole('button', { name: 'Сохранить' });
    await user.tab();
    expect(button).toHaveFocus();

    await user.keyboard('{Enter}');
    expect(onclick).toHaveBeenCalledTimes(1);
    await user.keyboard(' ');
    expect(onclick).toHaveBeenCalledTimes(2);
  });

  it('does not fire onclick when disabled', async () => {
    const user = userEvent.setup();
    const onclick = vi.fn();
    render(Button, { children: textSnippet('Сохранить'), disabled: true, onclick });

    const button = screen.getByRole('button', { name: 'Сохранить' });
    expect(button).toBeDisabled();
    await user.click(button);
    expect(onclick).not.toHaveBeenCalled();
  });
});

describe('IconButton', () => {
  it('renders a square button with aria-label and title', () => {
    render(IconButton, { label: 'Поиск', icon: textSnippet('★') });
    const button = screen.getByRole('button', { name: 'Поиск' });
    expect(button).toHaveAttribute('title', 'Поиск');
  });

  it('activates onclick with Enter and Space', async () => {
    const user = userEvent.setup();
    const onclick = vi.fn();
    render(IconButton, { label: 'Поиск', icon: textSnippet('★'), onclick });

    const button = screen.getByRole('button', { name: 'Поиск' });
    await user.tab();
    expect(button).toHaveFocus();
    await user.keyboard('{Enter}');
    await user.keyboard(' ');
    expect(onclick).toHaveBeenCalledTimes(2);
  });

  it('does not fire onclick when disabled', async () => {
    const user = userEvent.setup();
    const onclick = vi.fn();
    render(IconButton, { label: 'Поиск', icon: textSnippet('★'), disabled: true, onclick });

    const button = screen.getByRole('button', { name: 'Поиск' });
    expect(button).toBeDisabled();
    await user.click(button);
    expect(onclick).not.toHaveBeenCalled();
  });
});

describe('Card', () => {
  it('links the title to the section via aria-labelledby', () => {
    render(Card, { title: 'Заголовок', children: textSnippet('Содержимое') });
    const section = screen.getByRole('region');
    const heading = screen.getByRole('heading', { level: 2, name: 'Заголовок' });
    expect(section).toHaveAttribute('aria-labelledby', heading.id);
    expect(section).toHaveTextContent('Содержимое');
  });
});

describe('ProgressBar', () => {
  it('exposes role, aria attributes and the label', () => {
    render(ProgressBar, { value: 42, label: 'Урок' });
    const bar = screen.getByRole('progressbar', { name: 'Урок' });
    expect(bar).toHaveAttribute('aria-valuemin', '0');
    expect(bar).toHaveAttribute('aria-valuemax', '100');
    expect(bar).toHaveAttribute('aria-valuenow', '42');
  });

  it('clamps aria-valuenow into [0, max]', async () => {
    const { rerender } = render(ProgressBar, { value: -5, label: 'Урок' });
    expect(screen.getByRole('progressbar')).toHaveAttribute('aria-valuenow', '0');

    await rerender({ value: 150 });
    expect(screen.getByRole('progressbar')).toHaveAttribute('aria-valuenow', '100');

    await rerender({ value: Number.NaN });
    expect(screen.getByRole('progressbar')).toHaveAttribute('aria-valuenow', '0');
  });
});

describe('EmptyState', () => {
  it('renders title and optional description', () => {
    render(EmptyState, { title: 'Пока пусто', description: 'Добавь урок' });
    expect(screen.getByRole('heading', { name: 'Пока пусто' })).toBeInTheDocument();
    expect(screen.getByText('Добавь урок')).toBeInTheDocument();
  });
});

describe('Toast', () => {
  it('renders an info toast with role status', () => {
    render(Toast, { message: 'Сохранено' });
    expect(screen.getByRole('status')).toHaveTextContent('Сохранено');
  });

  it('renders an error toast with role alert', () => {
    render(Toast, { message: 'Ошибка', kind: 'error' });
    expect(screen.getByRole('alert')).toHaveTextContent('Ошибка');
  });
});
