<script lang="ts">
  import type { Snippet } from 'svelte';
  import AppNav from './AppNav.svelte';
  import { LayoutState, setLayoutState } from './layout.svelte.js';

  /**
   * Оболочка приложения: навигация + область страницы. `pathname` передаёт `+layout.svelte`
   * (из `page` в `$app/state`), чтобы компонент тестировался без роутера SvelteKit.
   */
  let {
    pathname,
    children,
    layoutState = new LayoutState(),
    account,
  }: {
    pathname: string;
    children: Snippet;
    layoutState?: LayoutState;
    /** Блок активного профиля в навигации (T-005.3); без него навигация только из пунктов. */
    account?: Snippet;
  } = $props();

  // Экземпляр раскладки задаётся один раз при создании оболочки (в тестах — с мок-matchMedia).
  // svelte-ignore state_referenced_locally
  const layout = layoutState;
  setLayoutState(layout);
  $effect(() => layout.listen());
</script>

<div
  class={layout.layout === 'side' ? 'flex min-h-screen' : 'min-h-screen'}
  data-testid="app-shell"
>
  {#if layout.layout === 'side'}
    <AppNav {pathname} layout="side" {account} />
  {/if}
  <main class={['min-w-0 flex-1 p-6', layout.layout === 'bottom' && 'pb-28']}>
    {@render children()}
  </main>
  {#if layout.layout === 'bottom'}
    <AppNav {pathname} layout="bottom" {account} />
  {/if}
</div>
