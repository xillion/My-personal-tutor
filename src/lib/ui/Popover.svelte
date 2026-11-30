<script lang="ts">
  import { Popover } from 'bits-ui';
  import type { Snippet } from 'svelte';
  import { motion } from './motion.svelte.js';

  interface Props {
    open?: boolean;
    trigger: Snippet<[{ props: Record<string, unknown> }]>;
    children: Snippet;
    label?: string;
  }

  let { open = $bindable(false), trigger, children, label }: Props = $props();
</script>

<Popover.Root bind:open>
  <Popover.Trigger>
    {#snippet child({ props })}
      {@render trigger({ props })}
    {/snippet}
  </Popover.Trigger>

  <Popover.Portal>
    <Popover.Content
      aria-label={label}
      class={[
        'z-50 w-max max-w-[min(20rem,calc(100vw-2rem))] rounded-card border border-border bg-surface-raised p-4 font-reading text-ink shadow-lg',
        !motion.reduced && 'ui-fade-in',
      ]}
    >
      {@render children()}
    </Popover.Content>
  </Popover.Portal>
</Popover.Root>
