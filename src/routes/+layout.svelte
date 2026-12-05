<script lang="ts">
  import type { Snippet } from 'svelte';
  import { page } from '$app/state';
  import '../app.css';
  import { appRole } from '#lib/features/author/role.svelte.js';
  import SessionGate from '#lib/features/profile/SessionGate.svelte';
  import { SessionState, setSessionContext } from '#lib/features/profile/session.svelte.js';
  import { LibraryState, setLibraryContext } from '#lib/features/library/library-state.svelte.js';
  import { isShellless } from '#lib/features/shell/nav.js';
  import { syncDocumentLocale } from '#lib/i18n/locale.js';
  import { m } from '#lib/paraglide/messages.js';

  let { children }: { children: Snippet } = $props();

  // SPA (ssr = false): код выполняется только в WebView, <html> уже существует.
  syncDocumentLocale();

  // Роль приложения (ADR-30) читается один раз при старте, вне гейтов; навигация — реактивная.
  void appRole.load();

  // Сессия (T-005.3) общая для всех маршрутов; страницы получают её через `getSessionContext`.
  const session = setSessionContext(new SessionState());

  // Библиотека (T-202) — одна копия списка на приложение: страница курса видит данные списка.
  setLibraryContext(new LibraryState());
</script>

<svelte:head>
  <title>{m.app_title()}</title>
</svelte:head>

{#if isShellless(page.url.pathname)}
  <!-- /dev, /dev/*: служебные страницы со своей вёрсткой, без навигации и гейта профиля. -->
  {@render children()}
{:else}
  <SessionGate {session} pathname={page.url.pathname}>
    {@render children()}
  </SessionGate>
{/if}
