<!--
  Родительский шлюз: панель с примером на умножение и крупной клавиатурой. Это UX-барьер
  для ребёнка, а не защита от атакующего: команды Rust им не закрываются.
-->
<script lang="ts">
  import type { Snippet } from 'svelte';
  import { m } from '#lib/paraglide/messages.js';
  import { motion } from '#lib/ui/motion.svelte.js';
  import { parentGate, type ParentGateState, type SubmitResult } from './gate-state.svelte.js';

  interface Props {
    children: Snippet;
    /** Шлюз; по умолчанию — общий синглтон приложения. */
    gate?: ParentGateState;
  }

  let { children, gate = parentGate }: Props = $props();
  const id = $props.id();

  /** Последний результат submit — для строки обратной связи. */
  let feedback = $state<SubmitResult | null>(null);

  function submit(): void {
    feedback = gate.submit();
  }

  const keyClass = [
    'flex min-h-16 min-w-16 items-center justify-center rounded-control border border-border',
    'bg-surface-raised font-reading text-title font-bold text-ink hover:bg-surface',
    'disabled:cursor-not-allowed disabled:opacity-60',
    !motion.reduced && 'transition-colors duration-150',
  ];

  // Таймеры: пока шлюз разблокирован или заблокирован, раз в секунду перечитываем часы —
  // это обратный отсчёт паузы и обнаружение конца паузы/разблокировки (первый тик, где
  // now() >= until). Интервал, а не таймер на UNLOCK_MS: гейт, смонтированный посреди уже
  // идущей разблокировки, не знает её остаток. В простое таймеров нет.
  $effect(() => {
    if (!gate.lockedOut && !gate.unlocked) return;
    const interval = setInterval(() => {
      gate.refresh();
    }, 1000);
    return () => {
      clearInterval(interval);
    };
  });

  // Физическая клавиатура, пока панель показана.
  $effect(() => {
    if (gate.unlocked) return;
    const onKeydown = (event: KeyboardEvent): void => {
      if (event.ctrlKey || event.metaKey || event.altKey) return;
      const target = event.target instanceof Element ? event.target : null;
      // Ввод в чужие поля не перехватываем; Enter на сфокусированной кнопке уже вызывает
      // её onclick — второй submit() стёр бы сообщение «Неверно».
      if (target?.closest('input, textarea, select, [contenteditable]')) return;
      if (event.key === 'Enter' && target?.closest('button')) return;
      if (/^[0-9]$/.test(event.key)) {
        gate.press(Number(event.key));
      } else if (event.key === 'Backspace') {
        gate.backspace();
      } else if (event.key === 'Enter') {
        submit();
      }
    };
    window.addEventListener('keydown', onKeydown);
    return () => {
      window.removeEventListener('keydown', onKeydown);
    };
  });
</script>

{#if gate.unlocked}
  {@render children()}
{:else}
  <section
    aria-labelledby={`${id}-title`}
    class="mx-auto flex max-w-sm flex-col items-center gap-4 rounded-card border border-border bg-surface-raised p-6 font-reading text-ink"
  >
    <h2 id={`${id}-title`} class="text-title font-bold">{m.parent_gate_title()}</h2>
    <p class="text-center text-body text-ink-muted">{m.parent_gate_hint()}</p>
    <p class="text-4xl font-bold">
      {m.parent_gate_question({ a: gate.challenge.a, b: gate.challenge.b })}
    </p>

    <div
      role="status"
      aria-live="polite"
      data-testid="parent-gate-input"
      class="min-h-12 text-3xl font-bold tracking-widest"
    >
      {gate.input || '—'}
    </div>

    <div class="grid grid-cols-3 gap-2">
      {#each [1, 2, 3, 4, 5, 6, 7, 8, 9] as digit (digit)}
        <button
          type="button"
          class={keyClass}
          disabled={gate.lockedOut}
          data-testid="parent-gate-key-{digit}"
          onclick={() => {
            gate.press(digit);
          }}
        >
          {digit}
        </button>
      {/each}
      <button
        type="button"
        class={keyClass}
        disabled={gate.lockedOut}
        aria-label={m.parent_gate_backspace()}
        data-testid="parent-gate-key-back"
        onclick={() => {
          gate.backspace();
        }}
      >
        ⌫
      </button>
      <button
        type="button"
        class={keyClass}
        disabled={gate.lockedOut}
        data-testid="parent-gate-key-0"
        onclick={() => {
          gate.press(0);
        }}
      >
        0
      </button>
      <button
        type="button"
        class={keyClass}
        disabled={gate.lockedOut}
        data-testid="parent-gate-key-ok"
        onclick={() => {
          submit();
        }}
      >
        {m.parent_gate_submit()}
      </button>
    </div>

    {#if gate.lockedOut}
      <p role="alert" class="text-center text-body font-bold text-danger">
        {m.parent_gate_locked({ seconds: gate.lockRemainingSec })}
      </p>
    {:else if feedback === 'wrong'}
      <p role="alert" class="text-center text-body text-danger">{m.parent_gate_wrong()}</p>
    {/if}
  </section>
{/if}
