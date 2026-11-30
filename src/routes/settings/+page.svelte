<script lang="ts">
  import { EmptyState } from '#lib/ui/index.js';
  import { m } from '#lib/paraglide/messages.js';
  import NavIcon from '#lib/features/shell/NavIcon.svelte';
</script>

<h1 class="mb-6 font-reading text-title font-bold text-ink">{m.nav_settings()}</h1>
<EmptyState title={m.settings_empty_title()} description={m.settings_empty_description()}>
  {#snippet icon()}<NavIcon id="settings" />{/snippet}
</EmptyState>
