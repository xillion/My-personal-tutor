import { clearMocks } from '@tauri-apps/api/mocks';
import { createRawSnippet } from 'svelte';
import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it } from 'vitest';
import { changeLocale } from '#lib/i18n/locale.js';
import { baseLocale } from '#lib/paraglide/runtime.js';
import { mockProfileBackend, profile } from '../../../test/profile-backend.js';
import { LayoutState } from '../shell/layout.svelte.js';
import SessionGate from './SessionGate.svelte';
import { LAST_PROFILE_KEY, SESSION_SCOPE, SessionState } from './session.svelte.js';

const children = createRawSnippet(() => ({ render: () => '<p>page content</p>' }));

/** `matchMedia` с фиксированной шириной окна (без событий `change`). */
function layoutFor(width: number): LayoutState {
  const list = {
    matches: width >= 900,
    addEventListener: () => undefined,
    removeEventListener: () => undefined,
  } as unknown as MediaQueryList;
  return new LayoutState(() => list);
}

function renderGate(width = 1200) {
  const session = new SessionState();
  render(SessionGate, { session, pathname: '/courses', children, layoutState: layoutFor(width) });
  return session;
}

afterEach(async () => {
  clearMocks();
  document.documentElement.removeAttribute('data-ui-level');
  await changeLocale(baseLocale, { reload: false });
  localStorage.clear();
});

describe('SessionGate', () => {
  it('shows the profile picker instead of the shell until a profile is chosen', async () => {
    mockProfileBackend({ profiles: [profile('a', 'Аня')] });
    const user = userEvent.setup();
    renderGate();

    await screen.findAllByTestId('profile-option');
    expect(screen.queryByTestId('app-shell')).not.toBeInTheDocument();
    expect(screen.queryByText('page content')).not.toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Аня' }));
    expect(screen.getByTestId('app-shell')).toBeInTheDocument();
    expect(screen.getByText('page content')).toBeInTheDocument();
  });

  it('switches profile from the nav and preselects the one just left', async () => {
    mockProfileBackend({ profiles: [profile('a', 'Аня'), profile('b', 'Боря', 'owl')] });
    const user = userEvent.setup();
    const session = renderGate();

    await user.click(await screen.findByRole('button', { name: 'Боря' }));
    const nav = screen.getByRole('navigation');
    const switcher = within(nav).getByRole('button', { name: 'Сменить профиль, сейчас: Боря' });
    expect(switcher.querySelector('[data-avatar="owl"]')).not.toBeNull();

    await user.click(switcher);
    expect(session.active).toBeNull();
    expect(screen.queryByTestId('app-shell')).not.toBeInTheDocument();
    await waitFor(() => {
      expect(screen.getByRole('button', { name: 'Боря' })).toHaveAttribute(
        'data-preselected',
        'true',
      );
    });
  });

  it('puts the compact profile switch into the bottom nav on narrow windows', async () => {
    mockProfileBackend({ profiles: [profile('a', 'Аня')] });
    const user = userEvent.setup();
    renderGate(600);

    await user.click(await screen.findByRole('button', { name: 'Аня' }));
    const nav = screen.getByRole('navigation');
    expect(nav).toHaveAttribute('data-layout', 'bottom');
    const items = within(nav).getAllByRole('listitem');
    expect(within(items.at(-1) as HTMLElement).getByTestId('profile-switch')).toBeInTheDocument();
  });

  it('starts with the remembered profile preselected but not active', async () => {
    mockProfileBackend({
      profiles: [profile('a', 'Аня'), profile('b', 'Боря')],
      settings: { [`${SESSION_SCOPE}/${LAST_PROFILE_KEY}`]: 'a' },
    });
    const session = renderGate();

    expect(await screen.findByRole('button', { name: 'Аня' })).toHaveFocus();
    expect(session.active).toBeNull();
    expect(screen.queryByTestId('app-shell')).not.toBeInTheDocument();
  });

  it('switches the picker title between ru and en', async () => {
    mockProfileBackend({ profiles: [profile('a', 'Аня')] });
    const ru = render(SessionGate, { session: new SessionState(), pathname: '/', children });
    expect(await screen.findByRole('heading', { level: 1 })).toHaveTextContent(
      'Кто сегодня занимается?',
    );
    ru.unmount();

    await changeLocale('en', { reload: false });
    render(SessionGate, { session: new SessionState(), pathname: '/', children });
    expect(await screen.findByRole('heading', { level: 1 })).toHaveTextContent(
      'Who is learning today?',
    );
  });
});
