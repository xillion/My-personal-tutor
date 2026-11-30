<script lang="ts">
  import type { Snippet } from 'svelte';
  import { page } from '$app/state';
  import '../app.css';
  import AppShell from '#lib/features/shell/AppShell.svelte';
  import { isShellless } from '#lib/features/shell/nav.js';
  import { syncDocumentLocale } from '#lib/i18n/locale.js';
  import { m } from '#lib/paraglide/messages.js';

  let { children }: { children: Snippet } = $props();

  // SPA (ssr = false): код выполняется только в WebView, <html> уже существует.
  syncDocumentLocale();
</script>

<svelte:head>
  <title>{m.app_title()}</title>
</svelte:head>

{#if isShellless(page.url.pathname)}
  <!-- /dev, /dev/*: служебные страницы со своей вёрсткой, без навигации (T-005.2). -->
  {@render children()}
{:else}
  <AppShell pathname={page.url.pathname}>
    {@render children()}
  </AppShell>
{/if}
