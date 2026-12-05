<script lang="ts">
  import { getLocale } from '#lib/paraglide/runtime.js';
  import { m } from '#lib/paraglide/messages.js';
  import type { LibraryLessonDto } from '#lib/ipc/client.js';
  import { pickText } from './localized.js';

  let { lessons, uiLang }: { lessons: LibraryLessonDto[]; uiLang?: string } = $props();

  const id = $props.id();

  const STATUS_ICONS: Record<LibraryLessonDto['status'], string> = {
    new: '○',
    started: '◐',
    completed: '✓',
  };

  function statusLabel(status: LibraryLessonDto['status']): string {
    switch (status) {
      case 'new':
        return m.lesson_status_new();
      case 'started':
        return m.lesson_status_started();
      case 'completed':
        return m.lesson_status_completed();
      default: {
        const exhaustive: never = status;
        return exhaustive;
      }
    }
  }
</script>

<section aria-labelledby={`${id}-title`}>
  <h2 id={`${id}-title`} class="mb-3 font-reading text-title font-bold text-ink">
    {m.library_lessons()}
  </h2>
  <ol class="flex flex-col gap-2">
    {#each lessons as lesson (lesson.id)}
      <li
        data-testid="lesson-row"
        data-lesson-id={lesson.id}
        class="flex min-h-touch items-center gap-3 rounded-control border border-border bg-surface-raised px-4 py-2 font-reading text-ink"
      >
        <span aria-hidden="true" class="w-6 text-center text-title">
          {STATUS_ICONS[lesson.status]}
        </span>
        <span class="min-w-0 flex-1 text-body">
          {pickText(lesson.title, getLocale(), uiLang === undefined ? [] : [uiLang])}
        </span>
        <span class="text-body text-ink-muted">{statusLabel(lesson.status)}</span>
      </li>
    {/each}
  </ol>
</section>
