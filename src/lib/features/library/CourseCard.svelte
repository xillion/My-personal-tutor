<script lang="ts">
  import { resolve } from '$app/paths';
  import { getLocale } from '#lib/paraglide/runtime.js';
  import { m } from '#lib/paraglide/messages.js';
  import type { LibraryCourseDto } from '#lib/ipc/client.js';
  import { Card, ProgressBar } from '#lib/ui/index.js';
  import { pickText } from './localized.js';

  let { course }: { course: LibraryCourseDto } = $props();

  const title = $derived(pickText(course.title, getLocale(), [course.uiLang]));
  const done = $derived(course.lessons.filter((lesson) => lesson.status === 'completed').length);
  const total = $derived(course.lessons.length);
  const progressText = $derived(m.library_progress({ done, total }));

  function subjectLabel(subject: string): string {
    switch (subject) {
      case 'english':
        return m.library_subject_english();
      case 'math':
        return m.library_subject_math();
      default:
        return m.library_subject_other();
    }
  }
</script>

<a
  href={resolve('/courses/[courseId]', { courseId: course.id })}
  data-testid="course-card"
  data-course-id={course.id}
  class="block min-h-touch rounded-card focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus"
>
  <Card {title}>
    <p class="flex flex-wrap items-center gap-x-2 text-body text-ink-muted">
      <span>{subjectLabel(course.subject)}</span>
      <span aria-hidden="true">·</span>
      <span>{m.library_age({ min: course.ageMin, max: course.ageMax })}</span>
    </p>
    <div class="mt-4 flex flex-col gap-2">
      <ProgressBar value={done} max={total} label={progressText} />
      <p class="text-body text-ink-muted">{progressText}</p>
    </div>
  </Card>
</a>
