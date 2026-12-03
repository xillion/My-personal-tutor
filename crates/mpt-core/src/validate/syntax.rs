//! Синтаксические проверки значений: теги языков, id, semver, пути, glob, медиа (ADR-28).

use crate::markup::MediaKind;

/// Тег BCP-47 из поддерживаемого подмножества (ADR-28):
/// `language ["-" script] ["-" region] *("-" variant)`, регистр не важен.
/// `language` — 2–3 буквы ASCII; `script` — 4 буквы; `region` — 2 буквы или 3 цифры;
/// `variant` — 5–8 букв/цифр или цифра + 3 буквы/цифры. Расширения, `x-…`, extlang и
/// grandfathered-теги — `false`. Длина ≤ 35.
#[allow(clippy::todo)] // T-103.2
pub(crate) fn is_well_formed_lang(tag: &str) -> bool {
    let _ = tag;
    todo!("T-103.2")
}

/// Id урока, элемента, псевдонима, правила, упражнения, экзамена: `[a-z0-9-]{1,64}` (ADR-06).
#[allow(clippy::todo)] // T-103.2
pub(crate) fn is_valid_id(id: &str) -> bool {
    let _ = id;
    todo!("T-103.2")
}

/// Id курса: reverse-DNS, ≥ 2 метки `[a-z0-9-]+` через `.`, длина ≤ 128.
#[allow(clippy::todo)] // T-103.2
pub(crate) fn is_course_id(id: &str) -> bool {
    let _ = id;
    todo!("T-103.2")
}

/// SemVer 2.0: `MAJOR.MINOR.PATCH[-pre][+build]`, числа без ведущих нулей.
#[allow(clippy::todo)] // T-103.2
pub(crate) fn is_semver(version: &str) -> bool {
    let _ = version;
    todo!("T-103.2")
}

/// Разрешает путь из исходника `rel` относительно каталога `base` (оба относительно корня
/// курса, `base` — `""` для корня). Результат — нормализованный путь без `.`/`..`.
///
/// `None` (→ `path.invalid`): пустой `rel`, `rel` с `\` или управляющим символом, начинается с
/// `/`, со схемой (`^[A-Za-z][A-Za-z0-9+.-]*:`), результат пуст или выходит за корень. Пустые
/// сегменты и `.` пропускаются.
/// При `allow_parent = false` любой сегмент `..` — `None`.
#[allow(clippy::todo)] // T-103.2
pub(crate) fn resolve_path(base: &str, rel: &str, allow_parent: bool) -> Option<String> {
    let _ = (base, rel, allow_parent);
    todo!("T-103.2")
}

/// Сопоставление glob пула экзамена с путём: `*` — любые символы, кроме `/` (в том числе
/// ни одного), `?` — один символ, кроме `/`; остальное — буквально. Сегменты сравниваются
/// по числу: `*` не пересекает `/`.
#[allow(clippy::todo)] // T-103.2
pub(crate) fn glob_match(pattern: &str, path: &str) -> bool {
    let _ = (pattern, path);
    todo!("T-103.2")
}

/// Вид медиа по расширению (без учёта регистра): [`super::AUDIO_EXTENSIONS`] → `Audio`,
/// [`super::IMAGE_EXTENSIONS`] → `Image`, иначе `None`.
#[allow(clippy::todo)] // T-103.2
pub(crate) fn media_kind(path: &str) -> Option<MediaKind> {
    let _ = path;
    todo!("T-103.2")
}
