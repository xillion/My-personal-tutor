import { createRawSnippet, type Snippet } from 'svelte';
import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { changeLocale } from '#lib/i18n/locale.js';
import { baseLocale } from '#lib/paraglide/runtime.js';
import ParentGate from './ParentGate.svelte';
import { LOCKOUT_MS, ParentGateState, UNLOCK_MS } from './gate-state.svelte.js';

/** Детерминированный `random`: значения по кругу (пара значений на каждый пример). */
function seq(...values: number[]): () => number {
  let i = 0;
  return () => {
    const value = values[i % values.length] ?? 0;
    i += 1;
    return value;
  };
}

const content: Snippet = createRawSnippet(() => ({ render: () => '<p>content</p>' }));

afterEach(async () => {
  vi.useRealTimers();
  await changeLocale(baseLocale, { reload: false });
  localStorage.clear();
});

describe('ParentGateState', () => {
  it('unlocks on the correct answer and re-locks at the 10-minute boundary', () => {
    let t = 0;
    const gate = new ParentGateState({ now: () => t, random: seq(0.4, 0.5) });
    expect(gate.challenge).toEqual({ a: 46, b: 6 });

    gate.press(2);
    gate.press(7);
    gate.press(6);
    expect(gate.submit()).toBe('unlocked');
    expect(gate.unlocked).toBe(true);
    expect(gate.failures).toBe(0);
    expect(gate.input).toBe('');

    t = UNLOCK_MS - 1;
    expect(gate.unlocked).toBe(true);
    t = UNLOCK_MS;
    expect(gate.unlocked).toBe(false);
    t = UNLOCK_MS + 1000;
    expect(gate.unlocked).toBe(false);
  });

  it('stays locked on a wrong answer, increments failures and issues a new challenge', () => {
    const t = 0;
    const gate = new ParentGateState({ now: () => t, random: seq(0.4, 0.5, 0.6, 0.7) });
    const first = gate.challenge;

    gate.press(1);
    expect(gate.submit()).toBe('wrong');
    expect(gate.unlocked).toBe(false);
    expect(gate.failures).toBe(1);
    expect(gate.input).toBe('');
    expect(gate.challenge).not.toEqual(first);
    expect(gate.challenge).toEqual({ a: 64, b: 7 });
  });

  it('locks out for 30 seconds after three wrong answers and resets failures', () => {
    let t = 0;
    const gate = new ParentGateState({ now: () => t, random: seq(0.4, 0.5) });

    gate.press(1);
    expect(gate.submit()).toBe('wrong');
    gate.press(1);
    expect(gate.submit()).toBe('wrong');
    gate.press(1);
    expect(gate.submit()).toBe('locked-out');

    expect(gate.lockedOut).toBe(true);
    expect(gate.failures).toBe(0);

    t = 500;
    expect(gate.lockRemainingSec).toBe(30);
    gate.press(2);
    expect(gate.input).toBe('');
    expect(gate.submit()).toBe('locked');

    t = 29_100;
    expect(gate.lockRemainingSec).toBe(1);

    t = LOCKOUT_MS;
    expect(gate.lockedOut).toBe(false);
    expect(gate.lockRemainingSec).toBe(0);

    gate.press(2);
    gate.press(7);
    gate.press(6);
    expect(gate.submit()).toBe('unlocked');
    expect(gate.failures).toBe(0);
  });

  it('resets failures after a correct answer following two wrong answers', () => {
    const t = 0;
    const gate = new ParentGateState({ now: () => t, random: seq(0.4, 0.5) });

    gate.press(1);
    expect(gate.submit()).toBe('wrong');
    gate.press(1);
    expect(gate.submit()).toBe('wrong');
    expect(gate.failures).toBe(2);

    gate.press(2);
    gate.press(7);
    gate.press(6);
    expect(gate.submit()).toBe('unlocked');
    expect(gate.failures).toBe(0);
  });

  it('caps input at four digits and supports backspace, clear and empty submit', () => {
    const gate = new ParentGateState({ now: () => 0, random: seq(0.4, 0.5) });

    for (const digit of [1, 2, 3, 4, 5]) gate.press(digit);
    expect(gate.input).toBe('1234');

    gate.backspace();
    expect(gate.input).toBe('123');

    gate.clear();
    expect(gate.input).toBe('');

    expect(gate.submit()).toBe('empty');
    expect(gate.failures).toBe(0);
  });

  it('spans the full challenge ranges at the random extremes', () => {
    const low = new ParentGateState({ now: () => 0, random: () => 0 });
    expect(low.challenge).toEqual({ a: 10, b: 2 });

    const high = new ParentGateState({ now: () => 0, random: () => 0.999999 });
    expect(high.challenge).toEqual({ a: 99, b: 9 });
  });

  it('lock ends an active unlock and issues a new challenge', () => {
    const t = 0;
    const gate = new ParentGateState({ now: () => t, random: seq(0.4, 0.5, 0.6, 0.7) });
    gate.press(2);
    gate.press(7);
    gate.press(6);
    expect(gate.submit()).toBe('unlocked');
    expect(gate.unlocked).toBe(true);

    const before = gate.challenge;
    gate.lock();
    expect(gate.unlocked).toBe(false);
    expect(gate.challenge).not.toEqual(before);
    expect(gate.challenge).toEqual({ a: 64, b: 7 });
    expect(gate.input).toBe('');
  });

  it('accepts leading zeros in the input', () => {
    const gate = new ParentGateState({ now: () => 0, random: seq(0.42, 0.5) });
    expect(gate.challenge).toEqual({ a: 47, b: 6 });

    gate.press(0);
    gate.press(2);
    gate.press(8);
    gate.press(2);
    expect(gate.input).toBe('0282');
    expect(gate.submit()).toBe('unlocked');
  });
});

describe('ParentGate', () => {
  function renderGate(gate = new ParentGateState({ random: seq(0.4, 0.5) })) {
    return render(ParentGate, { children: content, gate });
  }

  it('shows the keypad instead of children and unlocks them after keypad entry', async () => {
    const user = userEvent.setup();
    renderGate();

    expect(screen.queryByText('content')).not.toBeInTheDocument();
    expect(screen.getByTestId('parent-gate-input')).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Только для взрослых' })).toBeInTheDocument();

    await user.click(screen.getByTestId('parent-gate-key-2'));
    await user.click(screen.getByTestId('parent-gate-key-7'));
    await user.click(screen.getByTestId('parent-gate-key-6'));
    await user.click(screen.getByTestId('parent-gate-key-ok'));

    expect(screen.getByText('content')).toBeInTheDocument();
    expect(screen.queryByTestId('parent-gate-input')).not.toBeInTheDocument();
  });

  it('unlocks from physical keyboard keys', async () => {
    const user = userEvent.setup();
    renderGate(new ParentGateState({ random: seq(0.42, 0.5) })); // answer 282

    await user.keyboard('282{Enter}');

    expect(screen.getByText('content')).toBeInTheDocument();
  });

  it('disables all keys and shows the countdown during lockout, re-enabling after 30 s', async () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date(0));
    const user = userEvent.setup({ advanceTimers: (ms) => vi.advanceTimersByTime(ms) });
    renderGate();

    for (let i = 0; i < 3; i++) {
      await user.click(screen.getByTestId('parent-gate-key-1'));
      await user.click(screen.getByTestId('parent-gate-key-ok'));
    }

    const keys = document.querySelectorAll('[data-testid^="parent-gate-key-"]');
    expect(keys).toHaveLength(12);
    for (const key of keys) expect(key).toBeDisabled();
    expect(screen.getByRole('alert')).not.toHaveTextContent(/\d/);
    expect(screen.getByText('Можно снова через 30 с')).toHaveAttribute('aria-hidden', 'true');
    expect(document.activeElement).toBe(screen.getByRole('heading', { level: 2 }));

    await vi.advanceTimersByTimeAsync(LOCKOUT_MS);

    for (const key of keys) expect(key).not.toBeDisabled();
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
  });

  it('re-locks children after the unlock window expires', async () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date(0));
    const user = userEvent.setup({ advanceTimers: (ms) => vi.advanceTimersByTime(ms) });
    renderGate();

    await user.click(screen.getByTestId('parent-gate-key-2'));
    await user.click(screen.getByTestId('parent-gate-key-7'));
    await user.click(screen.getByTestId('parent-gate-key-6'));
    await user.click(screen.getByTestId('parent-gate-key-ok'));
    expect(screen.getByText('content')).toBeInTheDocument();

    await vi.advanceTimersByTimeAsync(UNLOCK_MS + 1000);

    expect(screen.queryByText('content')).not.toBeInTheDocument();
    expect(screen.getByTestId('parent-gate-input')).toBeInTheDocument();
  });

  it('re-locks at the real end of an unlock that started before the gate was mounted', async () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date(0));
    const gate = new ParentGateState({ random: seq(0.4, 0.5) });
    gate.press(2);
    gate.press(7);
    gate.press(6);
    expect(gate.submit()).toBe('unlocked');

    await vi.advanceTimersByTimeAsync(UNLOCK_MS / 2);
    renderGate(gate);
    expect(screen.getByText('content')).toBeInTheDocument();

    await vi.advanceTimersByTimeAsync(UNLOCK_MS / 2 + 1000);
    expect(screen.queryByText('content')).not.toBeInTheDocument();
  });

  it('submits once when Enter is pressed on the focused OK key', async () => {
    const user = userEvent.setup();
    const gate = new ParentGateState({ random: seq(0.4, 0.5) });
    renderGate(gate);

    await user.click(screen.getByTestId('parent-gate-key-1'));
    screen.getByTestId('parent-gate-key-ok').focus();
    await user.keyboard('{Enter}');

    expect(gate.failures).toBe(1);
    expect(screen.getByRole('alert')).toBeInTheDocument();
  });

  it('submits with Enter while focus stays on a digit key after a mouse click', async () => {
    const user = userEvent.setup();
    const gate = new ParentGateState({ random: seq(0.4, 0.5) });
    renderGate(gate);

    await user.click(screen.getByTestId('parent-gate-key-2'));
    await user.click(screen.getByTestId('parent-gate-key-7'));
    await user.click(screen.getByTestId('parent-gate-key-6'));
    await user.keyboard('{Enter}');

    expect(screen.getByText('content')).toBeInTheDocument();
  });

  it('switches strings between ru and en', async () => {
    const ru = renderGate();
    expect(screen.getByRole('heading', { name: 'Только для взрослых' })).toBeInTheDocument();
    expect(screen.getByText('Сколько будет 46 × 6?')).toBeInTheDocument();
    ru.unmount();

    await changeLocale('en', { reload: false });
    renderGate();
    expect(screen.getByRole('heading', { name: 'Adults only' })).toBeInTheDocument();
    expect(screen.getByText('How much is 46 × 6?')).toBeInTheDocument();
  });
});
