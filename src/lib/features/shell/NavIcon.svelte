<script lang="ts">
  import type { NavId } from './nav.js';

  // Собственные контурные иконки 24×24 (без внешних лицензий), декоративные: подпись — текстом.
  let { id }: { id: NavId } = $props();
</script>

<svg
  viewBox="0 0 24 24"
  width="28"
  height="28"
  fill="none"
  stroke="currentColor"
  stroke-width="2"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
  focusable="false"
>
  {#if id === 'courses'}
    <path d="M3 5.5C5.5 4 8.5 4 12 6c3.5-2 6.5-2 9-.5V19c-2.5-1.5-5.5-1.5-9 .5-3.5-2-6.5-2-9-.5Z" />
    <path d="M12 6v13.5" />
  {:else if id === 'vocab'}
    <rect x="3" y="4" width="18" height="16" rx="2.5" />
    <path d="M7 15.5 9.5 8.5l2.5 7M8 13.2h3" />
    <path d="M15 11.5h3M15 15h3" />
  {:else if id === 'review'}
    <path d="M20 12a8 8 0 0 1-14 5.3" />
    <path d="M4 12a8 8 0 0 1 14-5.3" />
    <path d="M18 3v3.7h-3.7M6 21v-3.7h3.7" />
  {:else if id === 'author'}
    <path d="M4 20l4.5-1 10-10-3.5-3.5-10 10Z" />
    <path d="M13.5 7.5l3.5 3.5" />
    <path d="M3 21h5" />
  {:else}
    <circle cx="12" cy="12" r="3" />
    <path
      d="M12 2.5v3M12 18.5v3M2.5 12h3M18.5 12h3M5.3 5.3l2.1 2.1M16.6 16.6l2.1 2.1M5.3 18.7l2.1-2.1M16.6 7.4l2.1-2.1"
    />
  {/if}
</svg>
