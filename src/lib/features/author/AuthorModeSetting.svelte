<script lang="ts">
  import { m } from '#lib/paraglide/messages.js';
  import { Button } from '#lib/ui/index.js';
  import { parentGate, type ParentGateState } from '#lib/features/parent-gate/gate-state.svelte.js';
  import ParentGate from '#lib/features/parent-gate/ParentGate.svelte';
  import { appRole, type AppRole, type AppRoleState } from './role.svelte.js';

  interface Props {
    role?: AppRoleState;
    gate?: ParentGateState;
  }

  let { role = appRole, gate = parentGate }: Props = $props();

  const id = $props.id();
  /** Показан ли шлюз (включение всегда спрашивает взрослого, если он ещё не разблокирован). */
  let gateVisible = $state(false);
  let failed = $state(false);

  async function save(next: AppRole): Promise<void> {
    failed = false;
    failed = !(await role.set(next));
  }

  async function enable(): Promise<void> {
    if (gate.unlocked) await save('author');
    else gateVisible = true;
  }

  async function confirm(): Promise<void> {
    await save('author');
    gateVisible = false;
  }
</script>

<section
  aria-labelledby={`${id}-title`}
  class="flex max-w-2xl flex-col gap-3 rounded-card border border-border bg-surface p-4 font-reading text-ink"
>
  <h2 id={`${id}-title`} class="text-title font-bold">{m.settings_author_title()}</h2>
  <p class="text-body text-ink-muted">{m.settings_author_description()}</p>

  {#if role.isAuthor}
    <p class="text-body font-bold">{m.settings_author_on()}</p>
    <Button
      variant="secondary"
      data-testid="author-mode-disable"
      onclick={() => {
        void save('student');
      }}
    >
      {m.settings_author_disable()}
    </Button>
  {:else}
    <Button
      data-testid="author-mode-enable"
      onclick={() => {
        void enable();
      }}
    >
      {m.settings_author_enable()}
    </Button>
    {#if gateVisible}
      <ParentGate {gate}>
        <Button
          data-testid="author-mode-confirm"
          onclick={() => {
            void confirm();
          }}
        >
          {m.settings_author_confirm()}
        </Button>
      </ParentGate>
    {/if}
  {/if}

  {#if failed}
    <p role="alert" class="text-body text-danger">{m.settings_author_save_failed()}</p>
  {/if}
</section>
