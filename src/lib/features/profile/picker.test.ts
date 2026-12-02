import { clearMocks } from '@tauri-apps/api/mocks';
import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it } from 'vitest';
import { motion } from '#lib/ui/index.js';
import { mockProfileBackend, profile } from '../../../test/profile-backend.js';
import { AVATARS, DEFAULT_AVATAR_ID, avatarById } from './avatars.js';
import ProfilePicker from './ProfilePicker.svelte';
import { LAST_PROFILE_KEY, SESSION_SCOPE, SessionState } from './session.svelte.js';

const LAST = `${SESSION_SCOPE}/${LAST_PROFILE_KEY}`;

function renderPicker() {
  const session = new SessionState();
  render(ProfilePicker, { session });
  return session;
}

const ANIMATION = /\b(transition|animate|duration)/;

afterEach(() => {
  motion.set('system');
  clearMocks();
  document.documentElement.removeAttribute('data-ui-level');
});

describe('ProfilePicker start', () => {
  it('reads session.last_profile_id via settings_get and preselects that profile', async () => {
    const backend = mockProfileBackend({
      profiles: [profile('a', 'Аня'), profile('b', 'Боря', 'owl')],
      settings: { [LAST]: 'b' },
    });
    const session = renderPicker();

    const options = await screen.findAllByTestId('profile-option');
    expect(backend.callsOf('settings_get')).toEqual([
      { scope: 'global', key: 'session.last_profile_id' },
    ]);
    const boris = options[1];
    expect(boris).toHaveAttribute('data-preselected', 'true');
    expect(boris).toHaveFocus();
    expect(options[0]).not.toHaveAttribute('data-preselected');
    // Предвыбор не активирует профиль: нужен явный выбор.
    expect(session.active).toBeNull();
  });

  it('does not preselect or complain when the last profile is archived', async () => {
    mockProfileBackend({ profiles: [profile('a', 'Аня')], settings: { [LAST]: 'archived-id' } });
    renderPicker();

    const [only] = await screen.findAllByTestId('profile-option');
    expect(only).not.toHaveAttribute('data-preselected');
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
  });

  it('focuses the first profile when nothing is preselected', async () => {
    mockProfileBackend({ profiles: [profile('a', 'Аня'), profile('b', 'Боря')] });
    renderPicker();

    const [first] = await screen.findAllByTestId('profile-option');
    expect(first).toHaveFocus();
  });

  it('drops transition classes when animations are turned off on an open screen', async () => {
    mockProfileBackend({ profiles: [profile('a', 'Аня')] });
    const user = userEvent.setup();
    renderPicker();

    const [card] = await screen.findAllByTestId('profile-option');
    expect(card?.className).toMatch(ANIMATION);
    motion.set('reduced');
    await waitFor(() => {
      expect(card?.className).not.toMatch(ANIMATION);
    });

    motion.set('system');
    await user.click(screen.getByTestId('profile-add'));
    const [option] = screen.getAllByTestId('avatar-option');
    expect(option?.className).toMatch(ANIMATION);
    motion.set('reduced');
    await waitFor(() => {
      expect(option?.className).not.toMatch(ANIMATION);
    });
  });

  it('opens the create form right away when there are no profiles', async () => {
    mockProfileBackend();
    renderPicker();

    const form = await screen.findByTestId('profile-create-form');
    expect(within(form).getByRole('textbox')).toHaveFocus();
    expect(screen.queryByRole('button', { name: 'Назад' })).not.toBeInTheDocument();
  });

  it('shows a friendly error and retries when the profile list fails', async () => {
    const backend = mockProfileBackend({
      profiles: [profile('a', 'Аня')],
      listError: { code: 'db.failed', message: 'disk I/O error' },
    });
    const user = userEvent.setup();
    renderPicker();

    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent('Попроси взрослого');
    expect(alert).not.toHaveTextContent('disk I/O');
    backend.setListError(undefined);
    await user.click(screen.getByRole('button', { name: 'Попробовать ещё раз' }));
    expect(await screen.findAllByTestId('profile-option')).toHaveLength(1);
  });
});

describe('ProfilePicker choice', () => {
  it('activates the chosen profile and remembers it as the last one', async () => {
    const backend = mockProfileBackend({ profiles: [profile('a', 'Аня', 'cat')] });
    const user = userEvent.setup();
    const session = renderPicker();

    await user.click(await screen.findByRole('button', { name: 'Аня' }));

    expect(session.active?.id).toBe('a');
    expect(session.uiLevel).toBe('middle');
    expect(document.documentElement.dataset.uiLevel).toBe('middle');
    await waitFor(() => {
      expect(backend.settings.get(LAST)).toBe('a');
    });
  });
});

describe('ProfileCreateForm', () => {
  it('calls profile_create and makes the new profile active', async () => {
    const backend = mockProfileBackend({ profiles: [profile('a', 'Аня')] });
    const user = userEvent.setup();
    const session = renderPicker();

    await user.click(await screen.findByTestId('profile-add'));
    await user.type(screen.getByLabelText('Как тебя зовут?'), '  Вика ');
    await user.click(screen.getByRole('button', { name: 'Готово' }));

    await waitFor(() => {
      expect(session.active?.displayName).toBe('Вика');
    });
    // Тримминг — дело Rust: клиент отправляет имя как есть; аватар по умолчанию — fox.
    expect(backend.callsOf('profile_create')).toEqual([
      { input: { displayName: '  Вика ', avatar: 'fox', uiLevel: 'middle' } },
    ]);
    await waitFor(() => {
      expect(backend.settings.get(LAST)).toBe('id-2');
    });
  });

  it('sends the chosen avatar and ui level', async () => {
    const backend = mockProfileBackend();
    const user = userEvent.setup();
    const session = renderPicker();

    await user.type(await screen.findByLabelText('Как тебя зовут?'), 'Петя');
    await user.click(screen.getByRole('radio', { name: 'Сова' }));
    await user.click(screen.getByRole('radio', { name: '6–8 лет' }));
    await user.click(screen.getByRole('button', { name: 'Готово' }));

    await waitFor(() => {
      expect(session.active?.avatar).toBe('owl');
    });
    expect(backend.callsOf('profile_create')).toEqual([
      { input: { displayName: 'Петя', avatar: 'owl', uiLevel: 'junior' } },
    ]);
    expect(document.documentElement.dataset.uiLevel).toBe('junior');
  });

  it.each([
    [{ reason: 'empty' }, 'Напиши имя, хотя бы одну букву.'],
    [{ reason: 'too_long', len: 41, max: 40 }, 'Сократи его до 40 знаков.'],
    [{ reason: 'forbidden_char' }, 'В имени есть странный значок.'],
  ])('shows profile.invalid_name %o as friendly text next to the name', async (details, text) => {
    mockProfileBackend({
      createError: { code: 'profile.invalid_name', message: 'technical text', details },
    });
    const user = userEvent.setup();
    const session = renderPicker();

    const input = await screen.findByLabelText('Как тебя зовут?');
    await user.type(input, '   ');
    await user.click(screen.getByRole('button', { name: 'Готово' }));

    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent(text);
    expect(alert).not.toHaveTextContent(/technical|invalid_name/);
    expect(input).toHaveAttribute('aria-invalid', 'true');
    expect(input).toHaveAccessibleDescription(alert.textContent);
    expect(session.active).toBeNull();
  });

  it('shows other create errors as a general friendly message', async () => {
    mockProfileBackend({
      profiles: [profile('a', 'Аня')],
      createError: { code: 'db.failed', message: 'locked' },
    });
    const user = userEvent.setup();
    renderPicker();

    await user.click(await screen.findByTestId('profile-add'));
    const input = screen.getByLabelText('Как тебя зовут?');
    await user.type(input, 'Вика');
    await user.click(screen.getByRole('button', { name: 'Готово' }));

    expect(await screen.findByRole('alert')).toHaveTextContent('Не получилось сохранить');
    expect(input).not.toHaveAttribute('aria-invalid');
    await user.click(screen.getByRole('button', { name: 'Назад' }));
    expect(screen.getAllByTestId('profile-option')).toHaveLength(1);
  });
});

describe('avatars', () => {
  it('uses unique profiles.avatar-compatible ids with fox first and as fallback', () => {
    const ids = AVATARS.map((a) => a.id);
    expect(ids[0]).toBe(DEFAULT_AVATAR_ID);
    expect(new Set(ids).size).toBe(ids.length);
    for (const id of ids) expect(id).toMatch(/^[a-z0-9-]{1,32}$/);
    expect(avatarById('unknown-from-future').id).toBe('fox');
  });
});

describe('SessionState', () => {
  it('ignores a non-string last_profile_id and clears data-ui-level on clear', async () => {
    mockProfileBackend({ settings: { [LAST]: 42 } });
    const session = new SessionState();
    expect(await session.lastProfileId()).toBeNull();

    await session.select(profile('a', 'Аня'));
    expect(document.documentElement.dataset.uiLevel).toBe('middle');
    session.clear();
    expect(session.active).toBeNull();
    expect(document.documentElement).not.toHaveAttribute('data-ui-level');
  });
});
