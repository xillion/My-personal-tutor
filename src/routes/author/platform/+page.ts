import { requireAuthor } from '#lib/features/author/role.svelte.js';

// Стенд «Проверка платформы» (`/author/platform`) есть во всех сборках (ADR-30) и
// открывается только ролью автора.
export async function load(): Promise<void> {
  await requireAuthor();
}
