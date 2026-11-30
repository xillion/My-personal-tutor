import { createRawSnippet, type Snippet } from 'svelte';
import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import Dialog from './Dialog.svelte';
import Popover from './Popover.svelte';
import Sheet from './Sheet.svelte';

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
