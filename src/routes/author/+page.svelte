<script lang="ts">
  import { resolve } from '$app/paths';
  import { m } from '#lib/paraglide/messages.js';

  const card =
    'flex min-h-touch flex-col gap-1 rounded-card border border-border bg-surface p-4 text-ink hover:bg-surface-raised focus-visible:outline-4 focus-visible:outline-accent';
</script>

<h1 class="mb-2 font-reading text-title font-bold text-ink">{m.author_title()}</h1>
<p class="mb-6 max-w-2xl font-reading text-body text-ink-muted">{m.author_intro()}</p>

<ul class="flex max-w-2xl flex-col gap-3">
  <li>
    <a href={resolve('/author/platform')} class={card}>
      <span class="font-reading text-body font-bold">{m.author_tool_platform_title()}</span>
      <span class="font-reading text-body text-ink-muted">{m.author_tool_platform_desc()}</span>
    </a>
  </li>
  <li>
    <a href={resolve('/author/ui')} class={card}>
      <span class="font-reading text-body font-bold">{m.author_tool_ui_title()}</span>
      <span class="font-reading text-body text-ink-muted">{m.author_tool_ui_desc()}</span>
    </a>
  </li>
  <!-- T-203: Курс из папки -->
</ul>
