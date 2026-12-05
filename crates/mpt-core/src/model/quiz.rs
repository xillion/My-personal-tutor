//! Упражнения (ADR-14): полный [`QuizItem`] с ответами (`quiz.yaml`, `quiz` урока в пакете),
//! вид для фронтенда [`QuizItemView`] без ответов, ответ ребёнка [`Answer`] и результат
//! проверки [`AnswerResult`] (`docs/02_COURSE_FORMAT.md` §1.4).
//!
//! **Правило 6 (CLAUDE.md):** `QuizItem` никогда не сериализуется в IPC. Фронтенду уходит
//! только `QuizItemView` (строит `mpt-core::quiz`, T-401), правильный ответ — только в
//! `AnswerResult` после проверки в Rust.
//!
//! Общие поля (`id`, `prompt`, `prompt_audio`, `targets`, `hint`, `explain`) повторены в каждой
//! структуре варианта: `#[serde(flatten)]` несовместим с `deny_unknown_fields`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::common::{CardTemplate, LocalizedText};

/// Тип упражнения — значение `type`; фильтр `types` в пулах экзамена.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum QuizType {
    /// Один вариант из нескольких.
    SingleChoice,
    /// Несколько вариантов.
    MultiChoice,
    /// Ввести ответ текстом.
    TypeAnswer,
    /// Собрать фразу из плиток.
    Assemble,
    /// Соединить пары.
    MatchPairs,
    /// Число с допуском.
    Numeric,
    /// Прослушать и выбрать.
    ListenChoose,
}

/// Нормализация ответа `type_answer` перед сравнением (ADR-14; семантика — T-401).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Normalize {
    /// Без учёта регистра.
    Case,
    /// Обрезать края и схлопнуть пробелы внутри.
    Trim,
    /// Типографские апострофы и кавычки → ASCII.
    Apostrophes,
    /// `ё` → `е`.
    Yo,
}

/// Нормализация по умолчанию — все правила.
fn default_normalize() -> Vec<Normalize> {
    vec![
        Normalize::Case,
        Normalize::Trim,
        Normalize::Apostrophes,
        Normalize::Yo,
    ]
}

/// Упражнение с правильным ответом — tagged union по `type`. Только для Rust.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum QuizItem {
    /// Один вариант.
    SingleChoice(SingleChoiceItem),
    /// Несколько вариантов.
    MultiChoice(MultiChoiceItem),
    /// Ввод текста.
    TypeAnswer(TypeAnswerItem),
    /// Сборка из плиток.
    Assemble(AssembleItem),
    /// Пары.
    MatchPairs(MatchPairsItem),
    /// Число.
    Numeric(NumericItem),
    /// На слух.
    ListenChoose(ListenChooseItem),
}

impl QuizItem {
    /// Тип упражнения.
    #[must_use]
    pub const fn quiz_type(&self) -> QuizType {
        match self {
            Self::SingleChoice(_) => QuizType::SingleChoice,
            Self::MultiChoice(_) => QuizType::MultiChoice,
            Self::TypeAnswer(_) => QuizType::TypeAnswer,
            Self::Assemble(_) => QuizType::Assemble,
            Self::MatchPairs(_) => QuizType::MatchPairs,
            Self::Numeric(_) => QuizType::Numeric,
            Self::ListenChoose(_) => QuizType::ListenChoose,
        }
    }

    /// Id упражнения, уникален в курсе.
    #[must_use]
    pub fn id(&self) -> &str {
        match self {
            Self::SingleChoice(q) => &q.id,
            Self::MultiChoice(q) => &q.id,
            Self::TypeAnswer(q) => &q.id,
            Self::Assemble(q) => &q.id,
            Self::MatchPairs(q) => &q.id,
            Self::Numeric(q) => &q.id,
            Self::ListenChoose(q) => &q.id,
        }
    }

    /// Id элементов словаря, которые тренирует упражнение (ADR-14).
    #[must_use]
    pub fn targets(&self) -> &[String] {
        match self {
            Self::SingleChoice(q) => &q.targets,
            Self::MultiChoice(q) => &q.targets,
            Self::TypeAnswer(q) => &q.targets,
            Self::Assemble(q) => &q.targets,
            Self::MatchPairs(q) => &q.targets,
            Self::Numeric(q) => &q.targets,
            Self::ListenChoose(q) => &q.targets,
        }
    }
}

/// `single_choice`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SingleChoiceItem {
    /// Id упражнения.
    pub id: String,
    /// Вопрос.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<LocalizedText>,
    /// Id элемента словаря, который озвучивается к вопросу.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_audio: Option<String>,
    /// Варианты.
    pub options: Vec<String>,
    /// Индекс верного варианта, с 0.
    pub answer: u32,
    /// Id элементов словаря.
    pub targets: Vec<String>,
    /// Подсказка (показывается по запросу, до ответа).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<LocalizedText>,
    /// Пояснение после ответа.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explain: Option<LocalizedText>,
}

/// `multi_choice`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MultiChoiceItem {
    /// Id упражнения.
    pub id: String,
    /// Вопрос.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<LocalizedText>,
    /// Озвучка элемента словаря.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_audio: Option<String>,
    /// Варианты.
    pub options: Vec<String>,
    /// Индексы всех верных вариантов, с 0.
    pub answers: Vec<u32>,
    /// Id элементов словаря.
    pub targets: Vec<String>,
    /// Подсказка.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<LocalizedText>,
    /// Пояснение.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explain: Option<LocalizedText>,
}

/// `type_answer`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TypeAnswerItem {
    /// Id упражнения.
    pub id: String,
    /// Вопрос.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<LocalizedText>,
    /// Озвучка элемента словаря.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_audio: Option<String>,
    /// Принимаемые ответы; первый показывается как правильный.
    pub accept: Vec<String>,
    /// Нормализация; по умолчанию — все правила.
    #[serde(default = "default_normalize")]
    pub normalize: Vec<Normalize>,
    /// Id элементов словаря.
    pub targets: Vec<String>,
    /// Подсказка.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<LocalizedText>,
    /// Пояснение.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explain: Option<LocalizedText>,
}

/// `assemble`: собрать `tokens` по порядку; плитки — `tokens` и `distractors` вперемешку.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AssembleItem {
    /// Id упражнения.
    pub id: String,
    /// Вопрос.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<LocalizedText>,
    /// Озвучка элемента словаря.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_audio: Option<String>,
    /// Правильная последовательность.
    pub tokens: Vec<String>,
    /// Лишние плитки.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub distractors: Vec<String>,
    /// Id элементов словаря.
    pub targets: Vec<String>,
    /// Подсказка.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<LocalizedText>,
    /// Пояснение.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explain: Option<LocalizedText>,
}

/// `match_pairs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MatchPairsItem {
    /// Id упражнения.
    pub id: String,
    /// Вопрос.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<LocalizedText>,
    /// Озвучка элемента словаря.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_audio: Option<String>,
    /// Верные пары `[левое, правое]`.
    pub pairs: Vec<[String; 2]>,
    /// Id элементов словаря.
    pub targets: Vec<String>,
    /// Подсказка.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<LocalizedText>,
    /// Пояснение.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explain: Option<LocalizedText>,
}

/// `numeric`: одно или несколько полей ввода числа (ADR-33 п. 3).
///
/// В YAML допустимы две записи: краткая — `answer` (+ `tolerance`, `unit`, `form`, `reduced`)
/// на уровне упражнения, это одно поле; полная — `answers: [{ answer, … }]`. Разбор приводит
/// обе к `answers` ([`NumericItemSource`]), сериализуется всегда полная запись.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "NumericItemSource")]
pub struct NumericItem {
    /// Id упражнения.
    pub id: String,
    /// Вопрос.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<LocalizedText>,
    /// Озвучка элемента словаря.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_audio: Option<String>,
    /// Поля ответа по порядку вида, 1..=[`NUMERIC_MAX_FIELDS`].
    pub answers: Vec<NumericField>,
    /// `true` — поле `i` ребёнка сравнивается с полем `i`; `false` — мультимножество
    /// (два корня уравнения в любом порядке).
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub ordered: bool,
    /// Id элементов словаря.
    pub targets: Vec<String>,
    /// Подсказка.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<LocalizedText>,
    /// Пояснение.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explain: Option<LocalizedText>,
}

/// Наибольшее число полей `numeric` (`quiz.too_many_fields`).
pub const NUMERIC_MAX_FIELDS: usize = 8;

/// Одно поле ответа `numeric`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NumericField {
    /// Верное значение: число YAML или строка (`1/2`, `1 1/2`, `0,(3)`, `1,5e-3`).
    pub answer: NumberLiteral,
    /// Допустимое абсолютное отклонение, ≥ 0; нет — точное равенство.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerance: Option<NumberLiteral>,
    /// Единица измерения, показывается рядом с полем ввода.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    /// Подпись поля (`x₁ =`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<LocalizedText>,
    /// Какой записью ребёнок должен ответить.
    #[serde(default, skip_serializing_if = "NumericForm::is_any")]
    pub form: NumericForm,
    /// Дробь несократима (только с `form: fraction`).
    #[serde(default, skip_serializing_if = "is_false")]
    pub reduced: bool,
}

/// Требуемая запись числа в поле `numeric` (ADR-33 п. 3).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NumericForm {
    /// Любая запись равного значения: `1/2` = `2/4` = `0,5`.
    #[default]
    Any,
    /// Обыкновенная дробь или смешанное число (`1/2`, `1 1/2`).
    Fraction,
    /// Десятичная запись: целое, десятичная дробь, периодическая `0,(3)`, экспонента.
    Decimal,
}

impl NumericForm {
    /// Значение по умолчанию (для `skip_serializing_if`).
    #[must_use]
    #[allow(clippy::trivially_copy_pass_by_ref)] // сигнатура `skip_serializing_if`
    pub const fn is_any(&self) -> bool {
        matches!(self, Self::Any)
    }
}

/// Число автора курса текстом. Из YAML/JSON принимается число (`25`, `0.5`, `1e3` —
/// записывается кратчайшим точным десятичным видом без экспоненты) или строка (`"1/2"`,
/// `1 1/2`, `0,(3)`, `6,022·10^23`). `NaN`/`inf` отвергаются при разборе. Грамматику
/// проверяет `mptc check` (`quiz.invalid_number`), значение — `mpt_core::quiz::parse_number`.
/// Сериализуется строкой.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, JsonSchema)]
#[serde(transparent)]
#[schemars(transparent)]
pub struct NumberLiteral(#[schemars(schema_with = "number_literal_schema")] pub String);

impl NumberLiteral {
    /// Текст числа.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for NumberLiteral {
    fn from(text: &str) -> Self {
        Self(text.to_owned())
    }
}

fn number_literal_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({
        "type": ["number", "string"],
        "description": "Число: YAML-число или строка `1/2`, `1 1/2`, `0,(3)`, `1,5e-3`, `1,5·10^-3`"
    })
}

impl<'de> Deserialize<'de> for NumberLiteral {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;

        impl serde::de::Visitor<'_> for Visitor {
            type Value = NumberLiteral;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a number or a number string")
            }

            fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<Self::Value, E> {
                Ok(NumberLiteral(v.to_string()))
            }

            fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<Self::Value, E> {
                Ok(NumberLiteral(v.to_string()))
            }

            fn visit_i128<E: serde::de::Error>(self, v: i128) -> Result<Self::Value, E> {
                Ok(NumberLiteral(v.to_string()))
            }

            fn visit_u128<E: serde::de::Error>(self, v: u128) -> Result<Self::Value, E> {
                Ok(NumberLiteral(v.to_string()))
            }

            fn visit_f64<E: serde::de::Error>(self, v: f64) -> Result<Self::Value, E> {
                if !v.is_finite() {
                    return Err(E::custom("number must be finite"));
                }
                // `Display` у `f64` — кратчайшая точная запись без экспоненты; `-0` → `0`.
                let v = if v == 0.0 { 0.0 } else { v };
                Ok(NumberLiteral(format!("{v}")))
            }

            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(NumberLiteral(v.to_owned()))
            }
        }

        deserializer.deserialize_any(Visitor)
    }
}

/// Исходная запись `numeric` в YAML/JSON: краткая (`answer` …) или полная (`answers`).
/// Ровно одна из них; при `answers` поля краткой записи запрещены — иначе ошибка разбора
/// (`yaml.invalid`). Схема `quiz.schema.json` описывает этот тип.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NumericItemSource {
    /// Id упражнения.
    pub id: String,
    /// Вопрос.
    #[serde(default)]
    pub prompt: Option<LocalizedText>,
    /// Озвучка элемента словаря.
    #[serde(default)]
    pub prompt_audio: Option<String>,
    /// Краткая запись: верное значение единственного поля.
    #[serde(default)]
    pub answer: Option<NumberLiteral>,
    /// Краткая запись: допуск.
    #[serde(default)]
    pub tolerance: Option<NumberLiteral>,
    /// Краткая запись: единица измерения.
    #[serde(default)]
    pub unit: Option<String>,
    /// Краткая запись: требуемая запись числа.
    #[serde(default)]
    pub form: Option<NumericForm>,
    /// Краткая запись: несократимая дробь.
    #[serde(default)]
    pub reduced: Option<bool>,
    /// Полная запись: поля по порядку.
    #[serde(default)]
    pub answers: Option<Vec<NumericField>>,
    /// Порядок полей важен (по умолчанию `true`).
    #[serde(default = "default_true")]
    pub ordered: bool,
    /// Id элементов словаря.
    pub targets: Vec<String>,
    /// Подсказка.
    #[serde(default)]
    pub hint: Option<LocalizedText>,
    /// Пояснение.
    #[serde(default)]
    pub explain: Option<LocalizedText>,
}

impl TryFrom<NumericItemSource> for NumericItem {
    type Error = String;

    fn try_from(src: NumericItemSource) -> Result<Self, Self::Error> {
        let short_extras = src.tolerance.is_some()
            || src.unit.is_some()
            || src.form.is_some()
            || src.reduced.is_some();
        let answers = match (src.answer, src.answers) {
            (Some(answer), None) => vec![NumericField {
                answer,
                tolerance: src.tolerance,
                unit: src.unit,
                label: None,
                form: src.form.unwrap_or_default(),
                reduced: src.reduced.unwrap_or(false),
            }],
            (None, Some(answers)) if !short_extras => answers,
            (None, Some(_)) => {
                return Err(
                    "`tolerance`, `unit`, `form`, `reduced` go inside `answers` items".to_owned(),
                );
            }
            (Some(_), Some(_)) => {
                return Err("use either `answer` or `answers`, not both".to_owned());
            }
            (None, None) => return Err("missing field `answer` or `answers`".to_owned()),
        };
        Ok(Self {
            id: src.id,
            prompt: src.prompt,
            prompt_audio: src.prompt_audio,
            answers,
            ordered: src.ordered,
            targets: src.targets,
            hint: src.hint,
            explain: src.explain,
        })
    }
}

const fn default_true() -> bool {
    true
}

#[allow(clippy::trivially_copy_pass_by_ref)] // сигнатура `skip_serializing_if`
const fn is_true(value: &bool) -> bool {
    *value
}

#[allow(clippy::trivially_copy_pass_by_ref)] // сигнатура `skip_serializing_if`
const fn is_false(value: &bool) -> bool {
    !*value
}

/// `listen_choose`: прослушать элемент словаря и выбрать вариант.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListenChooseItem {
    /// Id упражнения.
    pub id: String,
    /// Вопрос.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<LocalizedText>,
    /// Id элемента словаря, который звучит (обязательно).
    pub prompt_audio: String,
    /// Варианты.
    pub options: Vec<String>,
    /// Индекс верного варианта, с 0.
    pub answer: u32,
    /// Id элементов словаря.
    pub targets: Vec<String>,
    /// Подсказка.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<LocalizedText>,
    /// Пояснение.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explain: Option<LocalizedText>,
}

/// Упражнение для фронтенда: без ответов, `targets` и `explain` (правило 6).
///
/// Строит `mpt_core::quiz::view` (ADR-33). `targets` скрыты, потому что id элемента часто и есть
/// ответ (`Переведи: меч` → `sword`). Плитки `assemble` и колонки `match_pairs` перемешаны
/// с seed сессии, иначе порядок выдаёт ответ. Поля IPC — camelCase (`01_ARCHITECTURE.md` §4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuizItemView {
    /// Id упражнения.
    pub id: String,
    /// Вопрос.
    pub prompt: Option<LocalizedText>,
    /// У вопроса есть озвучка. Id элемента (`prompt_audio`) во фронтенд не уходит: у
    /// `listen_choose` он совпадает с верным вариантом. Звук запускает Rust по
    /// `(session_id, item_id)` — команда сессии квиза (T-403, ADR-25 п. 2).
    pub has_prompt_audio: bool,
    /// Подсказка.
    pub hint: Option<LocalizedText>,
    /// Шаблон карточки SRS, из которой построено упражнение; `None` — упражнение курса.
    /// Фронтенд по `(template, type)` выбирает строку-инструкцию i18n («Выбери перевод»):
    /// `prompt` карточки — только стимул (слово, определение, формула), ADR-33 п. 5.
    pub template: Option<CardTemplate>,
    /// Часть, зависящая от типа.
    #[serde(flatten)]
    pub body: QuizBodyView,
}

/// Поле ввода `numeric` в виде: без `answer` и `tolerance`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NumericFieldView {
    /// Подпись поля.
    pub label: Option<LocalizedText>,
    /// Единица измерения.
    pub unit: Option<String>,
    /// Требуемая запись: фронтенд показывает клавишу `/` и инструкцию.
    pub form: NumericForm,
    /// Требуется несократимая дробь.
    pub reduced: bool,
}

/// Часть [`QuizItemView`] по типу упражнения, tag `type`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum QuizBodyView {
    /// Варианты в авторском порядке.
    SingleChoice {
        /// Варианты.
        options: Vec<String>,
    },
    /// Варианты в авторском порядке.
    MultiChoice {
        /// Варианты.
        options: Vec<String>,
    },
    /// Только вопрос.
    TypeAnswer,
    /// Плитки: `tokens` и `distractors`, перемешанные.
    Assemble {
        /// Плитки.
        tiles: Vec<String>,
    },
    /// Колонки пар, каждая перемешана отдельно.
    MatchPairs {
        /// Левая колонка.
        left: Vec<String>,
        /// Правая колонка.
        right: Vec<String>,
    },
    /// Поля ввода чисел в порядке `answers`.
    Numeric {
        /// Поля: подпись, единица, требуемая запись — без ответов.
        fields: Vec<NumericFieldView>,
    },
    /// Варианты; звук — по `hasPromptAudio` через команду сессии.
    ListenChoose {
        /// Варианты.
        options: Vec<String>,
    },
}

/// Ответ ребёнка или правильный ответ в той же форме — tag `type` = тип упражнения.
///
/// Числа приходят текстом: разбор (`2,5` и `2.5`) — в Rust. Плитки и пары — тексты из вида
/// (`tiles`, `left`/`right`), а не индексы: одинаковые тексты неразличимы для ребёнка, поэтому
/// проверка сравнивает мультимножества (ADR-33 п. 3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Answer {
    /// Индекс варианта.
    SingleChoice {
        /// Индекс, с 0.
        index: u32,
    },
    /// Индексы выбранных вариантов.
    MultiChoice {
        /// Индексы, с 0.
        indices: Vec<u32>,
    },
    /// Введённый текст.
    TypeAnswer {
        /// Текст как ввёл ребёнок.
        text: String,
    },
    /// Плитки по порядку.
    Assemble {
        /// Тексты плиток.
        tokens: Vec<String>,
    },
    /// Составленные пары `[левое, правое]`, порядок пар не важен.
    MatchPairs {
        /// Пары: тексты из `left` и `right` вида.
        pairs: Vec<[String; 2]>,
    },
    /// Введённые числа, по одному тексту на поле в порядке вида.
    Numeric {
        /// Тексты чисел как ввёл ребёнок (`1 1/2`, `0,5 м`).
        values: Vec<String>,
    },
    /// Индекс варианта.
    ListenChoose {
        /// Индекс, с 0.
        index: u32,
    },
}

impl Answer {
    /// Тип упражнения, которому адресован ответ.
    #[must_use]
    pub const fn quiz_type(&self) -> QuizType {
        match self {
            Self::SingleChoice { .. } => QuizType::SingleChoice,
            Self::MultiChoice { .. } => QuizType::MultiChoice,
            Self::TypeAnswer { .. } => QuizType::TypeAnswer,
            Self::Assemble { .. } => QuizType::Assemble,
            Self::MatchPairs { .. } => QuizType::MatchPairs,
            Self::Numeric { .. } => QuizType::Numeric,
            Self::ListenChoose { .. } => QuizType::ListenChoose,
        }
    }
}

/// Результат `mpt_core::quiz::check_answer`. Срок следующего повторения добавляет DTO
/// повторения (T-402), а не этот тип.
///
/// `check_answer` всегда заполняет `expected` и `explanation`; сессия квиза (T-403) обнуляет
/// их, пока ребёнку положена ещё попытка (ADR-33 п. 4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnswerResult {
    /// Ответ верный.
    pub correct: bool,
    /// Правильный ответ; `None`, пока сессия даёт ещё попытку.
    /// Индексы `multi_choice` — по возрастанию; `numeric` — тексты полей в форме ответа
    /// автора (`1/2`, `1 1/2`, `0,5`, `1,5·10⁻³`), ADR-33 п. 4.
    pub expected: Option<Answer>,
    /// Пояснение (`explain` упражнения).
    pub explanation: Option<LocalizedText>,
    /// Верность каждого поля `numeric` в порядке вида (при `ordered: false` — по
    /// наибольшему паросочетанию); у остальных типов пусто.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<bool>,
}
