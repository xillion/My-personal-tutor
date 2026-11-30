<script lang="ts">
  import type { Snippet } from 'svelte';
  import { motion } from './motion.svelte.js';

  interface Props {
    variant?: 'primary' | 'secondary' | 'ghost' | 'danger';
    size?: 'md' | 'lg';
    type?: 'button' | 'submit';
    disabled?: boolean;
    onclick?: (e: MouseEvent) => void;
    children: Snippet;
  }

  let {
    variant = 'primary',
    size = 'md',
    type = 'button',
    disabled = false,
    onclick,
    children,
  }: Props = $props();

  const variants: Record<NonNullable<Props['variant']>, string> = {
    primary: 'bg-accent text-accent-ink hover:bg-accent/90',
    secondary: 'border border-border bg-surface-raised text-ink hover:bg-surface',
    ghost: 'bg-transparent text-ink hover:bg-surface',
    danger: 'bg-danger text-white hover:bg-danger/90',
  };

  const sizes: Record<NonNullable<Props['size']>, string> = {
    md: 'px-4 text-body',
    lg: 'px-6 text-body-lg',
  };
</script>

<button
  {type}
  {disabled}
  {onclick}
  class={[
    'inline-flex min-h-touch min-w-touch items-center justify-center gap-2 rounded-control font-reading font-bold disabled:cursor-not-allowed disabled:opacity-60',
    variants[variant],
    sizes[size],
    !motion.reduced && 'transition-colors duration-150',
  ]}
>
  {@render children()}
</button>
