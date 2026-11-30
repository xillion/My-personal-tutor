<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    title?: string;
    children: Snippet;
    footer?: Snippet;
  }

  let { title, children, footer }: Props = $props();
  const id = $props.id();
</script>

<section
  aria-labelledby={title ? `${id}-title` : undefined}
  class="flex flex-col gap-3 rounded-card border border-border bg-surface-raised p-5 font-reading text-ink"
>
  {#if title}
    <h2 id={`${id}-title`} class="text-title font-bold">{title}</h2>
  {/if}
  <div class="flex-1">{@render children()}</div>
  {#if footer}
    <footer class="mt-auto">{@render footer()}</footer>
  {/if}
</section>
