<script lang="ts">
  import { onDestroy } from 'svelte';
  import { platformMediaBytes } from '#lib/ipc/client.js';
  import { m } from '#lib/paraglide/messages.js';
  import SpikeSection from './SpikeSection.svelte';
  import { getSpikes } from './spikes.svelte.js';
  import { BUTTON } from './ui.js';

  const { audio, karaoke } = getSpikes();
  const file = $derived(audio.media?.files.find((item) => item.name === 'speech.m4a'));
  const report = $derived(karaoke.report());
  const current = $derived(karaoke.current);
  const lag = $derived(report.lagMs);

  // Blob URL из байтов IPC, а не asset://: WebKitGTK не проигрывает <audio> по asset-протоколу
  // (MediaError 4, T-004.2), Blob работает на всех ОС стенда.
  let blobUrl: string | null = null;

  async function source(): Promise<string | null> {
    if (blobUrl !== null) return blobUrl;
    if (file === undefined) return null;
    const result = await platformMediaBytes(file.name);
    if (!result.ok) return null;
    blobUrl = URL.createObjectURL(new Blob([result.data], { type: file.mime }));
    return blobUrl;
  }

  function play(): void {
    void source()
      .then((src) => (src === null ? undefined : karaoke.start(src)))
      .catch(() => {
        karaoke.stop();
      });
  }

  onDestroy(() => {
    if (blobUrl !== null) URL.revokeObjectURL(blobUrl);
  });
</script>

<SpikeSection id="spike-karaoke" title={m.spike_karaoke_title()} result={() => karaoke.report()}>
  <p>{m.spike_karaoke_hint()}</p>
  <div class="flex flex-wrap gap-2">
    <button
      type="button"
      class={BUTTON}
      disabled={file === undefined || karaoke.playing}
      onclick={play}
    >
      {m.spike_karaoke_play()}
    </button>
    <button
      type="button"
      class={BUTTON}
      disabled={!karaoke.playing}
      onclick={() => {
        karaoke.stop();
      }}
    >
      {m.spike_karaoke_stop()}
    </button>
  </div>
  {#if file === undefined}
    <p>{m.spike_karaoke_need_media()}</p>
  {/if}
  <p class="text-xl leading-relaxed">
    {#each karaoke.doc.tokens as token, index (index)}
      {#if token.kind === 'word'}
        <button
          type="button"
          aria-pressed={token.index === current}
          class="rounded px-0.5 {token.index === current
            ? 'bg-accent text-surface'
            : 'hover:bg-surface'}"
          onclick={() => {
            karaoke.seek(token.index);
          }}
        >
          {token.text}
        </button>
      {:else}{token.text}{/if}
    {/each}
  </p>
  <p aria-live="polite">
    {m.spike_karaoke_summary({
      changes: report.changes,
      p50: lag.p50 ?? '-',
      p95: lag.p95 ?? '-',
      max: lag.max ?? '-',
    })}
  </p>
  <p>
    {m.spike_karaoke_coverage({
      matched: report.coverage.matched,
      total: report.coverage.total,
    })}
  </p>
</SpikeSection>
