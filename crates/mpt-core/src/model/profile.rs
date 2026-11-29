//! Профиль ребёнка (`docs/03_DATA_MODEL.md`, таблица `profiles`).
//!
//! Serde-представление: поля `camelCase` (как DTO в IPC, `docs/01_ARCHITECTURE.md` §4),
//! `UiLevel` — строки `junior`/`middle`/`senior`, совпадающие со значениями колонки
//! `profiles.ui_level`. Типы не экспортируются в TS напрямую: `ProfileDto` строит T-006.

use serde::{Deserialize, Serialize};

/// Максимальная длина имени профиля после `trim`, в символах Unicode (`char`).
pub const DISPLAY_NAME_MAX_CHARS: usize = 40;

/// Аватар по умолчанию (совпадает с `DEFAULT` колонки `profiles.avatar`).
pub const DEFAULT_AVATAR: &str = "fox";

/// Максимальная длина id аватара в байтах.
pub const AVATAR_ID_MAX_LEN: usize = 32;

/// Уровень интерфейса (ADR-15; колонка `profiles.ui_level`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiLevel {
    /// Младший уровень.
    Junior,
    /// Средний уровень (по умолчанию, как `DEFAULT` в БД).
    #[default]
    Middle,
    /// Старший уровень.
    Senior,
}

impl UiLevel {
    /// Значение для колонки `profiles.ui_level`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Junior => "junior",
            Self::Middle => "middle",
            Self::Senior => "senior",
        }
    }

    /// Разбор значения колонки; `None` для неизвестной строки (регистр важен).
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "junior" => Some(Self::Junior),
            "middle" => Some(Self::Middle),
            "senior" => Some(Self::Senior),
            _ => None,
        }
    }
}

/// Профиль, как он хранится в БД.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    /// UUID v7, текст в нижнем регистре с дефисами (`Uuid::to_string`).
    pub id: String,
    /// Имя, уже нормализованное [`normalize_display_name`].
    pub display_name: String,
    /// Id аватара (см. [`is_valid_avatar_id`]).
    pub avatar: String,
    /// Уровень интерфейса.
    pub ui_level: UiLevel,
    /// Время создания, unix ms UTC (колонка `created_at`).
    pub created_at_ms: i64,
    /// Время архивации, unix ms UTC (колонка `archived_at`); `None` — профиль активен.
    pub archived_at_ms: Option<i64>,
}

/// Данные для создания профиля. Имя нормализуется при создании, id и время ставит хранилище.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewProfile {
    /// Имя как ввёл пользователь (до `trim`).
    pub display_name: String,
    /// Id аватара; UI передаёт его всегда (по умолчанию — [`DEFAULT_AVATAR`]).
    pub avatar: String,
    /// Уровень интерфейса.
    pub ui_level: UiLevel,
}

/// Частичное изменение профиля: `None` — поле не меняется. Пустой патч допустим.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfilePatch {
    /// Новое имя (нормализуется так же, как при создании).
    pub display_name: Option<String>,
    /// Новый id аватара.
    pub avatar: Option<String>,
    /// Новый уровень интерфейса.
    pub ui_level: Option<UiLevel>,
}

/// Почему имя профиля отвергнуто. Порядок проверок: `Empty` → `ForbiddenChar` → `TooLong`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DisplayNameError {
    /// После `trim` строка пуста.
    #[error("display name is empty")]
    Empty,
    /// Имя содержит запрещённый символ (первый найденный).
    #[error("display name contains forbidden character U+{:04X}", u32::from(*ch))]
    ForbiddenChar {
        /// Запрещённый символ.
        ch: char,
    },
    /// После `trim` больше [`DISPLAY_NAME_MAX_CHARS`] символов.
    #[error("display name has {len} characters, max is {max}")]
    TooLong {
        /// Фактическая длина в `char`.
        len: usize,
        /// Допустимый максимум.
        max: usize,
    },
}

/// Проверяет и нормализует имя профиля.
///
/// Семантика:
/// 1. `str::trim` — снимаются пробельные символы Unicode (`White_Space`) с краёв; внутренние
///    пробелы сохраняются как есть (не схлопываются). Unicode-нормализация (NFC) не делается.
/// 2. Пустой результат → [`DisplayNameError::Empty`].
/// 3. Запрещены (→ [`DisplayNameError::ForbiddenChar`]): управляющие символы `Cc`
///    (`char::is_control`: U+0000–U+001F, U+007F–U+009F, включая `\t`, `\n`, `\r`),
///    разделители строк/абзацев U+2028/U+2029 и управляющие символы направления текста
///    (U+061C, U+200E, U+200F, U+202A–U+202E, U+2066–U+2069). ZWJ (U+200D) и селекторы
///    вариантов разрешены: из них состоят эмодзи.
/// 4. Длина — число `char` (скалярных значений Unicode), не графем: эмодзи-последовательность
///    может занимать несколько символов. Больше [`DISPLAY_NAME_MAX_CHARS`] →
///    [`DisplayNameError::TooLong`].
///
/// Возвращает обрезанное имя, которое и сохраняется в БД.
pub fn normalize_display_name(raw: &str) -> Result<String, DisplayNameError> {
    let name = raw.trim();
    if name.is_empty() {
        return Err(DisplayNameError::Empty);
    }
    if let Some(ch) = name.chars().find(|&c| is_forbidden_name_char(c)) {
        return Err(DisplayNameError::ForbiddenChar { ch });
    }
    let len = name.chars().count();
    if len > DISPLAY_NAME_MAX_CHARS {
        return Err(DisplayNameError::TooLong {
            len,
            max: DISPLAY_NAME_MAX_CHARS,
        });
    }
    Ok(name.to_owned())
}

fn is_forbidden_name_char(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{2028}' | '\u{2029}' | '\u{061C}' | '\u{200E}' | '\u{200F}'
                | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
        )
}

/// Допустимый id аватара: 1–[`AVATAR_ID_MAX_LEN`] байт из `[a-z0-9-]`.
///
/// Список существующих аватаров знает только UI (T-005.3); хранилище проверяет лишь форму.
#[must_use]
pub fn is_valid_avatar_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= AVATAR_ID_MAX_LEN
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
