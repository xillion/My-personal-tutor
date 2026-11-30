import { render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { changeLocale, syncDocumentLocale } from '#lib/i18n/locale.js';
import { baseLocale } from '#lib/paraglide/runtime.js';
import Toast from './Toast.svelte';

describe('ui localisation', () => {
  afterEach(async () => {
    await changeLocale(baseLocale, { reload: false });
    localStorage.clear();
  });

  it('switches the toast close label between ru and en', async () => {
    localStorage.clear();
    syncDocumentLocale();

    const ru = render(Toast, { message: 'Сообщение', onclose: () => undefined });
    expect(screen.getByRole('button', { name: 'Закрыть' })).toBeInTheDocument();
    ru.unmount();

    await changeLocale('en', { reload: false });
    render(Toast, { message: 'Message', onclose: () => undefined });
    expect(screen.getByRole('button', { name: 'Close' })).toBeInTheDocument();
  });
});
