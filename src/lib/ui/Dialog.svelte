<script lang="ts">
  import { Dialog } from 'bits-ui';
  import type { Snippet } from 'svelte';
  import { m } from '#lib/paraglide/messages.js';
  import IconButton from './IconButton.svelte';
  import { motion } from './motion.svelte.js';

  interface Props {
    open?: boolean;
    title: string;
    description?: string;
    trigger?: Snippet<[{ props: Record<string, unknown> }]>;
    children: Snippet;
    footer?: Snippet;
  }

  let { open = $bindable(false), title, description, trigger, children, footer }: Props = $props();
</script>

<Dialog.Root bind:open>
  {#if trigger}
    <Dialog.Trigger>
      {#snippet child({ props })}
        {@render trigger({ props })}
      {/snippet}
    </Dialog.Trigger>
  {/if}

  <Dialog.Portal>
    <Dialog.Overlay class={['fixed inset-0 z-40 bg-ink/40', !motion.reduced && 'ui-fade-in']} />
    <Dialog.Content
      class={[
        'fixed top-1/2 left-1/2 z-50 flex w-[calc(100%-2rem)] max-w-md -translate-x-1/2 -translate-y-1/2 flex-col gap-3 rounded-card border border-border bg-surface-raised p-5 font-reading text-ink shadow-lg',
        !motion.reduced && 'ui-fade-in',
      ]}
    >
      <div class="flex items-start justify-between gap-3">
        <Dialog.Title class="text-title font-bold">{title}</Dialog.Title>
        <Dialog.Close>
          {#snippet child({ props })}
            <IconButton
              label={m.ui_close()}
              variant="ghost"
              onclick={props.onclick as ((event: MouseEvent) => void) | undefined}
            >
              {#snippet icon()}<span aria-hidden="true">×</span>{/snippet}
            </IconButton>
          {/snippet}
        </Dialog.Close>
      </div>

      {#if description}
        <Dialog.Description class="text-body text-ink-muted">{description}</Dialog.Description>
      {/if}

      <div class="text-body">{@render children()}</div>

      {#if footer}
        <footer class="mt-auto flex justify-end gap-3">{@render footer()}</footer>
      {/if}
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>
