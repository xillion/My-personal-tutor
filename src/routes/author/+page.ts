import { requireAuthor } from '#lib/features/author/role.svelte.js';

// `/author` и вложенные страницы — только в режиме автора (ADR-30). Гейт перечитывает
// настройку при каждом переходе: после включения/выключения роли результат сразу актуален.
export async function load(): Promise<void> {
  await requireAuthor();
}
