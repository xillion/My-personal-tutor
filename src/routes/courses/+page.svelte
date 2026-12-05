<script lang="ts">
  import { m } from '#lib/paraglide/messages.js';
  import { errorMessage } from '#lib/ipc/client.js';
  import { Dialog, Button } from '#lib/ui/index.js';
  import ParentGate from '#lib/features/parent-gate/ParentGate.svelte';
  import { getSessionContext, hasSessionContext } from '#lib/features/profile/session.svelte.js';
  import {
    getLibraryContext,
    hasLibraryContext,
    LibraryState,
  } from '#lib/features/library/library-state.svelte.js';
  import CourseList from '#lib/features/library/CourseList.svelte';
  import ImportPanel from '#lib/features/library/ImportPanel.svelte';

  const libraryState = hasLibraryContext() ? getLibraryContext() : new LibraryState();
  // Страница тестируется и без `+layout.svelte`: без контекста сессии профиль не выбран.
  const sessionState = hasSessionContext() ? getSessionContext() : null;

  let importOpen = $state(false);

  const profileId = $derived(sessionState?.active?.id ?? null);

  $effect(() => {
    const id = profileId;
    if (id === null) return;
    void libraryState.load(id);
  });

  function openImport(): void {
    libraryState.resetImport();
    importOpen = true;
  }

  function closeImport(): void {
    importOpen = false;
  }
</script>

<div class="mb-6 flex flex-wrap items-center justify-between gap-3">
  <h1 class="font-reading text-title font-bold text-ink">{m.nav_courses()}</h1>
  <Button size="lg" data-testid="library-add" onclick={openImport}>{m.library_add()}</Button>
</div>

{#if libraryState.loadError !== null}
  <p role="alert" class="mb-4 rounded-control border border-danger/40 p-3 text-body text-ink">
    {errorMessage(libraryState.loadError)}
  </p>
{/if}

<CourseList courses={libraryState.courses} onadd={openImport} />

<Dialog bind:open={importOpen} title={m.library_import_title()}>
  <ParentGate>
    <ImportPanel state={libraryState} profileId={profileId ?? ''} onclose={closeImport} />
  </ParentGate>
</Dialog>
