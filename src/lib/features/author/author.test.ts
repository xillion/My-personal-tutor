import { isRedirect } from '@sveltejs/kit';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it } from 'vitest';
import { changeLocale } from '#lib/i18n/locale.js';
import { baseLocale } from '#lib/paraglide/runtime.js';
import { ParentGateState } from '#lib/features/parent-gate/gate-state.svelte.js';
import AppNav from '#lib/features/shell/AppNav.svelte';
import { navItems } from '#lib/features/shell/nav.js';
import { rejectWith } from '../../../test/ipc.js';
import AuthorModeSetting from './AuthorModeSetting.svelte';
import { AppRoleState, appRole, parseRole, requireAuthor } from './role.svelte.js';

type Call = { cmd: string; payload: unknown };

interface Backend {
  calls: Call[];
  settings: Map<string, unknown>;
  failGet: boolean;
  failSet: boolean;
  callsOf(cmd: string): unknown[];
}

/** Мок `settings_get`/`settings_set`: настройки в памяти и журнал вызовов. */
function mockBackend(initial: Record<string, unknown> = {}): Backend {
  const calls: Call[] = [];
  const settings = new Map(Object.entries(initial));
  const backend: Backend = {
    calls,
    settings,
    failGet: false,
    failSet: false,
    callsOf: (cmd) => calls.filter((call) => call.cmd === cmd).map((call) => call.payload),
  };
  mockIPC((cmd, payload) => {
    calls.push({ cmd, payload });
    if (cmd === 'settings_get') {
      if (backend.failGet) return rejectWith({ code: 'app.internal', message: 'read failed' });
      const { scope, key } = payload as { scope: string; key: string };
      return settings.get(`${scope}/${key}`) ?? null;
    }
    if (cmd === 'settings_set') {
      if (backend.failSet) return rejectWith({ code: 'app.internal', message: 'write failed' });
      const { scope, key, value } = payload as { scope: string; key: string; value: unknown };
      settings.set(`${scope}/${key}`, value);
      return null;
    }
    return rejectWith(`Command ${cmd} not found`);
  });
  return backend;
}

/** Детерминированный `random` для `ParentGateState`: значения по кругу. */
function seq(...values: number[]): () => number {
  let i = 0;
  return () => {
    const value = values[i % values.length] ?? 0;
    i += 1;
    return value;
  };
}

/** Шлюз с ответом 276 (`46 × 6`), как в `parent-gate.test.ts`. */
function lockedGate(): ParentGateState {
  return new ParentGateState({ now: () => 0, random: seq(0.4, 0.5) });
}

function unlockedGate(): ParentGateState {
  const gate = lockedGate();
  gate.press(2);
  gate.press(7);
  gate.press(6);
  expect(gate.submit()).toBe('unlocked');
  return gate;
}

afterEach(async () => {
  // Синглтон `appRole` общий для файла: гасим его без зависимости от текущего мока.
  mockIPC(() => null);
  await appRole.load();
  clearMocks();
  await changeLocale(baseLocale, { reload: false });
  localStorage.clear();
});

describe('parseRole', () => {
  it('treats only the exact "author" string as the author role', () => {
    expect(parseRole('author')).toBe('author');
    for (const value of [null, 'student', 'AUTHOR', 1, {}]) {
      expect(parseRole(value)).toBe('student');
    }
  });
});

describe('AppRoleState', () => {
  it('loads the role on every call and falls back to student on a missing setting or error', async () => {
    const backend = mockBackend();
    const state = new AppRoleState();
    expect(state.role).toBe('student');

    expect(await state.load()).toBe('student');
    backend.settings.set('global/app.role', 'author');
    expect(await state.load()).toBe('author');
    expect(state.isAuthor).toBe(true);
    backend.settings.set('global/app.role', 'teacher');
    expect(await state.load()).toBe('student');
    backend.failGet = true;
    expect(await state.load()).toBe('student');
    expect(backend.callsOf('settings_get')).toHaveLength(4);
  });

  it('writes the role and updates state only on success', async () => {
    const backend = mockBackend();
    const state = new AppRoleState();

    await expect(state.set('author')).resolves.toBe(true);
    expect(backend.callsOf('settings_set')).toEqual([
      { scope: 'global', key: 'app.role', value: 'author' },
    ]);
    expect(state.role).toBe('author');

    backend.failSet = true;
    await expect(state.set('student')).resolves.toBe(false);
    expect(state.role).toBe('author');
  });
});

describe('requireAuthor', () => {
  it('redirects students to the start page and lets authors through', async () => {
    const backend = mockBackend();
    const state = new AppRoleState();

    const error = await requireAuthor(state).then(
      () => undefined,
      (reason: unknown) => reason,
    );
    expect(isRedirect(error)).toBe(true);
    if (!isRedirect(error)) throw new Error('ожидался redirect');
    expect(error.status).toBe(307);
    expect(error.location).toBe('/');

    backend.settings.set('global/app.role', 'author');
    await expect(requireAuthor(state)).resolves.toBeUndefined();
  });
});

describe('author nav item', () => {
  it('is appended last and rendered by AppNav only in author mode', async () => {
    expect(navItems(false).map((item) => item.path)).toEqual([
      '/courses',
      '/vocab',
      '/review',
      '/settings',
    ]);
    expect(navItems(true).at(-1)?.path).toBe('/author');

    const backend = mockBackend();
    render(AppNav, { pathname: '/', layout: 'side' });
    await appRole.load();
    await waitFor(() => {
      expect(screen.queryByRole('link', { name: 'Для авторов' })).not.toBeInTheDocument();
    });

    backend.settings.set('global/app.role', 'author');
    await appRole.load();
    await waitFor(() => {
      expect(screen.getByRole('link', { name: 'Для авторов' })).toHaveAttribute('href', '/author');
    });
  });
});

describe('AuthorModeSetting', () => {
  it('asks for the parent gate first and writes the role only after confirmation', async () => {
    const user = userEvent.setup();
    const backend = mockBackend();
    const state = new AppRoleState();
    render(AuthorModeSetting, { role: state, gate: lockedGate() });

    await user.click(screen.getByTestId('author-mode-enable'));
    expect(screen.getByTestId('parent-gate-input')).toBeInTheDocument();
    expect(backend.callsOf('settings_set')).toHaveLength(0);

    for (const digit of [2, 7, 6]) {
      await user.click(screen.getByTestId(`parent-gate-key-${digit}`));
    }
    await user.click(screen.getByTestId('parent-gate-key-ok'));
    const confirm = await screen.findByTestId('author-mode-confirm');
    expect(state.role).toBe('student');

    await user.click(confirm);
    expect(await screen.findByText('Режим автора включён.')).toBeInTheDocument();
    expect(backend.callsOf('settings_set')).toEqual([
      { scope: 'global', key: 'app.role', value: 'author' },
    ]);
    expect(state.role).toBe('author');
  });

  it('enables author mode immediately when the gate is already unlocked', async () => {
    const user = userEvent.setup();
    const backend = mockBackend();
    const state = new AppRoleState();
    render(AuthorModeSetting, { role: state, gate: unlockedGate() });

    await user.click(screen.getByTestId('author-mode-enable'));
    expect(await screen.findByText('Режим автора включён.')).toBeInTheDocument();
    expect(screen.queryByTestId('parent-gate-input')).not.toBeInTheDocument();
    expect(backend.callsOf('settings_set')).toEqual([
      { scope: 'global', key: 'app.role', value: 'author' },
    ]);
  });

  it('disables author mode immediately without the gate', async () => {
    const user = userEvent.setup();
    const backend = mockBackend({ 'global/app.role': 'author' });
    const state = new AppRoleState();
    await state.load();
    render(AuthorModeSetting, { role: state, gate: lockedGate() });

    await user.click(screen.getByTestId('author-mode-disable'));
    await waitFor(() => {
      expect(screen.getByTestId('author-mode-enable')).toBeInTheDocument();
    });
    expect(screen.queryByTestId('parent-gate-input')).not.toBeInTheDocument();
    expect(backend.callsOf('settings_set')).toEqual([
      { scope: 'global', key: 'app.role', value: 'student' },
    ]);
    expect(state.role).toBe('student');
  });

  it('shows an inline error and keeps the role when saving fails', async () => {
    const user = userEvent.setup();
    const backend = mockBackend();
    backend.failSet = true;
    const state = new AppRoleState();
    render(AuthorModeSetting, { role: state, gate: unlockedGate() });

    await user.click(screen.getByTestId('author-mode-enable'));
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Не удалось сохранить настройку. Попробуйте ещё раз.',
    );
    expect(screen.getByTestId('author-mode-enable')).toBeInTheDocument();
    expect(state.role).toBe('student');
  });
});
