<script lang="ts">
  import { m } from '#lib/paraglide/messages.js';
  import type { LibraryCourseDto } from '#lib/ipc/client.js';
  import { Button, EmptyState } from '#lib/ui/index.js';
  import NavIcon from '#lib/features/shell/NavIcon.svelte';
  import CourseCard from './CourseCard.svelte';

  let { courses, onadd }: { courses: LibraryCourseDto[]; onadd: () => void } = $props();
</script>

{#if courses.length === 0}
  <EmptyState title={m.courses_empty_title()} description={m.courses_empty_description()}>
    {#snippet icon()}<NavIcon id="courses" />{/snippet}
    {#snippet action()}
      <Button size="lg" data-testid="library-add-empty" onclick={onadd}>{m.library_add()}</Button>
    {/snippet}
  </EmptyState>
{:else}
  <div class="grid gap-4 sm:grid-cols-2 xl:grid-cols-3">
    {#each courses as course (course.id)}
      <CourseCard {course} />
    {/each}
  </div>
{/if}
