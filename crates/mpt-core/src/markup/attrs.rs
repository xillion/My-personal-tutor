//! Блок атрибутов `{key=value key="quoted value"}` (ADR-04, ADR-27 п. 4).

use super::diag::{Diagnostic, LineIndex};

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
#[allow(clippy::todo)] // T-102.3
pub(crate) fn parse_attrs(
    text: &str,
    base: usize,
    idx: &LineIndex<'_>,
) -> Result<(Vec<Attr>, usize), Diagnostic> {
    let _ = (text, base, idx);
    todo!("T-102.3")
}
