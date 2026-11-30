import { render, screen } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import Courses from './courses/+page.svelte';
import Review from './review/+page.svelte';
import Settings from './settings/+page.svelte';
import Vocab from './vocab/+page.svelte';

describe('section routes', () => {
  it.each([
    ['/courses', Courses, 'Курсы', 'Курсов пока нет'],
    ['/vocab', Vocab, 'Мои слова', 'Твой словарик пока пуст'],
    ['/review', Review, 'Повторение', 'Сейчас нечего повторять'],
    ['/settings', Settings, 'Настройки', 'Настройки скоро появятся'],
  ])('%s shows its heading and an empty state', (_path, Page, heading, empty) => {
    render(Page);
    expect(screen.getByRole('heading', { level: 1 })).toHaveTextContent(heading);
    expect(screen.getByRole('heading', { level: 2 })).toHaveTextContent(empty);
  });
});
