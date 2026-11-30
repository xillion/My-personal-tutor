<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import { motion } from './motion.svelte.js';

  /**
   * Квадратная кнопка-иконка 48×48. Подпись `label` обязательна: она становится `aria-label`
   * и `title`. Вариант по умолчанию — `secondary` (с рамкой), чтобы иконка без текста
   * оставалась различимой как кнопка; для закрытия диалогов используется `ghost`.
   * Прочие атрибуты `<button>` (в т. ч. props Bits UI) пробрасываются через `...rest`;
   * собственные `label`/`variant`/`disabled` имеют приоритет, `class` дописывается в конец.
   */
  interface Props extends Omit<HTMLButtonAttributes, 'type' | 'children'> {
    label: string;
    icon: Snippet;
    variant?: 'primary' | 'secondary' | 'ghost' | 'danger';
  }

  let {
    label,
    icon,
    variant = 'secondary',
    disabled = false,
    class: className,
    ...rest
  }: Props = $props();

  const variants: Record<NonNullable<Props['variant']>, string> = {
    primary: 'bg-accent text-accent-ink hover:bg-accent-hover',
    secondary: 'border border-border bg-surface-raised text-ink hover:bg-surface',
    ghost: 'bg-transparent text-ink hover:bg-surface',
    danger: 'bg-danger text-danger-ink hover:bg-danger-hover',
  };
</script>

<button
  {...rest}
  type="button"
  {disabled}
  aria-label={label}
  title={label}
  class={[
    'inline-flex size-touch items-center justify-center rounded-control font-reading disabled:cursor-not-allowed disabled:opacity-60',
    variants[variant],
    !motion.reduced && 'transition-colors duration-150',
    className,
  ]}
>
  {@render icon()}
</button>
