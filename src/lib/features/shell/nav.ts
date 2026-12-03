// Пункты основной навигации (T-005.2). Порядок — порядок обхода Tab.

import { m } from '#lib/paraglide/messages.js';

export type NavId = 'courses' | 'vocab' | 'review' | 'settings' | 'author';
export type NavPath = '/courses' | '/vocab' | '/review' | '/settings' | '/author';

export interface NavItem {
  id: NavId;
  path: NavPath;
  label: () => string;
}

/** Пункт «Для авторов»: виден только в режиме автора (ADR-30). */
export const AUTHOR_NAV_ITEM: NavItem = {
  id: 'author',
  path: '/author',
  label: () => m.nav_author(),
};

export const NAV_ITEMS: readonly NavItem[] = [
  { id: 'courses', path: '/courses', label: () => m.nav_courses() },
  { id: 'vocab', path: '/vocab', label: () => m.nav_vocab() },
  { id: 'review', path: '/review', label: () => m.nav_review() },
  { id: 'settings', path: '/settings', label: () => m.nav_settings() },
];

/** Пункты меню: в режиме автора «Для авторов» добавляется последним. */
export function navItems(isAuthor: boolean): readonly NavItem[] {
  return isAuthor ? [...NAV_ITEMS, AUTHOR_NAV_ITEM] : NAV_ITEMS;
}

/** Пункт активен на своём маршруте и вложенных (`/courses/abc` → «Курсы»). */
export function isActive(path: NavPath, pathname: string): boolean {
  const current = pathname.length > 1 ? pathname.replace(/\/+$/, '') : pathname;
  return current === path || current.startsWith(`${path}/`);
}

/** Маршруты без оболочки: dev-страницы живут своей вёрсткой (только DEV / спайки). */
export function isShellless(pathname: string): boolean {
  return pathname === '/dev' || pathname.startsWith('/dev/');
}
