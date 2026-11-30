// Запуск приложения под WebDriver для E2E (T-007): tauri-driver + WebdriverIO (standalone).
//
// Схема: тест → WebdriverIO (`remote`) → tauri-driver (127.0.0.1:PORT) → нативный WebDriver
// (Linux: WebKitWebDriver, Windows: msedgedriver) → debug-бинарь `just build-e2e`.
// Установка драйверов — tests/e2e/README.md. Синхронизация — только ожидание условий
// (порт открыт, элемент появился), без фиксированных задержек.
import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync, rmSync } from 'node:fs';
import { connect } from 'node:net';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { remote } from 'webdriverio';

// tests/e2e/support → корень репозитория.
const ROOT = resolve(import.meta.dirname, '..', '..', '..');
const IS_WINDOWS = process.platform === 'win32';

/** Сколько ждать готовности tauri-driver и элементов UI (CI-раннеры бывают медленными). */
export const TIMEOUT_MS = 30_000;

/**
 * Путь к debug-бинарю: `MPT_E2E_APP` или `target/debug/my-personal-tutor[.exe]` (`just build-e2e`).
 * @returns {string}
 */
export function appPath() {
  const fromEnv = process.env['MPT_E2E_APP'];
  if (fromEnv) return resolve(fromEnv);
  return join(ROOT, 'target', 'debug', IS_WINDOWS ? 'my-personal-tutor.exe' : 'my-personal-tutor');
}

/**
 * Ждёт, пока на `port` начнут принимать TCP-соединения.
 * @param {number} port
 * @param {number} timeoutMs
 * @returns {Promise<void>}
 */
async function waitForPort(port, timeoutMs) {
  const deadline = Date.now() + timeoutMs;
  for (;;) {
    const open = await new Promise((done) => {
      const socket = connect({ host: '127.0.0.1', port });
      socket.once('connect', () => {
        socket.destroy();
        done(true);
      });
      socket.once('error', () => {
        socket.destroy();
        done(false);
      });
    });
    if (open) return;
    if (Date.now() > deadline)
      throw new Error(`tauri-driver не открыл порт ${port} за ${timeoutMs} мс`);
    // Пауза между попытками подключения (опрос условия), не синхронизация по времени.
    await new Promise((next) => setTimeout(next, 100));
  }
}

/**
 * @typedef {object} RunningApp
 * @property {WebdriverIO.Browser} browser сессия WebDriver с окном приложения
 * @property {string | null} dataHome временный XDG_DATA_HOME приложения (Linux), иначе `null`
 * @property {() => Promise<void>} stop закрыть сессию, остановить tauri-driver, удалить временные каталоги
 */

/**
 * Запускает tauri-driver и открывает сессию с приложением.
 *
 * На Linux каталоги данных приложения (XDG_DATA_HOME, XDG_CONFIG_HOME, XDG_CACHE_HOME)
 * перенаправляются во временный каталог: E2E не трогает данные пользователя. На Windows
 * каталоги берутся из Known Folders, переменными окружения не переопределяются (KI-024).
 * @returns {Promise<RunningApp>}
 */
export async function startApp() {
  const application = appPath();
  if (!existsSync(application)) {
    throw new Error(`нет бинаря ${application}: сначала just build-e2e (или запускайте just e2e)`);
  }
  const port = Number(process.env['MPT_E2E_DRIVER_PORT'] ?? 4444);
  const nativePort = port + 1;
  const args = ['--port', String(port), '--native-port', String(nativePort)];
  const nativeDriver = process.env['MPT_E2E_NATIVE_DRIVER'];
  if (nativeDriver) args.push('--native-driver', nativeDriver);

  /** @type {NodeJS.ProcessEnv} */
  const env = { ...process.env };
  let sandbox = null;
  let dataHome = null;
  if (!IS_WINDOWS) {
    sandbox = mkdtempSync(join(tmpdir(), 'mpt-e2e-'));
    dataHome = join(sandbox, 'data');
    env['XDG_DATA_HOME'] = dataHome;
    env['XDG_CONFIG_HOME'] = join(sandbox, 'config');
    env['XDG_CACHE_HOME'] = join(sandbox, 'cache');
  }

  const driver = spawn(process.env['MPT_E2E_TAURI_DRIVER'] ?? 'tauri-driver', args, {
    env,
    stdio: ['ignore', 'inherit', 'inherit'],
  });
  const exited = new Promise((_, fail) => {
    driver.once('error', (err) => fail(new Error(`tauri-driver не запустился: ${err.message}`)));
    driver.once('exit', (code) => fail(new Error(`tauri-driver завершился с кодом ${code}`)));
  });
  // Ошибку `exited` после штатной остановки никто не ждёт — не превращать её в unhandled.
  exited.catch(() => undefined);

  const cleanup = () => {
    driver.kill();
    if (sandbox) rmSync(sandbox, { recursive: true, force: true });
  };

  try {
    await Promise.race([waitForPort(port, TIMEOUT_MS), exited]);
    const browser = await Promise.race([
      remote({
        hostname: '127.0.0.1',
        port,
        logLevel: 'warn',
        waitforTimeout: TIMEOUT_MS,
        capabilities: {
          // Без browserName: WebdriverIO не скачивает драйвер браузера и не включает BiDi,
          // которого tauri-driver не поддерживает. `tauri:options` — расширение tauri-driver.
          'tauri:options': { application },
        },
      }),
      exited,
    ]);
    return {
      browser,
      dataHome,
      stop: async () => {
        try {
          await browser.deleteSession();
        } finally {
          cleanup();
        }
      },
    };
  } catch (err) {
    cleanup();
    throw err;
  }
}
