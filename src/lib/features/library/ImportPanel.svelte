<script lang="ts">
  import { getLocale } from '#lib/paraglide/runtime.js';
  import { m } from '#lib/paraglide/messages.js';
  import { errorMessage, type ImportProgressDto, type ImportResultDto } from '#lib/ipc/client.js';
  import { Button, ProgressBar } from '#lib/ui/index.js';
  import type { LibraryState } from './library-state.svelte.js';
  import { pickText } from './localized.js';

  let {
    state,
    profileId,
    onclose,
  }: { state: LibraryState; profileId: string; onclose: () => void } = $props();

  function phaseLabel(phase: ImportProgressDto['phase']): string {
    switch (phase) {
      case 'checking':
        return m.library_phase_checking();
      case 'extracting':
        return m.library_phase_extracting();
      case 'verifying':
        return m.library_phase_verifying();
      case 'installing':
        return m.library_phase_installing();
    }
  }

  function outcomeMessage(result: ImportResultDto): string {
    const title = pickText(result.course.title, getLocale(), [result.course.uiLang]);
    switch (result.outcome) {
      case 'installed':
        return m.library_import_installed({ title });
      case 'updated':
        return m.library_import_updated({ title });
      case 'unchanged':
        return m.library_import_unchanged({ title });
    }
  }

  function pick(): void {
    void state.importCourse(profileId, m.library_dialog_title(), m.library_filter_name());
  }

  function finish(): void {
    state.resetImport();
    onclose();
  }
</script>

<div aria-live="polite">
  {#if state.importStage.kind === 'idle' || state.importStage.kind === 'picking'}
    <Button
      size="lg"
      data-testid="library-pick"
      disabled={state.importStage.kind === 'picking'}
      onclick={pick}
    >
      {m.library_pick()}
    </Button>
  {:else if state.importStage.kind === 'importing'}
    {@const progress = state.importStage.progress}
    <div data-testid="library-import-progress" class="flex flex-col gap-3">
      {#if progress !== null && progress.total > 0}
        <ProgressBar
          value={progress.done}
          max={progress.total}
          label={phaseLabel(progress.phase)}
        />
        <p class="text-body text-ink-muted">
          {progress.done} / {progress.total}
        </p>
      {:else}
        <ProgressBar
          value={0}
          label={progress === null ? m.library_phase_checking() : phaseLabel(progress.phase)}
        />
      {/if}
      <p class="text-body font-bold">
        {progress === null ? m.library_phase_checking() : phaseLabel(progress.phase)}
      </p>
    </div>
  {:else if state.importStage.kind === 'done'}
    <div data-testid="library-import-done" class="flex flex-col gap-4">
      <p class="text-body">{outcomeMessage(state.importStage.result)}</p>
      <Button size="lg" data-testid="library-done" onclick={finish}>{m.library_done()}</Button>
    </div>
  {:else}
    <div data-testid="library-import-error" class="flex flex-col gap-4">
      <p role="alert" class="text-body text-danger">{errorMessage(state.importStage.code)}</p>
      <Button size="lg" data-testid="library-import-again" onclick={pick}>
        {m.library_import_again()}
      </Button>
    </div>
  {/if}
</div>
