//! Синтаксические проверки значений: теги языков, id, semver, пути, glob, медиа (ADR-28).

use crate::markup::MediaKind;

/// Тег BCP-47 из поддерживаемого подмножества (ADR-28):
/// `language ["-" script] ["-" region] *("-" variant)`, регистр не важен.
/// `language` — 2–3 буквы ASCII; `script` — 4 буквы; `region` — 2 буквы или 3 цифры;
/// `variant` — 5–8 букв/цифр или цифра + 3 буквы/цифры. Расширения, `x-…`, extlang и
/// grandfathered-теги — `false`. Длина ≤ 35.
pub(crate) fn is_well_formed_lang(tag: &str) -> bool {
    if tag.is_empty() || tag.len() > 35 {
        return false;
    }
    if !tag.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return false;
    }
    let mut parts = tag.split('-');
    let Some(language) = parts.next() else {
        return false;
    };
    if !(2..=3).contains(&language.len()) || !is_ascii_alpha(language) {
        return false;
    }
    let mut rest = parts.peekable();
    // Скрипт — только сразу после языка.
    if rest
        .peek()
        .is_some_and(|part| part.len() == 4 && is_ascii_alpha(part))
    {
        rest.next();
    }
    // Регион — один раз после языка или скрипта.
    if rest.peek().is_some_and(|part| is_region(part)) {
        rest.next();
    }
    rest.all(is_variant)
}

/// Id урока, элемента, псевдонима, правила, упражнения, экзамена: `[a-z0-9-]{1,64}` (ADR-06).
pub(crate) fn is_valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Id курса: reverse-DNS, ≥ 2 метки `[a-z0-9-]+` через `.`, длина ≤ 128.
pub(crate) fn is_course_id(id: &str) -> bool {
    if id.len() > 128 {
        return false;
    }
    let mut labels = 0;
    for label in id.split('.') {
        labels += 1;
        if label.is_empty()
            || !label
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return false;
        }
    }
    labels >= 2
}

/// SemVer 2.0: `MAJOR.MINOR.PATCH[-pre][+build]`, числа без ведущих нулей.
pub(crate) fn is_semver(version: &str) -> bool {
    let (rest, build) = match version.split_once('+') {
        Some((rest, build)) => (rest, Some(build)),
        None => (version, None),
    };
    let (core, pre) = match rest.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (rest, None),
    };

    let mut core_parts = core.split('.');
    let (Some(major), Some(minor), Some(patch), None) = (
        core_parts.next(),
        core_parts.next(),
        core_parts.next(),
        core_parts.next(),
    ) else {
        return false;
    };
    if !numeric_ident(major) || !numeric_ident(minor) || !numeric_ident(patch) {
        return false;
    }

    let pre_ok = pre.is_none_or(|pre| pre.split('.').all(pre_ident));
    let build_ok = build.is_none_or(|build| build.split('.').all(non_empty_ident));
    pre_ok && build_ok
}

/// Разрешает путь из исходника `rel` относительно каталога `base` (оба относительно корня
/// курса, `base` — `""` для корня). Результат — нормализованный путь без `.`/`..`.
///
/// `None` (→ `path.invalid`): пустой `rel`, `rel` с `\` или управляющим символом, начинается с
/// `/`, со схемой (`^[A-Za-z][A-Za-z0-9+.-]*:`), результат пуст или выходит за корень. Пустые
/// сегменты и `.` пропускаются.
/// При `allow_parent = false` любой сегмент `..` — `None`.
pub(crate) fn resolve_path(base: &str, rel: &str, allow_parent: bool) -> Option<String> {
    if rel.is_empty() {
        return None;
    }
    if rel.contains('\\') || rel.chars().any(char::is_control) {
        return None;
    }
    if rel.starts_with('/') || has_scheme(rel) {
        return None;
    }

    let mut stack: Vec<&str> = Vec::new();
    if !base.is_empty() {
        stack.extend(base.split('/'));
    }
    for segment in rel.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                if !allow_parent {
                    return None;
                }
                stack.pop()?;
            }
            other => stack.push(other),
        }
    }
    if stack.is_empty() {
        return None;
    }
    Some(stack.join("/"))
}

/// Сопоставление glob пула экзамена с путём: `*` — любые символы, кроме `/` (в том числе
/// ни одного), `?` — один символ, кроме `/`; остальное — буквально. Сегменты сравниваются
/// по числу: `*` не пересекает `/`.
pub(crate) fn glob_match(pattern: &str, path: &str) -> bool {
    let mut patterns = pattern.split('/');
    let mut segments = path.split('/');
    loop {
        match (patterns.next(), segments.next()) {
            (Some(pattern), Some(segment)) => {
                if !glob_segment(pattern, segment) {
                    return false;
                }
            }
            (None, None) => return true,
            _ => return false,
        }
    }
}

/// Вид медиа по расширению (без учёта регистра): [`super::AUDIO_EXTENSIONS`] → `Audio`,
/// [`super::IMAGE_EXTENSIONS`] → `Image`, иначе `None`.
pub(crate) fn media_kind(path: &str) -> Option<MediaKind> {
    let segment = path.rsplit('/').next()?;
    let (_, extension) = segment.rsplit_once('.')?;
    if extension.is_empty() {
        return None;
    }
    if super::AUDIO_EXTENSIONS
        .iter()
        .any(|ext| ext.eq_ignore_ascii_case(extension))
    {
        Some(MediaKind::Audio)
    } else if super::IMAGE_EXTENSIONS
        .iter()
        .any(|ext| ext.eq_ignore_ascii_case(extension))
    {
        Some(MediaKind::Image)
    } else {
        None
    }
}

fn is_ascii_alpha(s: &str) -> bool {
    s.bytes().all(|b| b.is_ascii_alphabetic())
}

fn is_region(s: &str) -> bool {
    (s.len() == 2 && is_ascii_alpha(s)) || (s.len() == 3 && s.bytes().all(|b| b.is_ascii_digit()))
}

fn is_variant(s: &str) -> bool {
    let len = s.len();
    let shape = (5..=8).contains(&len)
        || (len == 4 && s.as_bytes().first().is_some_and(u8::is_ascii_digit));
    shape && s.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// Числовой идентификатор ядра semver: цифры, без ведущего нуля, влезает в `u64`.
fn numeric_ident(s: &str) -> bool {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    if s.len() > 1 && s.starts_with('0') {
        return false;
    }
    s.parse::<u64>().is_ok()
}

/// Идентификатор `pre`/`build`: непустой `[0-9A-Za-z-]`.
fn non_empty_ident(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// Идентификатор `pre`: как [`non_empty_ident`], но чисто цифровой — без ведущего нуля.
fn pre_ident(s: &str) -> bool {
    if !non_empty_ident(s) {
        return false;
    }
    if s.bytes().all(|b| b.is_ascii_digit()) {
        return s == "0" || !s.starts_with('0');
    }
    true
}

/// Есть ли у пути схема `^[A-Za-z][A-Za-z0-9+.-]*:`.
fn has_scheme(s: &str) -> bool {
    let Some(colon) = s.find(':') else {
        return false;
    };
    let Some(scheme) = s.get(..colon) else {
        return false;
    };
    let mut bytes = scheme.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    first.is_ascii_alphabetic()
        && bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'.' | b'-'))
}

/// Сопоставление одного сегмента по `*`/`?` (итеративный откат к последней `*`).
fn glob_segment(pattern: &str, path: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let path: Vec<char> = path.chars().collect();
    let (mut pi, mut si) = (0, 0);
    let mut star: Option<usize> = None;
    let mut star_si = 0;

    while si < path.len() {
        match pattern.get(pi) {
            Some('?') => {
                pi += 1;
                si += 1;
            }
            Some('*') => {
                star = Some(pi);
                star_si = si;
                pi += 1;
            }
            Some(c) if Some(c) == path.get(si) => {
                pi += 1;
                si += 1;
            }
            _ => {
                let Some(star_pi) = star else {
                    return false;
                };
                pi = star_pi + 1;
                star_si += 1;
                si = star_si;
            }
        }
    }
    while pattern.get(pi) == Some(&'*') {
        pi += 1;
    }
    pi == pattern.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn is_well_formed_lang_accepts_supported_tags() {
        for tag in [
            "en",
            "EN",
            "en-US",
            "en-us",
            "ru",
            "haw",
            "zh-Hant",
            "zh-Hant-TW",
            "es-419",
            "sr-Latn-RS",
            "de-CH-1901",
            "sl-rozaj",
            "ca-valencia",
        ] {
            assert!(is_well_formed_lang(tag), "expected `{tag}` to be valid");
        }
    }

    #[test]
    fn is_well_formed_lang_rejects_unsupported_tags() {
        let long = "a".repeat(36);
        for tag in [
            "",
            "e",
            "english",
            "en_US",
            "en-",
            "-en",
            "en--US",
            "x-foo",
            "i-klingon",
            "en-a-bbb",
            "zh-yue",
            "en-US-x-twain",
            "en-USA",
            "en-Latn-Latn",
            "ру",
            long.as_str(),
        ] {
            assert!(!is_well_formed_lang(tag), "expected `{tag}` to be invalid");
        }
    }

    #[test]
    fn is_valid_id_accepts_lowercase_ids_1_to_64_bytes() {
        assert!(is_valid_id("a"));
        assert!(is_valid_id("01-knight"));
        assert!(is_valid_id(&"a".repeat(64)));
        assert!(!is_valid_id(""));
        assert!(!is_valid_id(&"a".repeat(65)));
        assert!(!is_valid_id("Knight"));
        assert!(!is_valid_id("a_b"));
        assert!(!is_valid_id("a b"));
    }

    #[test]
    fn is_course_id_requires_at_least_two_lowercase_labels() {
        assert!(is_course_id("org.example"));
        assert!(is_course_id("org.example.english-a1"));
        assert!(!is_course_id("example"));
        assert!(!is_course_id("org..example"));
        assert!(!is_course_id(".example"));
        assert!(!is_course_id("org.Example"));
        assert!(!is_course_id(""));
        assert!(!is_course_id(&format!("{}.x", "a".repeat(127))));
    }

    #[test]
    fn is_semver_accepts_strict_semver_2() {
        for version in [
            "1.0.0",
            "0.1.0-alpha.1",
            "1.0.0+build.5",
            "1.0.0-rc.1+b",
            "0.0.0-0",
        ] {
            assert!(is_semver(version), "expected `{version}` to be valid");
        }
    }

    #[test]
    fn is_semver_rejects_malformed_versions() {
        for version in [
            "1.0",
            "01.0.0",
            "1.0.0-01",
            "1.0.0-",
            "1.0.0+",
            "v1.0.0",
            "1.0.0-a..b",
            "1.0.0.0",
            "1.0.0-a+b+c",
            "",
        ] {
            assert!(!is_semver(version), "expected `{version}` to be invalid");
        }
        assert!(!is_semver(&format!("{}.0.0", u64::MAX as u128 + 1)));
    }

    #[test]
    fn resolve_path_normalizes_relative_paths() {
        assert_eq!(
            resolve_path("lessons/01", "images/a.png", true).as_deref(),
            Some("lessons/01/images/a.png")
        );
        assert_eq!(
            resolve_path("lessons/01", "../shared/a.png", true).as_deref(),
            Some("lessons/shared/a.png")
        );
        assert_eq!(resolve_path("lessons/01", "../../../a.png", true), None);
        assert_eq!(
            resolve_path("", "./lessons//01-knight/", false).as_deref(),
            Some("lessons/01-knight")
        );
        assert_eq!(resolve_path("", "lessons/../x", false), None);
        assert_eq!(resolve_path("", "C:/x", true), None);
        assert_eq!(resolve_path("", "/x", true), None);
        assert_eq!(resolve_path("", "a\\b", true), None);
        assert_eq!(resolve_path("", "", true), None);
        assert_eq!(resolve_path("", ".", true), None);
        assert_eq!(resolve_path("", "a\u{0}b", true), None);
        assert_eq!(resolve_path("", "http://example.com/a", true), None);
        assert_eq!(resolve_path("", "a/b:c", true).as_deref(), Some("a/b:c"));
    }

    #[test]
    fn glob_match_crosses_segments_and_wildcards() {
        assert!(glob_match(
            "lessons/0*-*/quiz.yaml",
            "lessons/02-castle/quiz.yaml"
        ));
        assert!(!glob_match("lessons/*/quiz.yaml", "lessons/a/b/quiz.yaml"));
        assert!(glob_match("lessons/0?/quiz.yaml", "lessons/01/quiz.yaml"));
        assert!(glob_match("*", ""));
        assert!(glob_match("", ""));
        assert!(!glob_match("*", "a/b"));
        assert!(!glob_match("A", "a"));
        assert!(glob_match("a?c", "abc"));
        assert!(glob_match("*a*b*", "xxaxxbyy"));
        assert!(!glob_match("*a*b*", "xxayy"));
    }

    #[test]
    fn media_kind_uses_last_extension_case_insensitively() {
        assert_eq!(media_kind("A.WAV"), Some(MediaKind::Audio));
        assert_eq!(media_kind("audio/x.Mp3"), Some(MediaKind::Audio));
        assert_eq!(media_kind("x.Jpeg"), Some(MediaKind::Image));
        assert_eq!(media_kind("x.SVG"), Some(MediaKind::Image));
        assert_eq!(media_kind("x.gif"), None);
        assert_eq!(media_kind("noext"), None);
        assert_eq!(media_kind("dir.png/file"), None);
        assert_eq!(media_kind("x."), None);
        assert_eq!(media_kind(".wav"), Some(MediaKind::Audio));
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(256))]

        #[test]
        fn syntax_functions_do_not_panic_on_arbitrary_strings(
            a in any::<String>(),
            b in any::<String>(),
        ) {
            let _ = is_well_formed_lang(&a);
            let _ = is_valid_id(&a);
            let _ = is_course_id(&a);
            let _ = is_semver(&a);
            let _ = resolve_path(&a, &b, true);
            let _ = glob_match(&a, &b);
            let _ = media_kind(&a);
        }

        #[test]
        fn resolved_paths_are_normalized_relative_paths(
            base in any::<String>(),
            rel in any::<String>(),
        ) {
            // `base` — доверенный нормализованный каталог; произвольный base вне контракта.
            let base_ok = base.is_empty()
                || (!base.starts_with('/')
                    && !base.contains('\\')
                    && !base.chars().any(char::is_control)
                    && base
                        .split('/')
                        .all(|segment| !segment.is_empty() && segment != "." && segment != ".."));
            prop_assume!(base_ok);
            if let Some(path) = resolve_path(&base, &rel, true) {
                prop_assert!(!path.starts_with('/'));
                prop_assert!(!path.contains('\\'));
                prop_assert!(path.split('/').all(|segment| !segment.is_empty()));
                prop_assert!(path.split('/').all(|segment| segment != ".."));
            }
        }
    }
}
