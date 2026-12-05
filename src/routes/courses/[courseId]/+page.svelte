<script lang="ts">
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { page } from '$app/state';
  import { getLocale } from '#lib/paraglide/runtime.js';
  import { m } from '#lib/paraglide/messages.js';
  import { errorMessage } from '#lib/ipc/client.js';
  import { Button, Dialog, EmptyState } from '#lib/ui/index.js';
  import ParentGate from '#lib/features/parent-gate/ParentGate.svelte';
  import { getSessionContext, hasSessionContext } from '#lib/features/profile/session.svelte.js';
  import {
    getLibraryContext,
    hasLibraryContext,
    LibraryState,
  } from '#lib/features/library/library-state.svelte.js';
  import LessonList from '#lib/features/library/LessonList.svelte';
  import RemoveCourseDialog from '#lib/features/library/RemoveCourseDialog.svelte';
  import { pickText } from '#lib/features/library/localized.js';

  const { courseId } = page.params;
  const libraryState = hasLibraryContext() ? getLibraryContext() : new LibraryState();
  const sessionState = hasSessionContext() ? getSessionContext() : null;
  const profileId = $derived(sessionState?.active?.id ?? null);

  const course = $derived(courseId === undefined ? undefined : libraryState.course(courseId));
  const title = $derived(
    course === undefined ? '' : pickText(course.title, getLocale(), [course.uiLang]),
  );
  const voices = $derived(
    (course?.ttsVoices ?? []).filter((voice) => voice.attribution.trim() !== ''),
  );

  let removeOpen = $state(false);

  // Прямой заход по URL не имеет списка в памяти — перечитываем его при открытии страницы.
  $effect(() => {
    const id = profileId;
    if (id === null) return;
    void libraryState.load(id);
  });

  function onRemoved(): void {
    removeOpen = false;
    void goto(resolve('/courses'));
  }
</script>

{#if course !== undefined}
  <h1 class="mb-6 font-reading text-title font-bold text-ink">{title}</h1>

  {#if libraryState.loadError !== null}
    <p role="alert" class="mb-4 rounded-control border border-danger/40 p-3 text-body text-ink">
      {errorMessage(libraryState.loadError)}
    </p>
  {/if}

  <LessonList lessons={course.lessons} uiLang={course.uiLang} />

  <section class="mt-6">
    <h2 class="mb-2 font-reading text-title font-bold text-ink">{m.library_authors()}</h2>
    <ul class="flex flex-col gap-1 text-body">
      {#each course.authors as author (author)}
        <li>{author}</li>
      {/each}
    </ul>
  </section>

  <section class="mt-6">
    <h2 class="mb-2 font-reading text-title font-bold text-ink">{m.library_license()}</h2>
    <p class="text-body">{course.license}</p>
  </section>

  {#if voices.length > 0}
    <section class="mt-6">
      <h2 class="mb-2 font-reading text-title font-bold text-ink">{m.library_voices()}</h2>
      <ul class="flex flex-col gap-2 text-body text-ink-muted">
        {#each voices as voice (voice.id)}
          <li>{voice.attribution}</li>
        {/each}
      </ul>
    </section>
  {/if}

  <div class="mt-8">
    <Button
      variant="danger"
      size="lg"
      data-testid="library-remove"
      onclick={() => {
        removeOpen = true;
      }}
    >
      {m.library_remove()}
    </Button>
  </div>

  <Dialog bind:open={removeOpen} title={m.library_remove()}>
    <ParentGate>
      <RemoveCourseDialog
        {course}
        state={libraryState}
        profileId={profileId ?? ''}
        onclose={() => {
          removeOpen = false;
        }}
        onremoved={onRemoved}
      />
    </ParentGate>
  </Dialog>
{:else if !libraryState.loading}
  <EmptyState title={m.library_course_missing()}>
    {#snippet action()}
      <a
        href={resolve('/courses')}
        class="inline-flex min-h-touch items-center rounded-control px-4 text-body font-bold text-ink hover:bg-surface"
      >
        {m.library_back()}
      </a>
    {/snippet}
  </EmptyState>
{/if}
