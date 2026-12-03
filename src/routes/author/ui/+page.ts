import { requireAuthor } from '#lib/features/author/role.svelte.js';

// Витрина `/author/ui` есть во всех сборках (ADR-30), но открывается только ролью автора.
export async function load(): Promise<void> {
  await requireAuthor();
}
