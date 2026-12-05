<script lang="ts">
  // Тестовая обёртка маршрутов библиотеки: ставит общий контекст, который в приложении создаёт
  // `src/routes/+layout.svelte` (T-202).
  import CoursePage from '../routes/courses/[courseId]/+page.svelte';
  import CoursesPage from '../routes/courses/+page.svelte';
  import { LibraryState, setLibraryContext } from '#lib/features/library/library-state.svelte.js';
  import { SessionState, setSessionContext } from '#lib/features/profile/session.svelte.js';

  let {
    library,
    session,
    detail = false,
  }: { library: LibraryState; session: SessionState; detail?: boolean } = $props();

  // svelte-ignore state_referenced_locally
  setLibraryContext(library);
  // svelte-ignore state_referenced_locally
  setSessionContext(session);
</script>

{#if detail}
  <CoursePage />
{:else}
  <CoursesPage />
{/if}
