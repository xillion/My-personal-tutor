// Проверка зон нажатия (ADR-15, CLAUDE.md правило 7): ≥ 48×48 CSS px в реальном WebView —
// jsdom размеров не считает (T-005.4).
import assert from 'node:assert/strict';

/** Минимальная сторона зоны нажатия, CSS px. */
export const MIN_TOUCH_PX = 48;
/** Допуск на дробные размеры и округление при масштабировании. */
export const TOLERANCE_PX = 0.5;

/**
 * @typedef {object} TargetBox
 * @property {string} id описание элемента для сообщения: селектор, индекс, data-testid/href/aria-label
 * @property {number} width
 * @property {number} height
 */

/**
 * Размеры всех элементов `selector` (`getBoundingClientRect`, CSS px).
 * @param {WebdriverIO.Browser} browser
 * @param {string} selector
 * @returns {Promise<TargetBox[]>}
 */
export async function measureTargets(browser, selector) {
  return browser.execute((sel) => {
    return Array.from(document.querySelectorAll(sel)).map((el, index) => {
      const rect = el.getBoundingClientRect();
      const hint =
        el.getAttribute('data-testid') ??
        el.getAttribute('href') ??
        el.getAttribute('aria-label') ??
        (el.textContent ?? '').trim().slice(0, 30);
      return { id: `${sel} [${index}] ${hint}`, width: rect.width, height: rect.height };
    });
  }, selector);
}

/**
 * Проверяет, что у каждого элемента `selector` обе стороны ≥ 48 px (с допуском 0.5 px).
 * @param {WebdriverIO.Browser} browser
 * @param {string} selector
 * @param {{ count?: number }} [options] `count` — сколько элементов ожидается (иначе — хотя бы один)
 * @returns {Promise<TargetBox[]>}
 */
export async function assertTouchTargets(browser, selector, { count } = {}) {
  const boxes = await measureTargets(browser, selector);
  if (count === undefined) assert.ok(boxes.length > 0, `нет элементов ${selector}`);
  else assert.equal(boxes.length, count, `ожидалось ${count} элементов ${selector}`);
  const min = MIN_TOUCH_PX - TOLERANCE_PX;
  const small = boxes.filter((box) => box.width < min || box.height < min);
  assert.deepEqual(
    small.map((box) => `${box.id}: ${box.width.toFixed(1)}×${box.height.toFixed(1)}`),
    [],
    `зоны нажатия меньше ${MIN_TOUCH_PX}×${MIN_TOUCH_PX} px`,
  );
  return boxes;
}
