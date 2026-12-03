// Доступ к dev-маршрутам (docs/01_ARCHITECTURE.md §4a).
//
// `/dev` — `vite dev` / `tauri dev` и debug-сборка `just build-e2e` (`VITE_MPT_E2E=1`, T-007):
// смоук E2E жмёт `app_ping` на `/dev` под настоящей CSP, без dev-сервера. Витрина UI переехала
// в `/author/ui` и открывается ролью автора (ADR-30, T-008), а не этим флагом. `/dev/spikes` —
// ещё и в debug-сборке `just build-spikes` (`VITE_MPT_SPIKES=1`): в `tauri dev` CSP не
// применяется, а спайкам нужна настоящая CSP и прогон на Windows без dev-сервера. В обычном
// `pnpm build` оба маршрута — 404, а разметка `/dev` в build/ не попадает
// (`pnpm check:release-bundle`).

/** Доступна ли страница `/dev`. */
export function devPageEnabled(): boolean {
  return import.meta.env.DEV || import.meta.env.VITE_MPT_E2E === '1';
}

/** Доступна ли страница `/dev/spikes`. */
export function spikesPageEnabled(): boolean {
  return import.meta.env.DEV || import.meta.env.VITE_MPT_SPIKES === '1';
}

/**
 * То же, что `spikesPageEnabled()`, но константа модуля: сборщик подставляет её значение и
 * выбрасывает мёртвую ветку `import()` стенда (вызов функции из общего чанка он не сворачивает).
 * Для тестов, подменяющих env во время выполнения, — `spikesPageEnabled()`.
 */
export const SPIKES_STAND_BUILD: boolean =
  import.meta.env.DEV || import.meta.env.VITE_MPT_SPIKES === '1';
