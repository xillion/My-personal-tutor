<script lang="ts">
  import { avatarById } from './avatars.js';

  /**
   * Картинка аватара. Декоративная: подпись (имя профиля или название аватара) даёт
   * окружающий интерактивный элемент.
   */
  let { id, size = 64 }: { id: string; size?: number } = $props();

  const avatar = $derived(avatarById(id));
</script>

<svg
  viewBox="0 0 64 64"
  width={size}
  height={size}
  aria-hidden="true"
  focusable="false"
  data-avatar={avatar.id}
  class="shrink-0"
>
  <circle cx="32" cy="32" r="32" fill={avatar.background} />
  {#each avatar.shapes as shape, index (index)}
    {#if shape.kind === 'circle'}
      <circle cx={shape.cx} cy={shape.cy} r={shape.r} fill={shape.fill} />
    {:else}
      <path
        d={shape.d}
        fill={shape.fill}
        stroke={shape.stroke}
        stroke-width={shape.stroke === undefined ? undefined : 2}
        stroke-linecap="round"
        stroke-linejoin="round"
      />
    {/if}
  {/each}
</svg>
