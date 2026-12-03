// Вход в оболочку приложения через экран профилей (T-005.3) — общий шаг E2E-сценариев.
import { TIMEOUT_MS } from '../support/app.mjs';

/** Имя профиля, который создают E2E-сценарии. */
export const E2E_PROFILE_NAME = 'E2E';

/**
 * Ждёт экран профилей: форму создания (профилей нет) или список выбора.
 * @param {WebdriverIO.Browser} browser
 * @returns {Promise<'create' | 'pick'>}
 */
export async function waitForProfileScreen(browser) {
  const form = browser.$('[data-testid="profile-create-form"]');
  const option = browser.$('[data-testid="profile-option"]');
  await browser.waitUntil(async () => (await form.isExisting()) || (await option.isExisting()), {
    timeout: TIMEOUT_MS,
    timeoutMsg: 'экран выбора профиля не появился',
  });
  return (await form.isExisting()) ? 'create' : 'pick';
}

/**
 * Создаёт профиль или выбирает существующий и ждёт оболочку (`app-shell`).
 *
 * Без выбранного профиля стартовая страница закрыта экраном выбора. В свежей песочнице
 * профилей нет и сразу открыта форма; на Windows каталог данных общий (KI-024), и профиль
 * может остаться от прошлого запуска — тогда выбираем его.
 * @param {WebdriverIO.Browser} browser
 * @returns {Promise<void>}
 */
export async function enterShell(browser) {
  if ((await waitForProfileScreen(browser)) === 'create') {
    const form = browser.$('[data-testid="profile-create-form"]');
    await form.$('input[name="displayName"]').setValue(E2E_PROFILE_NAME);
    await form.$('button[type="submit"]').click();
  } else {
    await browser.$('[data-testid="profile-option"]').click();
  }
  await browser.$('[data-testid="app-shell"]').waitForExist({ timeout: TIMEOUT_MS });
}
