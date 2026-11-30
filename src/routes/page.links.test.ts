// QA T-007: ссылки на dev-страницы на стартовом экране зависят от режима сборки (§4a).
import { render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import Page from './+page.svelte';

afterEach(() => {
  vi.unstubAllEnvs();
});

function hrefs(): string[] {
  return screen.queryAllByRole('link').map((link) => link.getAttribute('href') ?? '');
}

describe('start page dev links', () => {
  it('shows both dev links in vite dev', () => {
    render(Page);
    expect(hrefs()).toEqual(['/dev', '/dev/spikes']);
  });

  it('shows only /dev in the E2E build (VITE_MPT_E2E=1)', () => {
    vi.stubEnv('DEV', false);
    vi.stubEnv('VITE_MPT_E2E', '1');
    render(Page);
    expect(hrefs()).toEqual(['/dev']);
  });

  it('shows only /dev/spikes in the spikes build (VITE_MPT_SPIKES=1)', () => {
    vi.stubEnv('DEV', false);
    vi.stubEnv('VITE_MPT_SPIKES', '1');
    render(Page);
    expect(hrefs()).toEqual(['/dev/spikes']);
  });

  it('shows no dev links in a release build', () => {
    vi.stubEnv('DEV', false);
    render(Page);
    expect(hrefs()).toEqual([]);
    expect(screen.queryByRole('navigation')).toBeNull();
  });
});
