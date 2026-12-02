// Набор аватаров профиля (T-005.3). Собственные простые рисунки (без внешних ресурсов и
// лицензий): фигуры на холсте 64×64. Id совпадают со значениями `profiles.avatar`
// (`[a-z0-9-]`, ≤ 32 байт, `mpt-core::model::profile`); первый — `fox`, аватар по умолчанию.

import { m } from '#lib/paraglide/messages.js';

export type AvatarShape =
  | { kind: 'circle'; cx: number; cy: number; r: number; fill: string }
  | { kind: 'path'; d: string; fill: string; stroke?: string };

export interface AvatarDef {
  id: string;
  /** Подпись для экранного диктора и выбора аватара. */
  label: () => string;
  /** Цвет фонового круга. */
  background: string;
  shapes: readonly AvatarShape[];
}

const INK = '#2b2b2b';

function c(cx: number, cy: number, r: number, fill: string): AvatarShape {
  return { kind: 'circle', cx, cy, r, fill };
}

function p(d: string, fill: string, stroke?: string): AvatarShape {
  return stroke === undefined ? { kind: 'path', d, fill } : { kind: 'path', d, fill, stroke };
}

/** Пара глаз на высоте `y`. */
function eyes(y: number, dx = 7, r = 2.5): AvatarShape[] {
  return [c(32 - dx, y, r, INK), c(32 + dx, y, r, INK)];
}

export const AVATARS: readonly AvatarDef[] = [
  {
    id: 'fox',
    label: () => m.profile_avatar_fox(),
    background: '#fde7c8',
    shapes: [
      p('M14 10 24 26 12 30Z', '#e8772e'),
      p('M50 10 40 26 52 30Z', '#e8772e'),
      p('M12 28Q32 14 52 28 50 46 32 54 14 46 12 28Z', '#e8772e'),
      p('M18 36Q26 40 32 54 22 50 18 36Z', '#ffffff'),
      p('M46 36Q38 40 32 54 42 50 46 36Z', '#ffffff'),
      ...eyes(33),
      c(32, 51, 2.5, INK),
    ],
  },
  {
    id: 'cat',
    label: () => m.profile_avatar_cat(),
    background: '#e3ecf7',
    shapes: [
      p('M15 28 18 10 29 20Z', '#8e99a6'),
      p('M49 28 46 10 35 20Z', '#8e99a6'),
      c(32, 36, 18, '#8e99a6'),
      ...eyes(33),
      p('M29.5 39h5L32 42Z', '#e58a9a'),
      p('M14 40h10M14 45l10-2M50 40H40M50 45l-10-2', 'none', INK),
    ],
  },
  {
    id: 'bear',
    label: () => m.profile_avatar_bear(),
    background: '#f3e6d8',
    shapes: [
      c(17, 18, 7, '#8b5a3c'),
      c(47, 18, 7, '#8b5a3c'),
      c(32, 36, 20, '#8b5a3c'),
      c(32, 43, 8, '#d9b38c'),
      c(32, 40, 3, INK),
      ...eyes(31),
    ],
  },
  {
    id: 'owl',
    label: () => m.profile_avatar_owl(),
    background: '#e6f0e0',
    shapes: [
      p('M14 18Q32 4 50 18V44Q32 62 14 44Z', '#8d6e63'),
      c(24, 30, 8, '#ffffff'),
      c(40, 30, 8, '#ffffff'),
      ...eyes(30, 8, 3.5),
      p('M29 38h6l-3 6Z', '#f2a93b'),
    ],
  },
  {
    id: 'frog',
    label: () => m.profile_avatar_frog(),
    background: '#e4f4f7',
    shapes: [
      c(20, 22, 8, '#5dbb63'),
      c(44, 22, 8, '#5dbb63'),
      c(32, 38, 18, '#5dbb63'),
      c(20, 22, 5, '#ffffff'),
      c(44, 22, 5, '#ffffff'),
      ...eyes(22, 12),
      p('M22 42Q32 50 42 42', 'none', '#2e7d32'),
    ],
  },
  {
    id: 'rabbit',
    label: () => m.profile_avatar_rabbit(),
    background: '#f7e6ee',
    shapes: [
      p('M23 32Q14 4 23 4 30 6 29 30Z', '#cfc6c1'),
      p('M41 32Q50 4 41 4 34 6 35 30Z', '#cfc6c1'),
      p('M24 26Q20 10 24 9 27 11 27 26Z', '#f4b6c8'),
      p('M40 26Q44 10 40 9 37 11 37 26Z', '#f4b6c8'),
      c(32, 40, 16, '#cfc6c1'),
      ...eyes(38, 6),
      c(32, 44, 2.5, '#e58a9a'),
    ],
  },
  {
    id: 'panda',
    label: () => m.profile_avatar_panda(),
    background: '#e9eef2',
    shapes: [
      c(17, 20, 7, INK),
      c(47, 20, 7, INK),
      c(32, 36, 19, '#ffffff'),
      c(25, 34, 5.5, INK),
      c(39, 34, 5.5, INK),
      c(25, 33, 1.8, '#ffffff'),
      c(39, 33, 1.8, '#ffffff'),
      c(32, 43, 2.5, INK),
    ],
  },
  {
    id: 'penguin',
    label: () => m.profile_avatar_penguin(),
    background: '#e0eefa',
    shapes: [
      c(32, 36, 20, '#2f3a45'),
      c(32, 40, 13, '#ffffff'),
      ...eyes(35, 5, 2.2),
      p('M29 40h6l-3 4Z', '#f2a93b'),
    ],
  },
  {
    id: 'rocket',
    label: () => m.profile_avatar_rocket(),
    background: '#e8e6f7',
    shapes: [
      p('M26 44h12l-6 12Z', '#f2a93b'),
      p('M22 34 14 46l8-2ZM42 34l8 12-8-2Z', '#e2574c'),
      p('M32 8Q44 20 42 44H22Q20 20 32 8Z', '#eef1f5', '#5b6b7f'),
      c(32, 26, 5, '#5da9e9'),
    ],
  },
  {
    id: 'star',
    label: () => m.profile_avatar_star(),
    background: '#fff4d6',
    shapes: [
      p(
        'M32 11 37.3 25.7 52.9 26.2 40.6 35.8 44.9 50.8 32 42 19.1 50.8 23.4 35.8 11.1 26.2 26.7 25.7Z',
        '#f5c542',
      ),
      ...eyes(32, 4, 1.8),
    ],
  },
];

export const DEFAULT_AVATAR_ID = 'fox';

/** Аватар по id; неизвестный id (например, из более новой версии) рисуется лисой. */
export function avatarById(id: string): AvatarDef {
  const found = AVATARS.find((avatar) => avatar.id === id);
  if (found) return found;
  const fallback = AVATARS[0];
  // Инвариант: набор не пуст и начинается с аватара по умолчанию.
  if (fallback === undefined) throw new Error('avatar set is empty');
  return fallback;
}
