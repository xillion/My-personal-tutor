<script lang="ts">
  import { motion } from '#lib/ui/index.js';
  import { m } from '#lib/paraglide/messages.js';
  import { getLayoutState } from '../shell/layout.svelte.js';
  import Avatar from './Avatar.svelte';
  import type { SessionState } from './session.svelte.js';

  /**
   * Активный профиль в навигации: аватар и имя. Нажатие снимает профиль — снова показывается
   * экран выбора. Раскладку берёт из контекста оболочки: в нижней панели — компактный вид.
   */
  let { session }: { session: SessionState } = $props();
  const layout = getLayoutState();
</script>

{#if session.active}
  {@const compact = layout.layout === 'bottom'}
  <button
    type="button"
    data-testid="profile-switch"
    aria-label={m.profile_switch({ name: session.active.displayName })}
    class={[
      'flex min-h-touch min-w-touch items-center rounded-control font-reading font-bold text-ink hover:bg-surface',
      compact
        ? 'h-full flex-col justify-center gap-0.5 px-1 py-1 text-lg leading-tight'
        : 'w-full gap-3 px-3 py-2 text-body',
      !motion.reduced && 'transition-colors duration-150',
    ]}
    onclick={() => {
      session.clear();
    }}
  >
    <Avatar id={session.active.avatar} size={compact ? 32 : 40} />
    <span class={compact ? 'max-w-20 truncate' : 'min-w-0 truncate'}>
      {session.active.displayName}
    </span>
  </button>
{/if}
