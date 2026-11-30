import { error } from '@sveltejs/kit';

// Dev-маршрут `/dev/ui` существует только в `vite dev` / `tauri dev` (docs/01_ARCHITECTURE.md §4a),
// как и `/dev`. В production-сборке `import.meta.env.DEV` = false: страница отвечает 404.
export function load(): void {
  if (!import.meta.env.DEV) error(404, 'Not Found');
}
