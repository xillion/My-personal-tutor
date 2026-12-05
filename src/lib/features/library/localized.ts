// Выбор локализованного текста из карт `title` курса и урока (T-202).
// Порядок: текущая локаль UI → язык пояснений курса → первый непустой текст.

/** Текст из карты локалей по текущей локали, затем `fallbacks`, затем первый непустой. */
export function pickText(
  map: Record<string, string>,
  locale: string,
  fallbacks: readonly string[] = [],
): string {
  for (const key of [locale, ...fallbacks]) {
    const value = map[key];
    if (value !== undefined && value !== '') return value;
  }
  for (const value of Object.values(map)) {
    if (value !== '') return value;
  }
  return '';
}
