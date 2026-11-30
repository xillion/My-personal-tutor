<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import { motion } from './motion.svelte.js';

  /**
   * Кнопка дизайн-системы. Прочие атрибуты `<button>` (`id`, `aria-*`, `data-*`, обработчики,
   * attachments Bits UI из `{#snippet child({ props })}`) пробрасываются через `...rest`;
   * собственные `variant`/`size`/`type`/`disabled` имеют приоритет, `class` дописывается в конец.
   */
  interface Props extends Omit<HTMLButtonAttributes, 'type' | 'children'> {
    variant?: 'primary' | 'secondary' | 'ghost' | 'danger';
    size?: 'md' | 'lg';
    type?: 'button' | 'submit';
    children: Snippet;
  }

  let {
    variant = 'primary',
    size = 'md',
    type = 'button',
    disabled = false,
    class: className,
    children,
    ...rest
  }: Props = $props();

  const variants: Record<NonNullable<Props['variant']>, string> = {
    primary: 'bg-accent text-accent-ink hover:bg-accent-hover',
    secondary: 'border border-border bg-surface-raised text-ink hover:bg-surface',
    ghost: 'bg-transparent text-ink hover:bg-surface',
    danger: 'bg-danger text-danger-ink hover:bg-danger-hover',
  };

  const sizes: Record<NonNullable<Props['size']>, string> = {
    md: 'px-4 text-body',
    lg: 'px-6 text-body-lg',
  };
</script>

<button
  {...rest}
  {type}
  {disabled}
  class={[
    'inline-flex min-h-touch min-w-touch items-center justify-center gap-2 rounded-control font-reading font-bold disabled:cursor-not-allowed disabled:opacity-60',
    variants[variant],
    sizes[size],
    !motion.reduced && 'transition-colors duration-150',
    className,
  ]}
>
  {@render children()}
</button>
