import { createRawSnippet, type Snippet } from 'svelte';
import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import Dialog from './Dialog.svelte';
import Popover from './Popover.svelte';
import Sheet from './Sheet.svelte';
import ButtonTriggers from './testing/ButtonTriggers.svelte';
import { m } from '#lib/paraglide/messages.js';

function textSnippet(text: string): Snippet {
  return createRawSnippet(() => ({ render: () => `<span>${text}</span>` }));
}

/** Сниппет триггера: рендерит кнопку и пробрасывает `props.onclick` из Bits UI. */
function triggerSnippet(label: string): Snippet<[{ props: Record<string, unknown> }]> {
  return createRawSnippet<[{ props: Record<string, unknown> }]>((getArgs) => {
    const { props } = getArgs();
    return {
      render: () => `<button type="button">${label}</button>`,
      setup: (element) => {
        const onclick = props.onclick as ((event: MouseEvent) => void) | undefined;
        if (onclick) element.addEventListener('click', onclick as EventListener);
      },
    };
  });
}

describe('Dialog', () => {
  it('opens via trigger, closes on Escape and returns focus to the trigger', async () => {
    const user = userEvent.setup();
    render(Dialog, {
      title: 'Заголовок',
      trigger: triggerSnippet('Открыть'),
      children: textSnippet('Тело диалога'),
    });

    const trigger = screen.getByRole('button', { name: 'Открыть' });
    await user.click(trigger);

    expect(await screen.findByText('Тело диалога')).toBeInTheDocument();
    expect(screen.getByText('Заголовок')).toBeInTheDocument();

    await user.keyboard('{Escape}');
    await waitFor(() => {
      expect(screen.queryByText('Тело диалога')).not.toBeInTheDocument();
    });
    expect(document.activeElement).toBe(trigger);
  });
});

describe('Sheet', () => {
  it('opens via trigger, closes on Escape and returns focus to the trigger', async () => {
    const user = userEvent.setup();
    render(Sheet, {
      title: 'Заголовок шторки',
      trigger: triggerSnippet('Открыть'),
      children: textSnippet('Тело шторки'),
    });

    const trigger = screen.getByRole('button', { name: 'Открыть' });
    await user.click(trigger);

    expect(await screen.findByText('Тело шторки')).toBeInTheDocument();

    await user.keyboard('{Escape}');
    await waitFor(() => {
      expect(screen.queryByText('Тело шторки')).not.toBeInTheDocument();
    });
    expect(document.activeElement).toBe(trigger);
  });
});

describe('Popover', () => {
  it('opens via trigger, closes on Escape and returns focus to the trigger', async () => {
    const user = userEvent.setup();
    render(Popover, {
      label: 'Подсказка',
      trigger: triggerSnippet('Открыть'),
      children: textSnippet('Тело всплывашки'),
    });

    const trigger = screen.getByRole('button', { name: 'Открыть' });
    await user.click(trigger);

    expect(await screen.findByText('Тело всплывашки')).toBeInTheDocument();

    await user.keyboard('{Escape}');
    await waitFor(() => {
      expect(screen.queryByText('Тело всплывашки')).not.toBeInTheDocument();
    });
    expect(document.activeElement).toBe(trigger);
  });
});

describe('Button as an overlay trigger', () => {
  it('receives Bits UI props: id, aria-haspopup/expanded/controls, data-state', async () => {
    const user = userEvent.setup();
    render(ButtonTriggers, { kind: 'dialog' });

    const trigger = screen.getByRole('button', { name: 'Открыть' });
    expect(trigger.id).not.toBe('');
    expect(trigger).toHaveAttribute('aria-haspopup', 'dialog');
    expect(trigger).toHaveAttribute('aria-expanded', 'false');
    expect(trigger).toHaveAttribute('data-state', 'closed');

    await user.click(trigger);
    expect(await screen.findByText('Тело диалога')).toBeInTheDocument();
    expect(trigger).toHaveAttribute('aria-expanded', 'true');
    expect(trigger).toHaveAttribute('data-state', 'open');
    const controls = trigger.getAttribute('aria-controls');
    expect(controls).toBeTruthy();
    expect(document.getElementById(controls ?? '')).not.toBeNull();
  });

  it('closes an open Dialog via the close button that receives Dialog.Close props', async () => {
    const user = userEvent.setup();
    render(ButtonTriggers, { kind: 'sheet' });

    await user.click(screen.getByRole('button', { name: 'Открыть' }));
    expect(await screen.findByText('Тело шторки')).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: m.ui_close() }));
    await waitFor(() => {
      expect(screen.queryByText('Тело шторки')).not.toBeInTheDocument();
    });
  });

  it('a second click on the open Popover trigger closes it and does not reopen', async () => {
    const user = userEvent.setup();
    render(ButtonTriggers, { kind: 'popover' });

    const trigger = screen.getByRole('button', { name: 'Открыть' });
    expect(trigger).toHaveAttribute('aria-expanded', 'false');

    await user.click(trigger);
    expect(await screen.findByText('Тело всплывашки')).toBeInTheDocument();
    expect(trigger).toHaveAttribute('aria-expanded', 'true');

    await user.click(trigger);
    await waitFor(() => {
      expect(screen.queryByText('Тело всплывашки')).not.toBeInTheDocument();
    });
    expect(trigger).toHaveAttribute('aria-expanded', 'false');
    // Не открылся снова после закрытия (например, через pointerdown-outside + click).
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(screen.queryByText('Тело всплывашки')).not.toBeInTheDocument();
    expect(trigger).toHaveAttribute('data-state', 'closed');
  });
});
