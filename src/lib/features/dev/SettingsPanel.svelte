<script lang="ts">
  import { m } from '#lib/paraglide/messages.js';
  import DevError from './DevError.svelte';
  import { SettingsState } from './profiles-state.svelte.js';
  import { buttonClass, inputClass } from './styles.js';

  const settings = new SettingsState();

  function onsubmit(event: SubmitEvent): void {
    event.preventDefault();
    void settings.save();
  }
</script>

<section aria-labelledby="dev-settings-title" class="flex flex-col gap-3">
  <h2 id="dev-settings-title" class="text-2xl font-bold">{m.dev_settings_title()}</h2>
  <form class="flex flex-col gap-3" {onsubmit}>
    <div class="flex flex-wrap gap-3">
      <label class="flex flex-col gap-1">
        {m.dev_settings_scope()}
        <input class={inputClass} bind:value={settings.scope} />
      </label>
      <label class="flex flex-col gap-1">
        {m.dev_settings_key()}
        <input class={inputClass} bind:value={settings.key} />
      </label>
    </div>
    <label class="flex flex-col gap-1">
      {m.dev_settings_value()}
      <textarea class="{inputClass} py-2 font-mono" rows="3" bind:value={settings.value}></textarea>
    </label>
    <div class="flex flex-wrap gap-3">
      <button type="submit" class={buttonClass} disabled={settings.busy}>
        {m.dev_settings_save()}
      </button>
      <button
        type="button"
        class={buttonClass}
        disabled={settings.busy}
        onclick={() => settings.load()}
      >
        {m.dev_settings_load()}
      </button>
    </div>
  </form>

  <div aria-live="polite" data-testid="settings-output">
    {#if settings.error?.kind === 'json'}
      <p role="alert">{m.dev_settings_invalid_json()}</p>
    {:else if settings.error?.kind === 'app'}
      <DevError error={settings.error.error} />
    {:else if settings.saved}
      <p>{m.dev_settings_saved()}</p>
    {/if}
    {#if settings.read === null}
      <p>{m.dev_settings_unset()}</p>
    {:else if settings.read !== undefined}
      <pre class="overflow-x-auto rounded-xl bg-white p-3 text-base"><code
          data-testid="settings-read">{settings.read}</code
        ></pre>
    {/if}
  </div>
</section>
