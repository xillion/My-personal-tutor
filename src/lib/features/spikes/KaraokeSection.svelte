<script lang="ts">
  import { mediaSrc } from '#lib/ipc/client.js';
  import { m } from '#lib/paraglide/messages.js';
  import SpikeSection from './SpikeSection.svelte';
  import { getSpikes } from './spikes.svelte.js';
  import { BUTTON } from './ui.js';

  const { audio, karaoke } = getSpikes();
  const file = $derived(audio.media?.files.find((item) => item.name === 'speech.m4a'));
  const report = $derived(karaoke.report());
  const current = $derived(karaoke.current);
  const lag = $derived(report.lagMs);

  function play(): void {
    if (file === undefined) return;
    void karaoke.start(mediaSrc(file.path)).catch(() => {
      karaoke.stop();
    });
  }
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
