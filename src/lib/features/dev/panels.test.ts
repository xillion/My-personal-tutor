import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { fireEvent, render, screen, within } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { rejectWith } from '../../../test/ipc.js';
import type { NewProfileDto, ProfileDto, ProfilePatchDto } from '#lib/ipc/client.js';
import ProfilesPanel from './ProfilesPanel.svelte';
import SettingsPanel from './SettingsPanel.svelte';

type Call = { cmd: string; payload: unknown };

/** Мок бэкенда в памяти: профили и настройки, журнал вызовов. */
function mockBackend(): Call[] {
  const calls: Call[] = [];
  let profiles: ProfileDto[] = [];
  const settings = new Map<string, unknown>();
  mockIPC((cmd, payload) => {
    calls.push({ cmd, payload });
    switch (cmd) {
      case 'profile_list':
        return profiles;
      case 'profile_create': {
        const { input } = payload as { input: NewProfileDto };
        if (input.displayName.trim() === '') {
          return rejectWith({ code: 'profile.invalid_name', message: 'empty' });
        }
        const profile: ProfileDto = {
          id: `id-${String(profiles.length + 1)}`,
          displayName: input.displayName.trim(),
          avatar: input.avatar,
          uiLevel: input.uiLevel,
          createdAtMs: 0,
        };
        profiles = [...profiles, profile];
        return profile;
      }
      case 'profile_update': {
        const { id, patch } = payload as { id: string; patch: ProfilePatchDto };
        profiles = profiles.map((p) =>
          p.id === id ? { ...p, displayName: patch.displayName ?? p.displayName } : p,
        );
        return profiles.find((p) => p.id === id);
      }
      case 'profile_archive': {
        const { id } = payload as { id: string };
        profiles = profiles.filter((p) => p.id !== id);
        return null;
      }
      case 'settings_set': {
        const { scope, key, value } = payload as { scope: string; key: string; value: unknown };
        settings.set(`${scope}/${key}`, value);
        return null;
      }
      case 'settings_get': {
        const { scope, key } = payload as { scope: string; key: string };
        return settings.get(`${scope}/${key}`) ?? null;
      }
      default:
        return rejectWith(`Command ${cmd} not found`);
    }
  });
  return calls;
}

afterEach(() => {
  clearMocks();
});

async function createProfile(name: string): Promise<void> {
  await fireEvent.input(screen.getByRole('textbox', { name: 'Имя нового профиля' }), {
    target: { value: name },
  });
  await fireEvent.click(screen.getByRole('button', { name: 'Создать профиль' }));
}

describe('ProfilesPanel', () => {
  it('creates a profile with the form values and shows it in the list', async () => {
    const calls = mockBackend();
    render(ProfilesPanel);
    expect(await screen.findByText('Профилей пока нет')).toBeInTheDocument();
    await fireEvent.change(screen.getByRole('combobox', { name: 'Уровень' }), {
      target: { value: 'junior' },
    });
    await createProfile('  Аня ');

    const list = await screen.findByRole('list', { name: 'Активные профили' });
    expect(within(list).getByRole('textbox')).toHaveValue('Аня');
    expect(calls.find((c) => c.cmd === 'profile_create')?.payload).toEqual({
      input: { displayName: '  Аня ', avatar: 'fox', uiLevel: 'junior' },
    });
  });

  it('shows the translated text for profile.invalid_name', async () => {
    mockBackend();
    render(ProfilesPanel);
    await screen.findByText('Профилей пока нет');
    await createProfile('   ');
    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent(
      'Такое имя не подходит. Напиши имя покороче, без лишних значков.',
    );
    expect(alert).toHaveTextContent('profile.invalid_name');
  });

  it('renames and archives a profile, refreshing the list', async () => {
    const calls = mockBackend();
    render(ProfilesPanel);
    await screen.findByText('Профилей пока нет');
    await createProfile('Боря');
    const list = await screen.findByRole('list', { name: 'Активные профили' });
    const input = within(list).getByRole('textbox');
    expect(input).toHaveValue('Боря');
    await fireEvent.input(input, { target: { value: 'Борис' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Переименовать' }));
    await expect.poll(() => calls.some((c) => c.cmd === 'profile_update')).toBe(true);
    expect(calls.find((c) => c.cmd === 'profile_update')?.payload).toEqual({
      id: 'id-1',
      patch: { displayName: 'Борис' },
    });
    await expect.poll(() => calls.filter((c) => c.cmd === 'profile_list').length).toBe(3);
    expect(within(list).getByRole('textbox')).toHaveValue('Борис');

    await fireEvent.click(screen.getByRole('button', { name: 'Архивировать' }));
    expect(await screen.findByText('Профилей пока нет')).toBeInTheDocument();
  });
});

describe('SettingsPanel', () => {
  it('round-trips a value through settings_set and settings_get', async () => {
    const calls = mockBackend();
    render(SettingsPanel);
    await fireEvent.input(screen.getByRole('textbox', { name: 'Ключ' }), {
      target: { value: 'reader.speed' },
    });
    await fireEvent.input(screen.getByRole('textbox', { name: 'Значение (JSON)' }), {
      target: { value: '{"rate": 0.75}' },
    });
    await fireEvent.click(screen.getByRole('button', { name: 'Сохранить' }));
    expect(await screen.findByText('Сохранено')).toBeInTheDocument();
    expect(calls.find((c) => c.cmd === 'settings_set')?.payload).toEqual({
      scope: 'global',
      key: 'reader.speed',
      value: { rate: 0.75 },
    });

    await fireEvent.click(screen.getByRole('button', { name: 'Прочитать' }));
    const read = await screen.findByTestId('settings-read');
    expect(JSON.parse(read.textContent)).toEqual({ rate: 0.75 });
  });

  it('rejects invalid JSON locally without calling settings_set', async () => {
    const calls = mockBackend();
    render(SettingsPanel);
    await fireEvent.input(screen.getByRole('textbox', { name: 'Значение (JSON)' }), {
      target: { value: '{oops' },
    });
    await fireEvent.click(screen.getByRole('button', { name: 'Сохранить' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('Значение — не JSON.');
    expect(calls.some((c) => c.cmd === 'settings_set')).toBe(false);
  });
});
