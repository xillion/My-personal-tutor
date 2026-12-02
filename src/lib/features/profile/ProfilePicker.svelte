<script lang="ts">
  import { Button, motion } from '#lib/ui/index.js';
  import { errorMessage } from '#lib/ipc/client.js';
  import { m } from '#lib/paraglide/messages.js';
  import Avatar from './Avatar.svelte';
  import ProfileCreateForm from './ProfileCreateForm.svelte';
  import { ProfilePickerState } from './profile-picker-state.svelte.js';
  import type { SessionState } from './session.svelte.js';

  /**
   * Полноэкранный выбор профиля (ADR-15: аватаркой, без пароля). Последний профиль предвыбран
   * (выделен и в фокусе), но вход — только явным нажатием.
   */
  let { session }: { session: SessionState } = $props();

  // svelte-ignore state_referenced_locally
  const picker = new ProfilePickerState(session);
  void picker.load();

  const card = $derived([
    'flex min-h-touch w-full flex-col items-center gap-2 rounded-card border-4 bg-surface-raised p-4 text-body-lg font-bold text-ink hover:bg-surface',
    !motion.reduced && 'transition-colors duration-150',
  ]);

  function focusOnMount(node: HTMLElement): void {
    node.focus();
  }
</script>

<main class="grid min-h-screen place-items-center p-6 font-reading text-ink">
  <div class="flex w-full max-w-3xl flex-col gap-6">
    {#if picker.status === 'loading'}
      <p role="status" class="text-body-lg">{m.profile_picker_loading()}</p>
    {:else if picker.status === 'failed'}
      <h1 class="text-title font-bold">{m.profile_picker_title()}</h1>
      <p role="alert" class="text-body-lg">
        {picker.loadError ? errorMessage(picker.loadError.code) : ''}
      </p>
      <div><Button onclick={() => picker.load()}>{m.profile_picker_retry()}</Button></div>
    {:else if picker.creating}
      <ProfileCreateForm {picker} />
    {:else}
      <h1 class="text-title font-bold">{m.profile_picker_title()}</h1>
      <ul
        aria-label={m.profile_picker_list()}
        class="grid grid-cols-[repeat(auto-fill,minmax(10rem,1fr))] gap-4"
      >
        {#each picker.profiles as profile, index (profile.id)}
          {@const preselected = profile.id === picker.preselectedId}
          {@const focused = picker.preselectedId === null ? index === 0 : preselected}
          <li>
            <button
              {@attach focused ? focusOnMount : undefined}
              type="button"
              data-testid="profile-option"
              data-preselected={preselected ? 'true' : undefined}
              class={[card, preselected ? 'border-accent' : 'border-transparent']}
              onclick={() => picker.choose(profile)}
            >
              <Avatar id={profile.avatar} size={96} />
              <span class="max-w-full break-words">{profile.displayName}</span>
            </button>
          </li>
        {/each}
        <li>
          <button
            type="button"
            data-testid="profile-add"
            class={[card, 'h-full justify-center border-dashed border-border']}
            onclick={() => {
              picker.openCreate();
            }}
          >
            <svg viewBox="0 0 24 24" width="48" height="48" aria-hidden="true" focusable="false">
              <path
                d="M12 5v14M5 12h14"
                fill="none"
                stroke="currentColor"
                stroke-width="2.5"
                stroke-linecap="round"
              />
            </svg>
            <span>{m.profile_add()}</span>
          </button>
        </li>
      </ul>
    {/if}
  </div>
</main>
