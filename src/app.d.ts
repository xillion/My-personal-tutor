// Глобальные типы приложения. Файл без import/export — объявления сливаются с типами Vite.

interface ImportMetaEnv {
  /**
   * `'1'` — сборка для E2E (`just build-e2e`, T-007): страница `/dev` доступна и вне
   * `vite dev`. В релизной сборке не задаётся.
   */
  readonly VITE_MPT_E2E?: string;
}
