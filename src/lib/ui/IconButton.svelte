<script lang="ts">
  import type { Snippet } from 'svelte';
  import { motion } from './motion.svelte.js';

  interface Props {
    label: string;
    icon: Snippet;
    variant?: 'primary' | 'secondary' | 'ghost' | 'danger';
    disabled?: boolean;
    onclick?: (e: MouseEvent) => void;
  }

  let { label, icon, variant = 'secondary', disabled = false, onclick }: Props = $props();

  const variants: Record<NonNullable<Props['variant']>, string> = {
    primary: 'bg-accent text-accent-ink hover:bg-accent/90',
    secondary: 'border border-border bg-surface-raised text-ink hover:bg-surface',
    ghost: 'bg-transparent text-ink hover:bg-surface',
    danger: 'bg-danger text-white hover:bg-danger/90',
  };
</script>

<button
  type="button"
  {disabled}
  {onclick}
  aria-label={label}
  title={label}
  class={[
    'inline-flex size-touch items-center justify-center rounded-control font-reading disabled:cursor-not-allowed disabled:opacity-60',
    variants[variant],
    !motion.reduced && 'transition-colors duration-150',
  ]}
>
  {@render icon()}
</button>
