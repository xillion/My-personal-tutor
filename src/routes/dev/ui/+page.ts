import { error } from '@sveltejs/kit';
import { devPageEnabled } from '#lib/features/dev/gate.js';

// Витрина `/dev/ui` открыта там же, где `/dev`: `vite dev` / `tauri dev` и E2E-сборка
// `just build-e2e` (`VITE_MPT_E2E=1`, T-005.4: E2E меряет зоны нажатия Button/IconButton).
// В релизной сборке страница отвечает 404 (docs/01_ARCHITECTURE.md §4a).
export function load(): void {
  if (!devPageEnabled()) error(404, 'Not Found');
}
