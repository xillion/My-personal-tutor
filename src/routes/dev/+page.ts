import { error } from '@sveltejs/kit';
import { devPageEnabled } from '#lib/features/dev/gate.js';

// Dev-маршруты существуют только в `vite dev` / `tauri dev` и в E2E-сборке `just build-e2e`
// (docs/01_ARCHITECTURE.md §4a). В релизной сборке страница отвечает 404 и не рендерится.
export function load(): void {
  if (!devPageEnabled()) error(404, 'Not Found');
}
