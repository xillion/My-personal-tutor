<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    title: string;
    description?: string;
    icon?: Snippet;
    action?: Snippet;
  }

  let { title, description, icon, action }: Props = $props();
</script>

<div
  class="flex flex-col items-center gap-3 rounded-card border border-dashed border-border bg-surface-raised p-8 text-center font-reading text-ink"
>
  {#if icon}
    <div class="text-ink-muted">{@render icon()}</div>
  {/if}
  <h2 class="text-title font-bold">{title}</h2>
  {#if description}
    <p class="max-w-prose text-body text-ink-muted">{description}</p>
  {/if}
  {#if action}
    <div class="mt-2">{@render action()}</div>
  {/if}
</div>
