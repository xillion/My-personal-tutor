//! Установленные курсы и статус уроков в библиотеке (`docs/03_DATA_MODEL.md`, таблицы
//! `courses`, `lesson_progress`; ADR-18, ADR-31).
//!
//! Типы не экспортируются в TS напрямую: DTO библиотеки объявляет `src-tauri`
//! (`commands/library.rs`).

use super::course::Manifest;

/// Статус курса (колонка `courses.status`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CourseStatus {
    /// Установлен, файлы лежат в `install_path`.
    Installed,
    /// Удалён родителем: файлы удалены, прогресс сохранён (элементы `retired`, карточки
    /// `suspended`). Повторный импорт восстанавливает курс.
    Removed,
}

impl CourseStatus {
    /// Значение для колонки `courses.status`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Installed => "installed",
            Self::Removed => "removed",
        }
    }

    /// Разбор значения колонки; неизвестное значение — `None` (→ `StorageError::Corrupt`).
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "installed" => Some(Self::Installed),
            "removed" => Some(Self::Removed),
            _ => None,
        }
    }
}

/// Курс в БД: манифест активной версии и сведения об установке (строка `courses`).
///
/// Колонки `version`, `format_version`, `title_json`, `subject`, `content_lang`,
/// `content_hash` — денормализованные копии полей `manifest` (для запросов); источник
/// истины — `manifest_json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledCourse {
    /// Манифест установленной версии.
    pub manifest: Manifest,
    /// Абсолютный путь каталога версии (`<data>/courses/<id>/<version>-<hash12>`, ADR-31).
    /// У удалённого курса — путь последней установки (каталога уже нет).
    pub install_path: String,
    /// Статус.
    pub status: CourseStatus,
    /// Первая установка, unix ms UTC (не меняется при обновлении и восстановлении).
    pub installed_at_ms: i64,
    /// Последнее изменение строки (обновление, удаление, восстановление), unix ms UTC.
    pub updated_at_ms: i64,
}

/// Статус урока у профиля (колонка `lesson_progress.status`); нет строки — `New`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum LessonProgressStatus {
    /// Не открывался.
    #[default]
    New,
    /// Начат.
    Started,
    /// Пройден.
    Completed,
}

impl LessonProgressStatus {
    /// Значение для колонки `lesson_progress.status`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::New => "new",
            Self::Started => "started",
            Self::Completed => "completed",
        }
    }

    /// Разбор значения колонки; неизвестное значение — `None` (→ `StorageError::Corrupt`).
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "new" => Some(Self::New),
            "started" => Some(Self::Started),
            "completed" => Some(Self::Completed),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn course_status_round_trips_through_column_value() {
        for status in [CourseStatus::Installed, CourseStatus::Removed] {
            assert_eq!(CourseStatus::parse(status.as_str()), Some(status));
        }
        assert_eq!(CourseStatus::parse("deleted"), None);
    }

    #[test]
    fn lesson_status_round_trips_through_column_value() {
        for status in [
            LessonProgressStatus::New,
            LessonProgressStatus::Started,
            LessonProgressStatus::Completed,
        ] {
            assert_eq!(LessonProgressStatus::parse(status.as_str()), Some(status));
        }
        assert_eq!(LessonProgressStatus::parse("done"), None);
    }
}
