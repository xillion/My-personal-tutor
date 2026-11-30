import { createRawSnippet } from 'svelte';
import { render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it } from 'vitest';
import { changeLocale } from '#lib/i18n/locale.js';
import { baseLocale } from '#lib/paraglide/runtime.js';
import AppShell from './AppShell.svelte';
import { LayoutState, WIDE_QUERY } from './layout.svelte.js';

/** Управляемый `matchMedia`: `setWidth` меняет `matches` и шлёт `change`, как браузер. */
function fakeMatchMedia(width: number) {
  const listeners = new Set<() => void>();
  const queries: string[] = [];
  let current = width;
  const list = {
    get matches() {
      return current >= 900;
    },
    addEventListener: (_type: string, cb: () => void) => listeners.add(cb),
    removeEventListener: (_type: string, cb: () => void) => listeners.delete(cb),
  } as unknown as MediaQueryList;
  return {
    queries,
    listeners,
    matchMedia: (query: string) => {
      queries.push(query);
      return list;
    },
    setWidth(next: number) {
      current = next;
      for (const cb of listeners) cb();
    },
  };
}

const children = createRawSnippet(() => ({ render: () => '<p>content</p>' }));

function renderShell(pathname: string, width = 1200) {
  const media = fakeMatchMedia(width);
  const result = render(AppShell, {
    pathname,
    children,
    layoutState: new LayoutState(media.matchMedia),
  });
  return { ...result, media };
}

function nav(): HTMLElement {
  return screen.getByRole('navigation');
}

afterEach(async () => {
  await changeLocale(baseLocale, { reload: false });
  localStorage.clear();
});

describe('AppShell navigation', () => {
  it('walks nav links with Tab and Enter navigates to the focused route', async () => {
    const user = userEvent.setup();
    const { rerender } = renderShell('/courses');
    // Роутер SvelteKit в Vitest не запущен: его роль играет перехват клика по ссылке,
    // который, как клиентский роутер, отменяет загрузку и меняет текущий маршрут.
    const visited: string[] = [];
    const router = (event: MouseEvent): void => {
      const link = (event.target as Element).closest('a');
      if (!link) return;
      event.preventDefault();
      visited.push(link.getAttribute('href') ?? '');
    };
    document.addEventListener('click', router);
    try {
      const links = within(nav()).getAllByRole('link');
      expect(links.map((a) => a.getAttribute('href'))).toEqual([
        '/courses',
        '/vocab',
        '/review',
        '/settings',
      ]);
      for (const link of links) {
        await user.tab();
        expect(link).toHaveFocus();
      }

      await user.tab({ shift: true });
      await user.tab({ shift: true });
      expect(links[1]).toHaveFocus();
      await user.keyboard('{Enter}');
      expect(visited).toEqual(['/vocab']);

      await rerender({ pathname: visited[0] });
      expect(screen.getByRole('link', { name: 'Мои слова' })).toHaveAttribute(
        'aria-current',
        'page',
      );
      expect(screen.getByRole('link', { name: 'Курсы' })).not.toHaveAttribute('aria-current');
    } finally {
      document.removeEventListener('click', router);
    }
  });

  it('marks only the active item (and its nested routes) with aria-current="page"', () => {
    renderShell('/review/deck-1/');
    const current = within(nav())
      .getAllByRole('link')
      .filter((a) => a.getAttribute('aria-current') === 'page');
    expect(current.map((a) => a.textContent.trim())).toEqual(['Повторение']);
  });

  it('marks nothing on the start page', () => {
    renderShell('/');
    for (const link of within(nav()).getAllByRole('link')) {
      expect(link).not.toHaveAttribute('aria-current');
    }
  });
});

describe('AppShell layout', () => {
  it('uses the side panel at ≥ 900 px and the bottom bar below, following matchMedia', async () => {
    const { media } = renderShell('/courses', 1200);
    expect(media.queries).toEqual([WIDE_QUERY]);
    expect(nav()).toHaveAttribute('data-layout', 'side');
    // Боковая панель идёт до содержимого, нижняя — после (порядок Tab совпадает с визуальным).
    expect(nav().compareDocumentPosition(screen.getByRole('main'))).toBe(
      Node.DOCUMENT_POSITION_FOLLOWING,
    );

    media.setWidth(899);
    await Promise.resolve();
    expect(nav()).toHaveAttribute('data-layout', 'bottom');
    expect(screen.getByRole('main').compareDocumentPosition(nav())).toBe(
      Node.DOCUMENT_POSITION_FOLLOWING,
    );

    media.setWidth(900);
    await Promise.resolve();
    expect(nav()).toHaveAttribute('data-layout', 'side');
  });

  it('starts with the bottom bar in a narrow window and unsubscribes on unmount', () => {
    const { media, unmount } = renderShell('/vocab', 600);
    expect(nav()).toHaveAttribute('data-layout', 'bottom');
    expect(media.listeners.size).toBe(1);
    unmount();
    expect(media.listeners.size).toBe(0);
  });

  it('falls back to the side panel when matchMedia is unavailable (jsdom)', () => {
    render(AppShell, { pathname: '/', children, layoutState: new LayoutState(undefined) });
    expect(nav()).toHaveAttribute('data-layout', 'side');
  });
});

describe('AppShell localisation', () => {
  it('switches nav labels between ru and en', async () => {
    const ru = renderShell('/courses');
    expect(nav()).toHaveAccessibleName('Главное меню');
    expect(
      within(nav())
        .getAllByRole('link')
        .map((a) => a.textContent.trim()),
    ).toEqual(['Курсы', 'Мои слова', 'Повторение', 'Настройки']);
    ru.unmount();

    await changeLocale('en', { reload: false });
    renderShell('/courses');
    expect(nav()).toHaveAccessibleName('Main menu');
    expect(
      within(nav())
        .getAllByRole('link')
        .map((a) => a.textContent.trim()),
    ).toEqual(['Courses', 'My words', 'Review', 'Settings']);
  });
});
