<script lang="ts">
  import { motion } from './motion.svelte.js';

  interface Props {
    value: number;
    max?: number;
    label: string;
  }

  let { value, max = 100, label }: Props = $props();

  /** `max <= 0` или не-число → 100; NaN value → 0. */
  const effectiveMax = $derived(Number.isFinite(max) && max > 0 ? max : 100);
  const safeValue = $derived(Number.isNaN(value) ? 0 : value);
  const clamped = $derived(Math.min(Math.max(safeValue, 0), effectiveMax));
  const percent = $derived((clamped / effectiveMax) * 100);
</script>

<div
  role="progressbar"
  aria-valuemin={0}
  aria-valuemax={effectiveMax}
  aria-valuenow={clamped}
  aria-label={label}
  class="h-3 w-full overflow-hidden rounded-control bg-surface"
>
  <div
    class={[
      'h-full rounded-control bg-accent',
      !motion.reduced && 'transition-[width] duration-150',
    ]}
    style={`width: ${percent}%`}
  ></div>
</div>
