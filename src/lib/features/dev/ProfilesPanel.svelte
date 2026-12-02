<script lang="ts">
  import { m } from '#lib/paraglide/messages.js';
  import DevError from './DevError.svelte';
  import { UI_LEVELS } from '../profile/profile-picker-state.svelte.js';
  import { ProfilesState } from './profiles-state.svelte.js';
  import { buttonClass, inputClass } from './styles.js';
  import type { UiLevelDto } from '#lib/ipc/client.js';

  const profiles = new ProfilesState();
  void profiles.load();

  const levelLabel: Record<UiLevelDto, () => string> = {
    junior: m.dev_level_junior,
    middle: m.dev_level_middle,
    senior: m.dev_level_senior,
  };

  function oncreate(event: SubmitEvent): void {
    event.preventDefault();
    void profiles.create();
  }
</script>

<section aria-labelledby="dev-profiles-title" class="flex flex-col gap-3">
  <h2 id="dev-profiles-title" class="text-2xl font-bold">{m.dev_profiles_title()}</h2>

  {#if !profiles.loaded}
    <p>{m.dev_loading()}</p>
  {:else if profiles.profiles.length === 0}
    <p>{m.dev_profiles_empty()}</p>
  {:else}
    <ul class="flex flex-col gap-3" aria-label={m.dev_profiles_list()}>
      {#each profiles.profiles as profile (profile.id)}
        <li class="flex flex-wrap items-end gap-3" data-testid="profile-row">
          <label class="flex flex-col gap-1">
            {m.dev_profiles_name_of({ avatar: profile.avatar, level: profile.uiLevel })}
            <input class={inputClass} bind:value={profiles.drafts[profile.id]} />
          </label>
          <button
            type="button"
            class={buttonClass}
            disabled={profiles.busy}
            onclick={() => profiles.rename(profile.id)}
          >
            {m.dev_profiles_rename()}
          </button>
          <button
            type="button"
            class={buttonClass}
            disabled={profiles.busy}
            onclick={() => profiles.archive(profile.id)}
          >
            {m.dev_profiles_archive()}
          </button>
        </li>
      {/each}
    </ul>
  {/if}

  <form class="flex flex-wrap items-end gap-3" onsubmit={oncreate}>
    <label class="flex flex-col gap-1">
      {m.dev_profiles_new_name()}
      <input class={inputClass} bind:value={profiles.newName} />
    </label>
    <label class="flex flex-col gap-1">
      {m.dev_profiles_avatar()}
      <input class={inputClass} bind:value={profiles.newAvatar} />
    </label>
    <label class="flex flex-col gap-1">
      {m.dev_profiles_level()}
      <select class={inputClass} bind:value={profiles.newLevel}>
        {#each UI_LEVELS as level (level)}
          <option value={level}>{levelLabel[level]()}</option>
        {/each}
      </select>
    </label>
    <button type="submit" class={buttonClass} disabled={profiles.busy}>
      {m.dev_profiles_create()}
    </button>
  </form>

  <div aria-live="polite" data-testid="profiles-output">
    {#if profiles.error !== null}
      <DevError error={profiles.error} />
    {/if}
  </div>
</section>
