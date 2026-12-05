import { render, screen } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import Courses from './courses/+page.svelte';
import Review from './review/+page.svelte';
import Settings from './settings/+page.svelte';
import Vocab from './vocab/+page.svelte';

describe('section routes', () => {
  // `/courses` — runes-компонент (T-202), остальные страницы пока legacy; общий `it.each`
  // смешал бы два типа компонентов Svelte 5.
  it('/courses shows its heading and an empty state', () => {
    render(Courses);
    expect(screen.getByRole('heading', { level: 1 })).toHaveTextContent('Курсы');
    expect(screen.getByRole('heading', { level: 2 })).toHaveTextContent('Курсов пока нет');
  });

  it.each([
    ['/vocab', Vocab, 'Мои слова', 'Твой словарик пока пуст'],
    ['/review', Review, 'Повторение', 'Сейчас нечего повторять'],
  ])('%s shows its heading and an empty state', (_path, Page, heading, empty) => {
    render(Page);
    expect(screen.getByRole('heading', { level: 1 })).toHaveTextContent(heading);
    expect(screen.getByRole('heading', { level: 2 })).toHaveTextContent(empty);
  });

  it('/settings shows its heading and hides the empty state behind the parent gate', () => {
    render(Settings);
    expect(screen.getByRole('heading', { level: 1 })).toHaveTextContent('Настройки');
    expect(
      screen.getByRole('heading', { level: 2, name: 'Только для взрослых' }),
    ).toBeInTheDocument();
    // Режим автора — вне родительского шлюза: выключать его можно без шлюза (ADR-30).
    expect(screen.getByRole('heading', { level: 2, name: 'Режим автора' })).toBeInTheDocument();
    expect(screen.queryByText('Настройки скоро появятся')).not.toBeInTheDocument();
  });
});
