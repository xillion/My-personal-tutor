<script lang="ts">
  import { getLocale } from '#lib/paraglide/runtime.js';
  import { m } from '#lib/paraglide/messages.js';
  import type { LibraryCourseDto } from '#lib/ipc/client.js';
  import { Button } from '#lib/ui/index.js';
  import type { LibraryState } from './library-state.svelte.js';
  import { pickText } from './localized.js';

  let {
    course,
    state,
    profileId,
    onclose,
    onremoved,
  }: {
    course: LibraryCourseDto;
    state: LibraryState;
    profileId: string;
    onclose: () => void;
    onremoved: () => void;
  } = $props();

  const title = $derived(pickText(course.title, getLocale(), [course.uiLang]));

  async function confirm(): Promise<void> {
    const removed = await state.remove(profileId, course.id);
    if (removed) onremoved();
    else onclose();
  }
</script>

<div class="flex flex-col gap-4">
  <p>{m.library_remove_confirm({ title })}</p>
  <div class="flex flex-wrap justify-end gap-3">
    <Button variant="secondary" size="lg" onclick={onclose}>{m.library_cancel()}</Button>
    {#if state.removing === course.id}
      <Button variant="danger" size="lg" disabled>{m.library_remove_yes()}</Button>
    {:else}
      <Button
        variant="danger"
        size="lg"
        data-testid="library-remove-confirm"
        onclick={() => {
          void confirm();
        }}
      >
        {m.library_remove_yes()}
      </Button>
    {/if}
  </div>
</div>
