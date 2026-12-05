//! Состояние приложения (`docs/01_ARCHITECTURE.md` §4.1): БД за замком, часы, пути.
//!
//! БД открывается один раз в `setup` ([`AppState::open`]). Если открыть не удалось, ошибка
//! сохраняется, приложение стартует, а каждая команда БД возвращает её клон.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use mpt_core::clock::Clock;
use mpt_importer::CourseLayout;
use mpt_storage::Db;

use crate::error::{AppError, AppErrorCode};
use crate::review::{ReviewSessions, SharedReviewSessions};
use crate::vocab_media::ProfileMedia;

/// Имя файла БД в каталоге данных приложения.
pub const DB_FILE_NAME: &str = "mpt.sqlite3";

/// Пути приложения, вычисленные в `setup`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    /// Каталог данных (`app_data_dir`), тот же, что отдаёт `app_info.dataDir`.
    pub data_dir: PathBuf,
    /// Файл БД: `data_dir/mpt.sqlite3`.
    pub db_file: PathBuf,
}

impl AppPaths {
    /// Пути для каталога данных `data_dir`.
    #[must_use]
    pub fn new(data_dir: PathBuf) -> Self {
        let db_file = data_dir.join(DB_FILE_NAME);
        Self { data_dir, db_file }
    }
}

/// Общее состояние команд (`tauri::State<'_, AppState>`).
pub struct AppState {
    /// `Err` — БД не открылась в `setup`; команды БД возвращают клон ошибки.
    db: Result<Arc<Mutex<Db>>, AppError>,
    /// Источник времени: `SystemClock` в приложении, `FixedClock` в тестах.
    clock: Arc<dyn Clock>,
    /// Каталог данных и файл БД.
    paths: AppPaths,
    /// Раскладка курсов на диске (`courses/`, `import-staging/`).
    layout: CourseLayout,
    /// Медиа профилей (`profiles/<id>/media/`, ADR-32).
    media: ProfileMedia,
    /// Сериализует импорт и удаление курсов (замок БД на них не удерживается).
    library_lock: Arc<Mutex<()>>,
    /// Сессии повторения по профилям (T-402, ADR-34 п. 4).
    reviews: SharedReviewSessions,
}

impl AppState {
    /// Состояние из уже открытой (или не открывшейся) БД.
    #[must_use]
    pub fn new(db: Result<Db, AppError>, clock: Arc<dyn Clock>, paths: AppPaths) -> Self {
        let layout = CourseLayout::new(&paths.data_dir);
        let media = ProfileMedia::new(&paths.data_dir);
        Self {
            db: db.map(|db| Arc::new(Mutex::new(db))),
            clock,
            paths,
            layout,
            media,
            library_lock: Arc::new(Mutex::new(())),
            reviews: Arc::new(ReviewSessions::default()),
        }
    }

    /// Создаёт каталог данных и открывает в нём БД. Ошибки не прерывают запуск: они пишутся
    /// в лог (`tracing::error!`) и сохраняются в состоянии.
    #[must_use]
    pub fn open(paths: AppPaths, clock: Arc<dyn Clock>) -> Self {
        let db = open_db(&paths.data_dir, &paths.db_file);
        match &db {
            Ok(_) => tracing::debug!(path = %paths.db_file.display(), "database opened"),
            Err(err) => tracing::error!(
                path = %paths.db_file.display(),
                code = %err.code,
                error = %err.message,
                "database is unavailable"
            ),
        }
        Self::new(db, clock, paths)
    }

    /// Пути приложения.
    #[must_use]
    pub fn paths(&self) -> &AppPaths {
        &self.paths
    }

    /// Раскладка курсов на диске.
    #[must_use]
    pub fn layout(&self) -> &CourseLayout {
        &self.layout
    }

    /// Медиа профилей (`<data_dir>/profiles/<id>/media`).
    #[must_use]
    pub fn media(&self) -> &ProfileMedia {
        &self.media
    }

    /// Сессии повторения (в памяти, по профилям).
    #[must_use]
    pub fn reviews(&self) -> &SharedReviewSessions {
        &self.reviews
    }

    /// Выполняет `f` с БД и часами в `spawn_blocking` под замком.
    ///
    /// Отравленный замок снимается (`into_inner`) с предупреждением: транзакция `rusqlite`
    /// при панике откатывается в `Drop`, соединение остаётся пригодным.
    ///
    /// # Errors
    ///
    /// Сохранённая ошибка открытия БД, ошибка `f` или `app.internal`, если задача упала.
    pub async fn with_db<T: Send + 'static>(
        &self,
        f: impl FnOnce(&Db, &dyn Clock) -> Result<T, AppError> + Send + 'static,
    ) -> Result<T, AppError> {
        let db = self.db.clone()?;
        let clock = Arc::clone(&self.clock);
        tauri::async_runtime::spawn_blocking(move || {
            let guard = db.lock().unwrap_or_else(|poisoned: PoisonError<_>| {
                tracing::warn!("database mutex was poisoned by a panic; recovering");
                poisoned.into_inner()
            });
            f(&guard, clock.as_ref())
        })
        .await?
    }

    /// Выполняет `f` с БД, часами и раскладкой курсов в `spawn_blocking` под замком библиотеки.
    ///
    /// Замок библиотеки сериализует импорт и удаление (один за раз); замок БД внутри `f`
    /// берётся только на чтение строки курса и транзакцию, не на распаковку. Отравленные
    /// замки снимаются с предупреждением — как в [`AppState::with_db`].
    ///
    /// # Errors
    ///
    /// Сохранённая ошибка открытия БД, ошибка `f` или `app.internal`, если задача упала.
    pub async fn with_library<T: Send + 'static>(
        &self,
        f: impl FnOnce(&Mutex<Db>, &dyn Clock, &CourseLayout) -> Result<T, AppError> + Send + 'static,
    ) -> Result<T, AppError> {
        let db = self.db.clone()?;
        let clock = Arc::clone(&self.clock);
        let layout = self.layout.clone();
        let library_lock = Arc::clone(&self.library_lock);
        tauri::async_runtime::spawn_blocking(move || {
            let _library = library_lock
                .lock()
                .unwrap_or_else(|poisoned: PoisonError<_>| {
                    tracing::warn!("library mutex was poisoned by a panic; recovering");
                    poisoned.into_inner()
                });
            f(db.as_ref(), clock.as_ref(), &layout)
        })
        .await?
    }
}

/// `create_dir_all(data_dir)` и `Db::open(db_file)`.
fn open_db(data_dir: &Path, db_file: &Path) -> Result<Db, AppError> {
    std::fs::create_dir_all(data_dir).map_err(|err| {
        AppError::new(
            AppErrorCode::DbFailed,
            format!("cannot create data directory: {err}"),
        )
    })?;
    Ok(Db::open(db_file)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mpt_core::clock::FixedClock;

    fn clock() -> Arc<dyn Clock> {
        Arc::new(FixedClock::new(1_700_000_000_000))
    }

    fn paths() -> AppPaths {
        AppPaths::new(PathBuf::from("/data"))
    }

    #[test]
    fn db_file_is_inside_data_dir() {
        let paths = AppPaths::new(PathBuf::from("/data/dev.rnd-center.mpt"));
        assert_eq!(
            paths.db_file,
            Path::new("/data/dev.rnd-center.mpt").join("mpt.sqlite3")
        );
    }

    #[test]
    fn with_db_runs_closure_with_db_and_clock() {
        let state = AppState::new(Ok(Db::open_in_memory().unwrap()), clock(), paths());
        let got = tauri::async_runtime::block_on(
            state.with_db(|db, clock| Ok((db.schema_version()?, clock.now_ms()))),
        );
        assert_eq!(got, Ok((mpt_storage::SCHEMA_VERSION, 1_700_000_000_000)));
    }

    #[test]
    fn with_db_returns_stored_open_error() {
        let stored = AppError::new(AppErrorCode::DbMigrationFailed, "too new")
            .with_details(serde_json::json!({ "reason": "migration" }));
        let state = AppState::new(Err(stored.clone()), clock(), paths());
        let got = tauri::async_runtime::block_on(state.with_db(|_, _| Ok(())));
        assert_eq!(got, Err(stored));
    }

    #[test]
    fn layout_is_derived_from_data_dir() {
        let state = AppState::new(Ok(Db::open_in_memory().unwrap()), clock(), paths());
        assert_eq!(
            state.layout().courses_dir(),
            Path::new("/data").join("courses")
        );
        assert_eq!(
            state.layout().staging_dir(),
            Path::new("/data").join("import-staging")
        );
        assert_eq!(
            state.media().dir("00000000-0000-7000-8000-000000000001"),
            Path::new("/data")
                .join("profiles")
                .join("00000000-0000-7000-8000-000000000001")
                .join("media")
        );
    }

    #[test]
    fn with_library_provides_db_clock_and_layout() {
        let state = AppState::new(Ok(Db::open_in_memory().unwrap()), clock(), paths());
        let got = tauri::async_runtime::block_on(state.with_library(|db, clock, layout| {
            let db = db.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            Ok((
                db.schema_version()?,
                clock.now_ms(),
                layout.courses_dir().to_path_buf(),
            ))
        }));
        assert_eq!(
            got,
            Ok((
                mpt_storage::SCHEMA_VERSION,
                1_700_000_000_000,
                Path::new("/data").join("courses")
            ))
        );
    }

    #[test]
    fn with_library_returns_stored_open_error() {
        let stored = AppError::new(AppErrorCode::DbMigrationFailed, "too new")
            .with_details(serde_json::json!({ "reason": "migration" }));
        let state = AppState::new(Err(stored.clone()), clock(), paths());
        let got = tauri::async_runtime::block_on(state.with_library(|_, _, _| Ok(())));
        assert_eq!(got, Err(stored));
    }

    #[test]
    #[allow(
        clippy::panic,
        reason = "a panicking closure poisons the lock on purpose"
    )]
    fn with_db_recovers_from_poisoned_lock() {
        let state = AppState::new(Ok(Db::open_in_memory().unwrap()), clock(), paths());
        let panicked = tauri::async_runtime::block_on(
            state.with_db(|_, _| -> Result<(), AppError> { panic!("boom") }),
        );
        assert_eq!(
            panicked.map_err(|e| e.code),
            Err(AppErrorCode::Internal),
            "a panicking task maps to app.internal"
        );
        let got = tauri::async_runtime::block_on(state.with_db(|db, _| Ok(db.schema_version()?)));
        assert_eq!(got, Ok(mpt_storage::SCHEMA_VERSION));
    }

    #[test]
    fn open_creates_data_dir_and_db_file() {
        let root = std::env::temp_dir().join(format!("mpt-state-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let paths = AppPaths::new(root.join("nested"));
        let state = AppState::open(paths.clone(), clock());
        assert!(state.db.is_ok());
        assert!(paths.db_file.is_file());
        drop(state);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn open_stores_db_failed_when_data_dir_cannot_be_created() {
        let root = std::env::temp_dir().join(format!("mpt-state-file-{}", std::process::id()));
        std::fs::write(&root, b"not a directory").unwrap();
        let state = AppState::open(AppPaths::new(root.join("sub")), clock());
        let _ = std::fs::remove_file(&root);
        let got = tauri::async_runtime::block_on(state.with_db(|_, _| Ok(())));
        assert_eq!(got.map_err(|e| e.code), Err(AppErrorCode::DbFailed));
    }
}
