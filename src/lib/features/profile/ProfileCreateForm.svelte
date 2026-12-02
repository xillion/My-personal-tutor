<script lang="ts">
  import { Button, motion } from '#lib/ui/index.js';
  import { m } from '#lib/paraglide/messages.js';
  import Avatar from './Avatar.svelte';
  import { AVATARS } from './avatars.js';
  import {
    NAME_MAX_CHARS,
    UI_LEVELS,
    profileErrorText,
    type ProfilePickerState,
  } from './profile-picker-state.svelte.js';

  /** Форма создания профиля: имя, аватар (радиогруппа картинок), уровень UI. */
  let { picker }: { picker: ProfilePickerState } = $props();
  const id = $props.id();

  const levelLabel = {
    junior: () => m.profile_level_junior(),
    middle: () => m.profile_level_middle(),
    senior: () => m.profile_level_senior(),
  } as const;

  const nameError = $derived(picker.createError?.code === 'profile.invalid_name');
  const errorText = $derived(picker.createError ? profileErrorText(picker.createError) : '');

  /** Карточка-вариант радиогруппы: рамка у выбранного, кольцо фокуса у сфокусированного. */
  const option = $derived([
    'flex min-h-touch min-w-touch cursor-pointer items-center justify-center rounded-card border-4 border-transparent bg-surface-raised',
    'has-checked:border-accent has-focus-visible:outline-solid has-focus-visible:outline-[length:var(--focus-width)] has-focus-visible:outline-focus has-focus-visible:outline-offset-2',
    !motion.reduced && 'transition-colors duration-150',
  ]);

  function onsubmit(event: SubmitEvent): void {
    event.preventDefault();
    void picker.create();
  }

  function focusOnMount(node: HTMLElement): void {
    node.focus();
  }
</script>

<form class="flex flex-col gap-6" data-testid="profile-create-form" {onsubmit}>
  <h1 class="text-title font-bold">{m.profile_create_title()}</h1>

  <div class="flex flex-col gap-2">
    <label for={`${id}-name`} class="text-body-lg font-bold">{m.profile_create_name()}</label>
    <!-- `maxlength` считает единицы UTF-16, а Rust — символы (`char`): имя из эмодзи
         обрезается раньше 40 символов. Точную проверку делает Rust (KI-029). -->
    <input
      {@attach focusOnMount}
      id={`${id}-name`}
      name="displayName"
      type="text"
      autocomplete="off"
      required
      maxlength={NAME_MAX_CHARS}
      bind:value={picker.name}
      aria-invalid={nameError ? 'true' : undefined}
      aria-describedby={nameError ? `${id}-error` : undefined}
      class="min-h-touch rounded-control border-2 border-border bg-surface-raised px-4 text-body-lg"
    />
    {#if nameError}
      <p id={`${id}-error`} role="alert" class="text-body text-ink">{errorText}</p>
    {/if}
  </div>

  <fieldset class="flex flex-col gap-2">
    <legend class="mb-2 text-body-lg font-bold">{m.profile_create_avatar()}</legend>
    <div class="flex flex-wrap gap-3">
      {#each AVATARS as avatar (avatar.id)}
        <label class={[option, 'p-1']} data-testid="avatar-option">
          <input
            type="radio"
            name="avatar"
            value={avatar.id}
            bind:group={picker.avatar}
            class="sr-only"
          />
          <Avatar id={avatar.id} size={64} />
          <span class="sr-only">{avatar.label()}</span>
        </label>
      {/each}
    </div>
  </fieldset>

  <fieldset class="flex flex-col gap-2">
    <legend class="mb-2 text-body-lg font-bold">{m.profile_create_level()}</legend>
    <div class="flex flex-wrap gap-3">
      {#each UI_LEVELS as level (level)}
        <label class={[option, 'px-5 text-body font-bold']}>
          <input
            type="radio"
            name="uiLevel"
            value={level}
            bind:group={picker.uiLevel}
            class="sr-only"
          />
          {levelLabel[level]()}
        </label>
      {/each}
    </div>
  </fieldset>

  <div class="flex flex-wrap items-center gap-3">
    <Button type="submit" size="lg" disabled={picker.busy}>{m.profile_create_submit()}</Button>
    {#if picker.canCancelCreate}
      <Button
        variant="secondary"
        size="lg"
        onclick={() => {
          picker.cancelCreate();
        }}
      >
        {m.profile_create_cancel()}
      </Button>
    {/if}
  </div>
  {#if picker.createError && !nameError}
    <p role="alert" class="text-body text-ink">{errorText}</p>
  {/if}
</form>
