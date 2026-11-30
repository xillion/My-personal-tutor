<script lang="ts">
  import { errorMessage, type AppError } from '#lib/ipc/client.js';
  import { m } from '#lib/paraglide/messages.js';

  let { error }: { error: AppError } = $props();
</script>

<p role="alert">
  {errorMessage(error.code)}
  <code class="text-base opacity-70">{m.dev_error_code({ code: error.code })}</code>
</p>
