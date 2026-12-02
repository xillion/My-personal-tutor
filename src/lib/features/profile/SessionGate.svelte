<script lang="ts">
  import type { Snippet } from 'svelte';
  import AppShell from '../shell/AppShell.svelte';
  import type { LayoutState } from '../shell/layout.svelte.js';
  import ProfilePicker from './ProfilePicker.svelte';
  import ProfileSwitch from './ProfileSwitch.svelte';
  import type { SessionState } from './session.svelte.js';

  /**
   * Гейт профиля для маршрутов с оболочкой: пока профиль не выбран — полноэкранный выбор,
   * затем — оболочка со страницей и переключателем профиля в навигации.
   */
  let {
    session,
    pathname,
    children,
    layoutState,
  }: { session: SessionState; pathname: string; children: Snippet; layoutState?: LayoutState } =
    $props();
</script>

{#if session.active === null}
  <ProfilePicker {session} />
{:else}
  <AppShell {pathname} {layoutState}>
    {#snippet account()}
      <ProfileSwitch {session} />
    {/snippet}
    {@render children()}
  </AppShell>
{/if}
