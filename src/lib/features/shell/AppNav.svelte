<script lang="ts">
  import type { Snippet } from 'svelte';
  import { resolve } from '$app/paths';
  import { motion } from '#lib/ui/index.js';
  import { m } from '#lib/paraglide/messages.js';
  import { appRole } from '#lib/features/author/role.svelte.js';
  import type { NavLayout } from './layout.svelte.js';
  import { isActive, navItems } from './nav.js';
  import NavIcon from './NavIcon.svelte';

  /**
   * Основная навигация. Пункты — обычные ссылки: Tab обходит их по порядку, Enter переходит,
   * маршрутизацию делает клиентский роутер SvelteKit. Иконка всегда с подписью (ADR-15).
   */
  let {
    pathname,
    layout,
    account,
  }: { pathname: string; layout: NavLayout; account?: Snippet | undefined } = $props();

  // Синглтон роли: `isAuthor` — `$state` внутри класса, поэтому меню перерисовывается.
  const items = $derived(navItems(appRole.isAuthor));
</script>

<nav
  aria-label={m.nav_label()}
  data-layout={layout}
  class={[
    'border-border bg-surface-raised font-reading',
    layout === 'side'
      ? 'sticky top-0 h-screen w-56 shrink-0 border-r p-3'
      : 'fixed inset-x-0 bottom-0 z-10 border-t px-2 pt-1 pb-[max(0.25rem,env(safe-area-inset-bottom))]',
  ]}
>
  {#if account && layout === 'side'}
    <div class="mb-3 border-b border-border pb-3">{@render account()}</div>
  {/if}
  <ul class={layout === 'side' ? 'flex flex-col gap-2' : 'flex justify-around gap-1'}>
    {#each items as item (item.id)}
      {@const active = isActive(item.path, pathname)}
      <li class={layout === 'bottom' ? 'flex-1' : undefined}>
        <a
          href={resolve(item.path)}
          aria-current={active ? 'page' : undefined}
          class={[
            'flex min-h-touch items-center rounded-control font-bold',
            layout === 'side'
              ? 'gap-3 px-4 py-2 text-body'
              : 'min-w-touch flex-col justify-center gap-0.5 px-1 py-1 text-lg leading-tight',
            active ? 'bg-accent text-accent-ink' : 'text-ink hover:bg-surface',
            !motion.reduced && 'transition-colors duration-150',
          ]}
        >
          <NavIcon id={item.id} />
          <span>{item.label()}</span>
        </a>
      </li>
    {/each}
    {#if account && layout === 'bottom'}
      <li class="flex-1">{@render account()}</li>
    {/if}
  </ul>
</nav>
