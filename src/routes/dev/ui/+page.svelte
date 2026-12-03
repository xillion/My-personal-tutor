<script lang="ts">
  import {
    Button,
    Card,
    Dialog,
    EmptyState,
    IconButton,
    Popover,
    ProgressBar,
    Sheet,
    Toast,
    motion,
  } from '#lib/ui/index.js';
  import { m } from '#lib/paraglide/messages.js';

  let font = $state('default');
  let palette = $state('default');
  let contrast = $state('default');
  let motionMode = $state('system');

  let dialogOpen = $state(false);
  let popoverOpen = $state(false);

  $effect(() => {
    const html = document.documentElement;
    if (font === 'dyslexic') html.setAttribute('data-font', 'dyslexic');
    else html.removeAttribute('data-font');
    if (palette === 'cb') html.setAttribute('data-palette', 'cb');
    else html.removeAttribute('data-palette');
    if (contrast === 'high') html.setAttribute('data-contrast', 'high');
    else html.removeAttribute('data-contrast');
    if (motionMode === 'reduced' || motionMode === 'full') motion.set(motionMode);
    else motion.set('system');
  });

  const sectionTitle = 'text-2xl font-bold font-reading';
  const section = 'flex flex-col gap-3 rounded-card border border-border bg-surface p-4';
</script>

<!-- Условие — литералы сборки, а не devPageEnabled(): так в релизе разметка вырезается целиком. -->
{#if import.meta.env.DEV || import.meta.env.VITE_MPT_E2E === '1'}
  <main class="mx-auto flex max-w-4xl flex-col gap-8 p-6 font-reading text-ink">
    <h1 class="text-4xl font-bold">{m.dev_ui_title()}</h1>

    <section class={section} aria-label={m.dev_ui_title()}>
      <div class="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-4">
        <label class="flex flex-col gap-1 text-body">
          {m.dev_ui_font()}
          <select
            class="min-h-touch rounded-control border border-border bg-surface-raised px-3"
            bind:value={font}
          >
            <option value="default">{m.dev_ui_font_default()}</option>
            <option value="dyslexic">{m.dev_ui_font_dyslexic()}</option>
          </select>
        </label>
        <label class="flex flex-col gap-1 text-body">
          {m.dev_ui_palette()}
          <select
            class="min-h-touch rounded-control border border-border bg-surface-raised px-3"
            bind:value={palette}
          >
            <option value="default">{m.dev_ui_palette_default()}</option>
            <option value="cb">{m.dev_ui_palette_cb()}</option>
          </select>
        </label>
        <label class="flex flex-col gap-1 text-body">
          {m.dev_ui_contrast()}
          <select
            class="min-h-touch rounded-control border border-border bg-surface-raised px-3"
            bind:value={contrast}
          >
            <option value="default">{m.dev_ui_contrast_default()}</option>
            <option value="high">{m.dev_ui_contrast_high()}</option>
          </select>
        </label>
        <label class="flex flex-col gap-1 text-body">
          {m.dev_ui_motion()}
          <select
            class="min-h-touch rounded-control border border-border bg-surface-raised px-3"
            bind:value={motionMode}
          >
            <option value="system">{m.dev_ui_motion_system()}</option>
            <option value="reduced">{m.dev_ui_motion_reduced()}</option>
            <option value="full">{m.dev_ui_motion_full()}</option>
          </select>
        </label>
      </div>
    </section>

    <section class={section} data-testid="dev-ui-buttons">
      <h2 class={sectionTitle}>{m.dev_ui_buttons()}</h2>
      <div class="flex flex-wrap items-center gap-3">
        <Button onclick={() => undefined}>{m.dev_ui_button_primary()}</Button>
        <Button variant="secondary">{m.dev_ui_button_secondary()}</Button>
        <Button variant="ghost">{m.dev_ui_button_ghost()}</Button>
        <Button variant="danger">{m.dev_ui_button_danger()}</Button>
        <Button disabled>{m.dev_ui_button_disabled()}</Button>
        <Button size="lg">{m.dev_ui_button_lg()}</Button>
      </div>
    </section>

    <section class={section} data-testid="dev-ui-icon-buttons">
      <h2 class={sectionTitle}>{m.dev_ui_icon_buttons()}</h2>
      <div class="flex flex-wrap items-center gap-3">
        <IconButton label={m.dev_ui_icon_search()} variant="primary">
          {#snippet icon()}<span aria-hidden="true">★</span>{/snippet}
        </IconButton>
        <IconButton label={m.dev_ui_icon_search()}>
          {#snippet icon()}<span aria-hidden="true">★</span>{/snippet}
        </IconButton>
        <IconButton label={m.dev_ui_icon_search()} variant="ghost">
          {#snippet icon()}<span aria-hidden="true">★</span>{/snippet}
        </IconButton>
        <IconButton label={m.dev_ui_icon_search()} variant="danger">
          {#snippet icon()}<span aria-hidden="true">★</span>{/snippet}
        </IconButton>
        <IconButton label={m.dev_ui_icon_search()} disabled>
          {#snippet icon()}<span aria-hidden="true">★</span>{/snippet}
        </IconButton>
      </div>
    </section>

    <section class={section}>
      <h2 class={sectionTitle}>{m.dev_ui_cards()}</h2>
      <Card title={m.dev_ui_card_title()}>
        <p class="text-body">{m.dev_ui_card_body()}</p>
        {#snippet footer()}<span class="text-body text-ink-muted">
            {m.dev_ui_card_footer()}
          </span>{/snippet}
      </Card>
    </section>

    <section class={section}>
      <h2 class={sectionTitle}>{m.dev_ui_progress()}</h2>
      <ProgressBar value={42} label={m.dev_ui_progress_label()} />
    </section>

    <section class={section}>
      <h2 class={sectionTitle}>{m.dev_ui_empty()}</h2>
      <EmptyState title={m.dev_ui_empty_title()} description={m.dev_ui_empty_description()}>
        {#snippet icon()}<span aria-hidden="true">📚</span>{/snippet}
        {#snippet action()}<Button>{m.dev_ui_button_primary()}</Button>{/snippet}
      </EmptyState>
    </section>

    <section class={section}>
      <h2 class={sectionTitle}>{m.dev_ui_toast()}</h2>
      <div class="flex flex-col gap-3">
        <Toast message={m.dev_ui_toast_info()} onclose={() => undefined} />
        <Toast message={m.dev_ui_toast_success()} kind="success" onclose={() => undefined} />
        <Toast message={m.dev_ui_toast_error()} kind="error" onclose={() => undefined} />
      </div>
    </section>

    <section class={section}>
      <h2 class={sectionTitle}>{m.dev_ui_dialog()}</h2>
      <div class="flex flex-wrap gap-3">
        <Dialog
          bind:open={dialogOpen}
          title={m.dev_ui_dialog_title()}
          description={m.dev_ui_dialog_description()}
          trigger={dialogTrigger}
        >
          <p>{m.dev_ui_dialog_body()}</p>
          {#snippet footer()}
            <Button onclick={() => (dialogOpen = false)}>{m.dev_ui_dialog_footer()}</Button>
          {/snippet}
        </Dialog>
      </div>
    </section>

    <section class={section}>
      <h2 class={sectionTitle}>{m.dev_ui_sheet()}</h2>
      <div class="flex flex-wrap gap-3">
        <Sheet
          side="bottom"
          title={m.dev_ui_sheet_title()}
          description={m.dev_ui_sheet_description()}
          trigger={sheetBottomTrigger}
        >
          <p>{m.dev_ui_sheet_body()}</p>
        </Sheet>
        <Sheet
          side="right"
          title={m.dev_ui_sheet_title()}
          description={m.dev_ui_sheet_description()}
          trigger={sheetRightTrigger}
        >
          <p>{m.dev_ui_sheet_body()}</p>
        </Sheet>
      </div>
    </section>

    <section class={section}>
      <h2 class={sectionTitle}>{m.dev_ui_popover()}</h2>
      <div class="flex flex-wrap gap-3">
        <Popover bind:open={popoverOpen} label={m.dev_ui_popover_label()} trigger={popoverTrigger}>
          <p class="text-body">{m.dev_ui_popover_body()}</p>
        </Popover>
      </div>
    </section>
  </main>
{/if}

{#snippet dialogTrigger({ props }: { props: Record<string, unknown> })}
  <Button {...props}>{m.dev_ui_open_dialog()}</Button>
{/snippet}

{#snippet sheetBottomTrigger({ props }: { props: Record<string, unknown> })}
  <Button {...props}>{m.dev_ui_open_sheet_bottom()}</Button>
{/snippet}

{#snippet sheetRightTrigger({ props }: { props: Record<string, unknown> })}
  <Button {...props}>{m.dev_ui_open_sheet_right()}</Button>
{/snippet}

{#snippet popoverTrigger({ props }: { props: Record<string, unknown> })}
  <Button {...props}>{m.dev_ui_open_popover()}</Button>
{/snippet}
