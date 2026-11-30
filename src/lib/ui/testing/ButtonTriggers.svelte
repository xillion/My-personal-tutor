<!--
  Тестовый стенд (только для Vitest): оверлеи с триггером `<Button {...props}>`, как в
  реальных экранах. Проверяет, что props Bits UI доходят до <button> через `...rest`.
-->
<script lang="ts">
  import Button from '../Button.svelte';
  import Dialog from '../Dialog.svelte';
  import Popover from '../Popover.svelte';
  import Sheet from '../Sheet.svelte';

  interface Props {
    kind: 'dialog' | 'sheet' | 'popover';
  }

  let { kind }: Props = $props();
</script>

{#snippet trigger({ props }: { props: Record<string, unknown> })}
  <Button {...props}>Открыть</Button>
{/snippet}

{#if kind === 'dialog'}
  <Dialog title="Заголовок" {trigger}>Тело диалога</Dialog>
{:else if kind === 'sheet'}
  <Sheet title="Шторка" {trigger}>Тело шторки</Sheet>
{:else}
  <Popover label="Подсказка" {trigger}>Тело всплывашки</Popover>
{/if}
