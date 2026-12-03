//! Блок атрибутов `{key=value key="quoted value"}` (ADR-04, ADR-27 п. 4).

use std::collections::HashSet;

use super::diag::{Diagnostic, DiagnosticKind, LineIndex};

/// Атрибут из блока `{…}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Attr {
    /// Ключ `[a-z][a-z0-9_-]*`.
    pub(crate) key: String,
    /// Значение без кавычек, escape-последовательности `\"` и `\\` раскрыты.
    pub(crate) value: String,
    /// Байтовое смещение ключа в полном исходнике (для диагностик).
    pub(crate) offset: usize,
}

/// Разбирает блок атрибутов в начале `text` (первый символ — `{`).
///
/// `base` — байтовое смещение `text` в полном исходнике (для `Attr::offset` и позиций ошибок).
/// Возвращает атрибуты в порядке записи и длину блока в байтах включая `}`. Ошибки:
/// `InvalidAttributes` (синтаксис, нет `}`, пустой блок `{}`), `DuplicateAttribute`.
/// Допустимость ключей и значений проверяет вызывающий. Сложность — линейная по длине блока.
pub(crate) fn parse_attrs(
    text: &str,
    base: usize,
    idx: &LineIndex<'_>,
) -> Result<(Vec<Attr>, usize), Diagnostic> {
    let bytes = text.as_bytes();
    // Первый символ — `{` (гарантия вызывающего).
    let mut i = 1;
    let mut attrs: Vec<Attr> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    i = skip_ws(bytes, i);

    // `{}` / `{ }` — пустой блок; конец текста или перенос строки без `}` — незакрытый блок.
    match bytes.get(i) {
        Some(&b'}') => return Err(invalid(idx, base, i, "empty attributes")),
        None | Some(&b'\n') | Some(&b'\r') => {
            return Err(invalid(idx, base, i, "unterminated attributes"));
        }
        _ => {}
    }

    loop {
        // Ключ `[a-z][a-z0-9_-]*`.
        let key_start = i;
        match bytes.get(i) {
            Some(&c) if c.is_ascii_lowercase() => i += 1,
            _ => return Err(invalid(idx, base, i, "expected key")),
        }
        while let Some(&c) = bytes.get(i) {
            if c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-' || c == b'_' {
                i += 1;
            } else {
                break;
            }
        }
        let key = text.get(key_start..i).unwrap_or("");
        if seen.contains(key) {
            return Err(idx.diag(
                base + key_start,
                DiagnosticKind::DuplicateAttribute {
                    key: key.to_string(),
                },
            ));
        }
        seen.insert(key.to_string());

        // `=`.
        if bytes.get(i) != Some(&b'=') {
            return Err(invalid(idx, base, i, "expected `=` after key"));
        }
        i += 1;

        // Значение: в кавычках (с `\"` и `\\`) или «голое».
        let mut value = String::new();
        match bytes.get(i) {
            Some(&b'"') => {
                i += 1;
                loop {
                    match bytes.get(i) {
                        None | Some(&b'\n') | Some(&b'\r') => {
                            return Err(invalid(idx, base, i, "unterminated quoted value"));
                        }
                        Some(&b'"') => {
                            i += 1;
                            break;
                        }
                        Some(&b'\\') => {
                            i += 1;
                            match bytes.get(i) {
                                Some(&b'"') => {
                                    value.push('"');
                                    i += 1;
                                }
                                Some(&b'\\') => {
                                    value.push('\\');
                                    i += 1;
                                }
                                _ => return Err(invalid(idx, base, i, "invalid escape")),
                            }
                        }
                        Some(_) => {
                            let n = char_len(text, i);
                            value.push_str(text.get(i..i + n).unwrap_or(""));
                            i += n;
                        }
                    }
                }
            }
            Some(&c) if is_bare(c) => {
                let value_start = i;
                while let Some(&c) = bytes.get(i) {
                    if is_bare(c) {
                        i += char_len(text, i);
                    } else {
                        break;
                    }
                }
                value = text.get(value_start..i).unwrap_or("").to_string();
            }
            _ => return Err(invalid(idx, base, i, "expected value")),
        }

        attrs.push(Attr {
            key: key.to_string(),
            value,
            offset: base + key_start,
        });

        // После пары: ws* `}` или ws+ следующая пара.
        let before = i;
        i = skip_ws(bytes, i);
        match bytes.get(i) {
            Some(&b'}') => {
                i += 1;
                return Ok((attrs, i));
            }
            None | Some(&b'\n') | Some(&b'\r') => {
                return Err(invalid(idx, base, i, "unterminated attributes"));
            }
            _ if i == before => {
                return Err(invalid(idx, base, i, "unexpected character"));
            }
            _ => {}
        }
    }
}

/// Пропускает пробелы и табы от `i`; возвращает индекс первого иного байта (или конца).
fn skip_ws(bytes: &[u8], mut i: usize) -> usize {
    while let Some(&c) = bytes.get(i) {
        if c == b' ' || c == b'\t' {
            i += 1;
        } else {
            break;
        }
    }
    i
}

/// Допустим ли байт в «голом» значении (всё, кроме пробельных, кавычки, скобок, `=`, переводов).
fn is_bare(c: u8) -> bool {
    !matches!(c, b' ' | b'\t' | b'"' | b'{' | b'}' | b'=' | b'\r' | b'\n')
}

/// Длина UTF-8-символа, начинающегося в байте `i` (граница символа гарантирована вызывающим).
fn char_len(text: &str, i: usize) -> usize {
    text.get(i..)
        .and_then(|s| s.chars().next())
        .map_or(1, |c| c.len_utf8())
}

/// `InvalidAttributes` в позиции `base + i`.
fn invalid(idx: &LineIndex<'_>, base: usize, i: usize, reason: &str) -> Diagnostic {
    idx.diag(
        base + i,
        DiagnosticKind::InvalidAttributes {
            reason: reason.to_string(),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markup::diag::Pos;

    /// Разбирает `text` как полный исходник (base = 0).
    fn parse(text: &str) -> Result<(Vec<Attr>, usize), Diagnostic> {
        let idx = LineIndex::new(text);
        parse_attrs(text, 0, &idx)
    }

    fn pos(line: u32, col: u32) -> Pos {
        Pos { line, col }
    }

    #[test]
    fn parses_two_bare_attrs_with_offsets() {
        let (attrs, consumed) = parse("{w=knight hl=blue} drew").unwrap();
        assert_eq!(consumed, 18);
        assert_eq!(attrs.len(), 2);
        assert_eq!(attrs[0].key, "w");
        assert_eq!(attrs[0].value, "knight");
        assert_eq!(attrs[0].offset, 1);
        assert_eq!(attrs[1].key, "hl");
        assert_eq!(attrs[1].value, "blue");
        assert_eq!(attrs[1].offset, 10);
    }

    #[test]
    fn parses_quoted_cyrillic_value() {
        let (attrs, consumed) = parse("{note=\"ударение на 1-й слог\"}").unwrap();
        assert_eq!(consumed, "{note=\"ударение на 1-й слог\"}".len());
        assert_eq!(attrs.len(), 1);
        assert_eq!(attrs[0].key, "note");
        assert_eq!(attrs[0].value, "ударение на 1-й слог");
    }

    #[test]
    fn parses_quoted_escapes_braces_and_spaces() {
        let (attrs, _) = parse("{say=\"a \\\"b\\\" c\"}").unwrap();
        assert_eq!(attrs[0].key, "say");
        assert_eq!(attrs[0].value, "a \"b\" c");

        let (attrs, _) = parse("{note=\"a \\\\ b } c\"}").unwrap();
        assert_eq!(attrs[0].value, "a \\ b } c");
    }

    #[test]
    fn parses_comma_separated_and_path_attrs() {
        let (attrs, _) = parse("{style=b,u}").unwrap();
        assert_eq!(attrs[0].key, "style");
        assert_eq!(attrs[0].value, "b,u");

        let (attrs, _) = parse("{audio=audio/story.wav lang=en}").unwrap();
        assert_eq!(attrs.len(), 2);
        assert_eq!(
            (attrs[0].key.as_str(), attrs[0].value.as_str()),
            ("audio", "audio/story.wav")
        );
        assert_eq!(
            (attrs[1].key.as_str(), attrs[1].value.as_str()),
            ("lang", "en")
        );
    }

    #[test]
    fn reports_empty_block_at_closing_brace() {
        let err = parse("{}").unwrap_err();
        assert_eq!(err.kind.code(), "markup.invalid_attrs");
        assert_eq!(err.pos, pos(1, 2));
        assert!(matches!(
            err.kind,
            DiagnosticKind::InvalidAttributes { ref reason } if reason == "empty attributes"
        ));

        let err = parse("{ }").unwrap_err();
        assert_eq!(err.pos, pos(1, 3));
    }

    #[test]
    fn reports_duplicate_key_at_second_key() {
        let err = parse("{w=a w=b}").unwrap_err();
        assert_eq!(err.kind.code(), "markup.duplicate_attr");
        assert_eq!(err.pos, pos(1, 6));
        assert!(matches!(
            err.kind,
            DiagnosticKind::DuplicateAttribute { ref key } if key == "w"
        ));
    }

    #[test]
    fn reports_each_syntax_error_with_position() {
        // (вход, код, строка, колонка)
        let cases: &[(&str, &str, u32, u32)] = &[
            ("{a=1", "markup.invalid_attrs", 1, 5), // нет `}` (unterminated)
            ("{1=x}", "markup.invalid_attrs", 1, 2), // плохой ключ
            ("{a b=1}", "markup.invalid_attrs", 1, 3), // нет `=`
            ("{a=}", "markup.invalid_attrs", 1, 4), // пустое значение
            ("{a=\"\\x\"}", "markup.invalid_attrs", 1, 6), // неизвестный escape
            ("{a=\"b", "markup.invalid_attrs", 1, 6), // незакрытая кавычка
            ("{a=1=2}", "markup.invalid_attrs", 1, 5), // неожиданный символ
        ];
        for (input, code, line, col) in cases {
            let err = parse(input).unwrap_err();
            assert_eq!(err.kind.code(), *code, "{input}");
            assert_eq!(err.pos, pos(*line, *col), "{input}");
        }
    }

    #[test]
    fn counts_columns_in_chars_before_error() {
        // Перед повторным ключом — кириллица (6 символов, 12 байт): колонка считается по символам.
        let err = parse("{w=рыцарь w=x}").unwrap_err();
        assert_eq!(err.kind.code(), "markup.duplicate_attr");
        assert_eq!(err.pos, pos(1, 11));
    }

    proptest::proptest! {
        #[test]
        fn does_not_panic_and_consumed_ends_with_brace(
            text in proptest::string::string_regex("[:{}=\" a-z\n\\\\]{0,60}").unwrap()
        ) {
            let idx = LineIndex::new(&text);
            if let Ok((_, consumed)) = parse_attrs(&text, 0, &idx) {
                proptest::prop_assert!(consumed <= text.len());
                let ends_with_brace = text.get(..consumed).is_some_and(|s| s.ends_with('}'));
                proptest::prop_assert!(ends_with_brace);
            }
        }
    }
}
