<script lang="ts">
  import { m } from '#lib/paraglide/messages.js';
  import IconButton from './IconButton.svelte';
  import { motion } from './motion.svelte.js';

  interface Props {
    message: string;
    kind?: 'info' | 'success' | 'error';
    onclose?: () => void;
  }

  let { message, kind = 'info', onclose }: Props = $props();

  const tones: Record<NonNullable<Props['kind']>, string> = {
    info: 'border-border bg-surface-raised text-ink',
    success: 'border-success/40 bg-surface-raised text-ink',
    error: 'border-danger/40 bg-surface-raised text-ink',
  };
</script>

<div
  role={kind === 'error' ? 'alert' : 'status'}
  class={[
    'flex items-center gap-3 rounded-control border p-3 pl-4 font-reading shadow-md',
    tones[kind],
    !motion.reduced && 'ui-fade-in',
  ]}
>
  <span class="min-w-0 flex-1 text-body">{message}</span>
  {#if onclose}
    <IconButton label={m.ui_close()} variant="ghost" onclick={onclose}>
      {#snippet icon()}<span aria-hidden="true">×</span>{/snippet}
    </IconButton>
  {/if}
</div>
