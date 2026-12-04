// Зоны нажатия ≥ 48×48 px в реальном WebView и переход по навигации (T-005.4, T-008).
// Экран профилей (выбор и создание), пункты навигации, клавиши ParentGate на `/settings`,
// режим автора (пункт меню `/author`, витрина `/author/ui` и стенд `/author/platform`).
// Страницы автора есть во всех сборках, но открываются ролью: тест включает `app.role` через
// `settings_set` (ADR-30) и в конце возвращает `student`. Селекторы — data-testid и href, не текст UI. Окно 1024×768 — боковая
// навигация (нижняя — при ширине < 900 px).
import assert from 'node:assert/strict';
import { after, before, describe, it } from 'node:test';
import { enterShell, waitForProfileScreen } from '../helpers/profile.mjs';
import { assertTouchTargets } from '../helpers/touch.mjs';
import { startApp, TIMEOUT_MS } from '../support/app.mjs';

/** @type {import('../support/app.mjs').RunningApp} */
let app;

before(async () => {
  app = await startApp();
});

after(async () => {
  await app?.stop();
});

const FORM = '[data-testid="profile-create-form"]';

/**
 * Ждёт, пока `location.pathname` не станет `path`.
 * @param {string} path
 */
async function waitForPath(path) {
  const { browser } = app;
  await browser.waitUntil(async () => (await browser.execute(() => location.pathname)) === path, {
    timeout: TIMEOUT_MS,
    timeoutMsg: `не открылся маршрут ${path}`,
  });
}

/**
 * Роль из настроек: тестовый доступ к `settings_set` (ESLint-правило IPC покрывает только `src/`).
 * @param {'author' | 'student'} role
 */
async function setRole(role) {
  await app.browser.execute(
    (value) =>
      window.__TAURI_INTERNALS__.invoke('settings_set', {
        scope: 'global',
        key: 'app.role',
        value,
      }),
    role,
  );
}

/** Клиентский переход по временной ссылке: URL схемы приложения на Linux и Windows разные. */
async function navigate(href) {
  await app.browser.execute((path) => {
    const a = document.createElement('a');
    a.href = path;
    document.body.append(a);
    a.click();
    a.remove();
  }, href);
}

/** Проверяет форму создания профиля: аватарки, уровни, поле имени и кнопки. */
async function assertCreateFormTargets() {
  const { browser } = app;
  await assertTouchTargets(browser, '[data-testid="avatar-option"]');
  await assertTouchTargets(browser, `${FORM} fieldset label`);
  await assertTouchTargets(browser, `${FORM} input[name="displayName"]`, { count: 1 });
  await assertTouchTargets(browser, `${FORM} button`);
}

describe('touch targets and navigation (T-005.4)', () => {
  it('profile screen: create form or picker on start', async () => {
    const { browser } = app;
    // Как в смоуке: сначала окно и заголовок экрана. Поиск элементов сразу после старта сессии
    // на WebKitGTK 2.52 (ubuntu-24.04) однажды завис на 120 с (run 47030596461).
    assert.equal((await browser.getWindowHandles()).length, 1);
    await browser.$('h1').waitForDisplayed({ timeout: TIMEOUT_MS });
    // Свежая песочница — форма; на Windows профиль может остаться от прошлого прогона (KI-024).
    if ((await waitForProfileScreen(browser)) === 'create') await assertCreateFormTargets();
    else await assertTouchTargets(browser, '[data-testid="profile-option"]');
    await enterShell(browser);
  });

  it('navigation items and the profile switch', async () => {
    const { browser } = app;
    const boxes = await assertTouchTargets(browser, 'nav a');
    assert.ok(boxes.length >= 4, `пунктов навигации ${boxes.length}`);
    await assertTouchTargets(browser, '[data-testid="profile-switch"]', { count: 1 });
  });

  it('profile picker: avatars of profiles and the add button', async () => {
    const { browser } = app;
    await browser.$('[data-testid="profile-switch"]').click();
    await browser.$('[data-testid="profile-option"]').waitForDisplayed({ timeout: TIMEOUT_MS });
    await assertTouchTargets(browser, '[data-testid="profile-option"]');
    await assertTouchTargets(browser, '[data-testid="profile-add"]', { count: 1 });
  });

  it('profile create form opened from the picker (with cancel)', async () => {
    const { browser } = app;
    await browser.$('[data-testid="profile-add"]').click();
    await browser.$(FORM).waitForDisplayed({ timeout: TIMEOUT_MS });
    await assertCreateFormTargets();
    // Отмена есть, когда профили уже существуют: submit + cancel.
    await assertTouchTargets(browser, `${FORM} button`, { count: 2 });
    const cancel = await browser.$(`${FORM} button[type="button"]`);
    // Состояние для сообщения об ошибке: что лежит в точке кнопки (KI-032, WebKitGTK 2.52).
    const probe = () =>
      browser.execute((el) => {
        const r = el.getBoundingClientRect();
        const hit = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2);
        return JSON.stringify({
          rect: [r.x, r.y, r.width, r.height].map(Math.round),
          viewport: [innerWidth, innerHeight],
          scrollY,
          hitIsCancel: hit === el || el.contains(hit),
          hit: hit?.outerHTML.slice(0, 80) ?? null,
        });
      }, cancel);
    const beforeClick = await probe();
    // Клавиатура, а не клик: на WebKitGTK 2.52 (ubuntu-24.04) клик WebDriver по «Отмена»
    // фокусирует кнопку, но форма не закрывается (KI-032); локально (2.54) клик работает.
    await browser.execute((el) => el.focus(), cancel);
    await browser.keys('Enter');
    await browser
      .waitUntil(
        async () =>
          browser.execute(() => document.querySelector('[data-testid="profile-option"]') !== null),
        { timeout: TIMEOUT_MS },
      )
      .catch(async () => {
        const after = await browser.execute(() =>
          JSON.stringify({
            form: document.querySelector('[data-testid="profile-create-form"]') !== null,
            active: document.activeElement?.outerHTML.slice(0, 80) ?? null,
            scrollY,
          }),
        );
        assert.fail(
          `после «Отмена» не вернулся список профилей; до клика ${beforeClick}; после ${after}`,
        );
      });
    await enterShell(browser);
  });

  it('clicking a[href="/vocab"] opens /vocab and marks the item aria-current', async () => {
    const { browser } = app;
    const link = browser.$('nav a[href="/vocab"]');
    await link.waitForClickable({ timeout: TIMEOUT_MS });
    await link.click();
    await waitForPath('/vocab');
    await browser.waitUntil(async () => (await link.getAttribute('aria-current')) === 'page', {
      timeout: TIMEOUT_MS,
      timeoutMsg: 'у a[href="/vocab"] нет aria-current="page"',
    });
    const current = await browser.execute(() =>
      Array.from(document.querySelectorAll('nav a[aria-current]')).map((a) =>
        a.getAttribute('href'),
      ),
    );
    assert.deepEqual(current, ['/vocab']);
  });

  it('/settings: 12 ParentGate keys', async () => {
    const { browser } = app;
    await browser.$('nav a[href="/settings"]').click();
    await waitForPath('/settings');
    await browser.$('[data-testid="parent-gate-key-0"]').waitForDisplayed({ timeout: TIMEOUT_MS });
    await assertTouchTargets(browser, '[data-testid^="parent-gate-key-"]', { count: 12 });
  });

  it('student is redirected from /author/platform', async () => {
    await setRole('student');
    // Ссылки на `/author` у ученика нет — тот же клиентский переход, что в тесте режима автора.
    await navigate('/author/platform');
    await waitForPath('/');
  });

  it('author mode: nav item, /author/ui showcase and /author/platform stand', async () => {
    const { browser } = app;
    await setRole('author');
    try {
      // Ссылки на `/author` до включения роли нет: временная ссылка — клиентский переход
      // SvelteKit, без перезагрузки (URL схемы приложения на Linux и Windows разные).
      await navigate('/author');
      // `load()` маршрута перечитывает настройку, поэтому пункт появляется после перехода.
      await waitForPath('/author');
      await browser.$('nav a[href="/author"]').waitForDisplayed({ timeout: TIMEOUT_MS });
      await assertTouchTargets(browser, 'nav a[href="/author"]', { count: 1 });

      const tool = browser.$('a[href="/author/ui"]');
      await tool.waitForClickable({ timeout: TIMEOUT_MS });
      await tool.click();
      await waitForPath('/author/ui');
      await browser.$('[data-testid="showcase-buttons"]').waitForDisplayed({ timeout: TIMEOUT_MS });
      await assertTouchTargets(browser, '[data-testid="showcase-buttons"] button', { count: 6 });
      await assertTouchTargets(browser, '[data-testid="showcase-icon-buttons"] button', {
        count: 5,
      });

      // Назад в меню автора и стенд «Проверка платформы» (T-004.5, ADR-30).
      await browser.back();
      await waitForPath('/author');
      const platform = browser.$('a[href="/author/platform"]');
      await platform.waitForClickable({ timeout: TIMEOUT_MS });
      await platform.click();
      await waitForPath('/author/platform');
      await browser.$('[data-testid="platform-stand"]').waitForDisplayed({ timeout: TIMEOUT_MS });
      for (const id of ['audio', 'jitter', 'karaoke', 'pointer', 'katex', 'csp']) {
        await browser.$(`#spike-${id}`).waitForDisplayed({ timeout: TIMEOUT_MS });
      }
    } finally {
      // E2E-каталог данных на Windows может пережить прогон (KI-024) — не оставляем автора.
      await setRole('student');
    }
  });
});
