// Библиотека курсов (T-202): импорт двух эталонных пакетов через UI за ParentGate, карточки,
// зоны нажатия и удаление. Нативный диалог WebDriver не видит — в E2E-сборке `pickCoursePackage`
// забирает одноразовый путь из `window.__MPT_E2E_PICK__` (ADR-35 п. 4).
import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { after, before, describe, it } from 'node:test';
import { enterShell } from '../helpers/profile.mjs';
import { assertTouchTargets } from '../helpers/touch.mjs';
import { startApp, TIMEOUT_MS } from '../support/app.mjs';

/** @type {import('../support/app.mjs').RunningApp} */
let app;

const EN = {
  id: 'dev.rnd-center.sample-en',
  path: resolve(import.meta.dirname, '../../..', 'tests/e2e/fixtures/courses/sample-en.mpt'),
};
const MATH = {
  id: 'dev.rnd-center.sample-math',
  path: resolve(import.meta.dirname, '../../..', 'tests/e2e/fixtures/courses/sample-math.mpt'),
};

before(async () => {
  app = await startApp();
});

after(async () => {
  await app?.stop();
});

/** Ждёт, пока `location.pathname` не станет `path`. */
async function waitForPath(path) {
  const { browser } = app;
  await browser.waitUntil(async () => (await browser.execute(() => location.pathname)) === path, {
    timeout: TIMEOUT_MS,
    timeoutMsg: `не открылся маршрут ${path}`,
  });
}

/** Ждёт, пока карточек курсов станет `count`. */
async function waitForCards(count) {
  const { browser } = app;
  await browser.waitUntil(
    async () => (await browser.$$('[data-testid="course-card"]')).length === count,
    { timeout: TIMEOUT_MS, timeoutMsg: `не стало ${count} карточек курсов` },
  );
}

/** Решает пример ParentGate и ждёт элемент, который откроется после разблокировки. */
async function solveGate(nextSelector = '[data-testid="library-pick"]') {
  const { browser } = app;
  const question = await browser.$('[data-testid="parent-gate-question"]');
  await question.waitForDisplayed({ timeout: TIMEOUT_MS });
  const numbers = (await question.getText()).match(/\d+/g)?.map(Number) ?? [];
  assert.equal(numbers.length, 2, 'в примере ParentGate не два числа');
  const answer = String((numbers[0] ?? 0) * (numbers[1] ?? 0));
  for (const digit of answer) {
    await browser.$(`[data-testid="parent-gate-key-${digit}"]`).click();
  }
  await browser.$('[data-testid="parent-gate-key-ok"]').click();
  await browser.$(nextSelector).waitForDisplayed({ timeout: TIMEOUT_MS });
}

/** Открывает диалог импорта, подставляет путь вместо нативного диалога и ждёт итог. */
async function importCourse(course) {
  const { browser } = app;
  await browser.$('[data-testid="library-add"]').click();
  const gate = await browser.$('[data-testid="parent-gate-question"]');
  // Шлюз открыт 10 минут: при втором импорте пример уже не показывается.
  if (await gate.isExisting()) await solveGate();
  await browser.execute((path) => {
    window.__MPT_E2E_PICK__ = path;
  }, course.path);
  await browser.$('[data-testid="library-pick"]').click();
  await browser.$('[data-testid="library-import-done"]').waitForDisplayed({
    timeout: TIMEOUT_MS,
  });
  await browser.$('[data-testid="library-done"]').click();
  await browser.$('[data-testid="library-import-done"]').waitForDisplayed({
    reverse: true,
    timeout: TIMEOUT_MS,
  });
  await browser.$('[data-testid="library-add"]').waitForClickable({ timeout: TIMEOUT_MS });
}

/** Удаляет курс, если он есть в списке; используется и в сценарии, и в уборке. */
async function removeCourse(course) {
  const { browser } = app;
  const card = await browser.$(`[data-testid="course-card"][data-course-id="${course.id}"]`);
  if (!(await card.isExisting())) return;
  await card.click();
  await waitForPath(`/courses/${course.id}`);
  await browser.$('[data-testid="library-remove"]').click();
  const gate = await browser.$('[data-testid="parent-gate-question"]');
  if (await gate.isExisting()) await solveGate('[data-testid="library-remove-confirm"]');
  await browser.$('[data-testid="library-remove-confirm"]').click();
  await waitForPath('/courses');
  await browser
    .$(`[data-testid="course-card"][data-course-id="${course.id}"]`)
    .waitForDisplayed({ reverse: true, timeout: TIMEOUT_MS });
}

describe('library (T-202)', () => {
  it('imports both sample courses, shows cards and removes one', async () => {
    const { browser } = app;
    await enterShell(browser);
    await browser.$('nav a[href="/courses"]').click();
    await waitForPath('/courses');
    await waitForCards(0);

    await importCourse(EN);
    await waitForCards(1);
    await importCourse(MATH);
    await waitForCards(2);

    await assertTouchTargets(browser, '[data-testid="library-add"]', { count: 1 });
    await assertTouchTargets(browser, '[data-testid="course-card"]', { count: 2 });

    try {
      await removeCourse(MATH);
      await waitForCards(1);
      assert.equal(
        await browser.$(`[data-testid="course-card"][data-course-id="${MATH.id}"]`).isExisting(),
        false,
      );
    } finally {
      // На Windows каталог данных не в песочнице (KI-024): не оставляем курсы следующему прогону.
      try {
        if ((await browser.execute(() => location.pathname)) !== '/courses') {
          await browser.$('nav a[href="/courses"]').click();
          await waitForPath('/courses');
        }
        await removeCourse(EN);
        await waitForCards(0);
      } catch {
        // Уборка не должна скрывать исходную ошибку сценария.
      }
    }
  });
});
