//! Лимиты распаковки (ADR-18, ADR-31 п. 5). Считаются по фактически прочитанным байтам, а не
//! по размерам из заголовков zip (их можно подделать).

const MIB: u64 = 1024 * 1024;

/// Лимиты импорта. [`Limits::default`] — значения ADR-31; тесты подставляют маленькие.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Размер файла `.mpt`, байт.
    pub max_archive_bytes: u64,
    /// Число записей в центральном каталоге.
    pub max_entries: u64,
    /// Сумма распакованных размеров всех записей, байт.
    pub max_total_bytes: u64,
    /// Распакованный размер одной записи, байт.
    pub max_entry_bytes: u64,
    /// Распакованный размер JSON-записи (`*.json` разбираются в памяти), байт.
    pub max_json_bytes: u64,
    /// Максимальный коэффициент `распаковано / сжато` записи…
    pub max_ratio: u64,
    /// …который проверяется, только когда распаковано больше этого числа байт (маленькие
    /// JSON сжимаются сильно и честно).
    pub ratio_threshold_bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_archive_bytes: 512 * MIB,
            max_entries: 10_000,
            max_total_bytes: 1024 * MIB,
            max_entry_bytes: 256 * MIB,
            max_json_bytes: 16 * MIB,
            max_ratio: 100,
            ratio_threshold_bytes: MIB,
        }
    }
}
