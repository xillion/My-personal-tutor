// Смоук E2E (T-007): окно открылось, на `/dev` кнопка `app_ping` показывает ответ Rust.
// Запуск: `just e2e` (сборка `just build-e2e` + этот файл). Тексты UI зависят от локали,
// поэтому проверки опираются на href, data-testid и эхо сообщения, а не на перевод.
import assert from 'node:assert/strict';
import { after, before, describe, it } from 'node:test';
import { startApp, TIMEOUT_MS } from '../support/app.mjs';

/** @type {import('../support/app.mjs').RunningApp} */
let app;

before(async () => {
  app = await startApp();
});

after(async () => {
  await app?.stop();
});

/**
 * Вводит `message` в поле `/dev`, жмёт Ping и ждёт, пока вывод не станет непустым и новым.
 * @param {string} message
 * @returns {Promise<string>} текст вывода `[data-testid=ping-output]`
 */
async function ping(message) {
  const { browser } = app;
  // `await`: в `execute()` элемент передаётся только найденным, а не цепочкой-обещанием.
  const input = await browser.$('[data-testid="ping-form"] input');
  const output = await browser.$('[data-testid="ping-output"]');
  const before = await output.getText();
  // Поле очищается и заполняется через DOM с событием `input`: Element Clear в WebDriver его
  // не шлёт (bind:value не увидел бы пустую строку), а ввод не-BMP символов msedgedriver не умеет.
  await browser.execute(
    (el, value) => {
      el.value = value;
      el.dispatchEvent(new Event('input', { bubbles: true }));
    },
    input,
    message,
  );
  await browser.$('[data-testid="ping-form"] button[type="submit"]').click();
  await browser.waitUntil(async () => {
    const text = await output.getText();
    return text !== '' && text !== before;
  });
  return output.getText();
}

describe('app smoke', () => {
  it('opens the main window on the start page', async () => {
    const { browser } = app;
    const handles = await browser.getWindowHandles();
    assert.equal(handles.length, 1);
    const heading = browser.$('h1');
    await heading.waitForDisplayed({ timeout: TIMEOUT_MS });
    assert.notEqual((await heading.getText()).trim(), '');
  });

  it('enters the shell after creating or choosing a profile (T-005.3)', async () => {
    const { browser } = app;
    // Без выбранного профиля стартовая страница закрыта экраном выбора. В свежей песочнице
    // профилей нет и сразу открыта форма; на Windows каталог данных общий (KI-024), и профиль
    // может остаться от прошлого запуска — тогда выбираем его.
    const form = browser.$('[data-testid="profile-create-form"]');
    const option = browser.$('[data-testid="profile-option"]');
    await browser.waitUntil(async () => (await form.isExisting()) || (await option.isExisting()), {
      timeout: TIMEOUT_MS,
      timeoutMsg: 'экран выбора профиля не появился',
    });
    if (await form.isExisting()) {
      await form.$('input[name="displayName"]').setValue('E2E');
      await form.$('button[type="submit"]').click();
    } else {
      await option.click();
    }
    await browser.$('[data-testid="app-shell"]').waitForExist({ timeout: TIMEOUT_MS });
  });

  it('navigates to /dev from the start page link', async () => {
    const { browser } = app;
    const link = browser.$('a[href="/dev"]');
    await link.waitForClickable({ timeout: TIMEOUT_MS });
    await link.click();
    await browser.$('[data-testid="ping-output"]').waitForExist({ timeout: TIMEOUT_MS });
    const path = await browser.execute(() => location.pathname);
    assert.equal(path, '/dev');
  });

  it('shows the app_ping reply from Rust', async () => {
    const text = await ping('ping-e2e');
    assert.ok(text.includes('ping-e2e'), text);
  });

  it('echoes Unicode text and updates on a repeated ping', async () => {
    const message = 'Привет, ёжик — 你好 👋';
    const first = await ping(message);
    assert.ok(first.includes(message), first);
    const second = await ping('second');
    assert.ok(second.includes('second') && !second.includes(message), second);
  });

  it('shows the app.invalid_argument code for an empty message', async () => {
    assert.match(await ping(''), /app\.invalid_argument/);
  });

  it('keeps app data in the sandbox directory (Linux)', async (t) => {
    const { browser, dataHome } = app;
    if (dataHome === null) {
      t.skip('Windows: каталог данных не переопределяется (KI-024)');
      return;
    }
    const main = browser.$('main');
    await browser.waitUntil(async () => (await main.getText()).includes(dataHome), {
      timeoutMsg: `каталог данных приложения не в песочнице ${dataHome}`,
    });
  });
});
