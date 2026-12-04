// Доступ к dev-маршрутам (docs/01_ARCHITECTURE.md §4a).
//
// `/dev` — `vite dev` / `tauri dev` и debug-сборка `just build-e2e` (`VITE_MPT_E2E=1`, T-007):
// смоук E2E жмёт `app_ping` на `/dev` под настоящей CSP, без dev-сервера. Витрина UI и стенд
// «Проверка платформы» переехали в `/author/*` и открываются ролью автора (ADR-30, T-008,
// T-004.5), а не этим флагом. В обычном `pnpm build` `/dev` — 404, а его разметка в build/ не
// попадает (`pnpm check:release-bundle`).

/** Доступна ли страница `/dev`. */
export function devPageEnabled(): boolean {
  return import.meta.env.DEV || import.meta.env.VITE_MPT_E2E === '1';
}
