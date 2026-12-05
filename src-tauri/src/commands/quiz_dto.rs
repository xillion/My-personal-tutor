//! IPC-зеркала типов упражнения `mpt_core::model::quiz` (ADR-25: specta только в `src-tauri`).
//!
//! Общие для повторения (T-402) и квизов курса (T-403). Форма JSON совпадает с типами ядра
//! (`camelCase`, tag `type`), поэтому соответствие проверяет тест сериализации: DTO и тип
//! ядра дают один и тот же JSON. В виде нет ответов (правило 6, ADR-33 п. 2).

use std::collections::BTreeMap;

use mpt_core::model::{
    Answer, AnswerResult, CardTemplate, NumericFieldView, NumericForm, QuizBodyView, QuizItemView,
};
use serde::{Deserialize, Serialize};

/// Текст на нескольких языках: BCP-47 → строка.
pub type LocalizedTextDto = BTreeMap<String, String>;

/// Шаблон карточки SRS. В TS — `"recognize" | "recall" | …`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum CardTemplateDto {
    /// Узнать: стимул — слово, выбрать перевод/определение.
    Recognize,
    /// Вспомнить: стимул — перевод/определение, ввести или выбрать слово.
    Recall,
    /// На слух.
    Listen,
    /// Формула → смысл.
    FormulaMeaning,
    /// Смысл → формула.
    MeaningFormula,
}

/// Требуемая запись числа. В TS — `"any" | "fraction" | "decimal"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum NumericFormDto {
    /// Любая равная запись.
    Any,
    /// Дробь или смешанное число.
    Fraction,
    /// Десятичная запись.
    Decimal,
}

/// Поле ввода `numeric` без ответа.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct NumericFieldViewDto {
    /// Подпись поля.
    pub label: Option<LocalizedTextDto>,
    /// Единица измерения.
    pub unit: Option<String>,
    /// Требуемая запись.
    pub form: NumericFormDto,
    /// Требуется несократимая дробь.
    pub reduced: bool,
}

/// Часть вида по типу упражнения, tag `type`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum QuizBodyViewDto {
    /// Один вариант.
    SingleChoice {
        /// Варианты.
        options: Vec<String>,
    },
    /// Несколько вариантов.
    MultiChoice {
        /// Варианты.
        options: Vec<String>,
    },
    /// Ввод текста.
    TypeAnswer,
    /// Сборка из плиток.
    Assemble {
        /// Плитки, перемешанные.
        tiles: Vec<String>,
    },
    /// Пары.
    MatchPairs {
        /// Левая колонка.
        left: Vec<String>,
        /// Правая колонка.
        right: Vec<String>,
    },
    /// Числа.
    Numeric {
        /// Поля.
        fields: Vec<NumericFieldViewDto>,
    },
    /// На слух.
    ListenChoose {
        /// Варианты.
        options: Vec<String>,
    },
}

/// Упражнение для фронтенда (`QuizItemView`): без ответов, `targets`, `explain`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct QuizItemViewDto {
    /// Id упражнения.
    pub id: String,
    /// Вопрос (может содержать инлайн `$…$`).
    pub prompt: Option<LocalizedTextDto>,
    /// Есть озвучка вопроса: звук — командой сессии (`review_prompt_audio`, T-403).
    pub has_prompt_audio: bool,
    /// Подсказка.
    pub hint: Option<LocalizedTextDto>,
    /// Шаблон карточки; `None` — упражнение курса.
    pub template: Option<CardTemplateDto>,
    /// Часть по типу.
    #[serde(flatten)]
    pub body: QuizBodyViewDto,
}

/// Ответ ребёнка (или правильный ответ в той же форме), tag `type`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum AnswerDto {
    /// Индекс варианта.
    SingleChoice {
        /// С 0.
        index: u32,
    },
    /// Индексы вариантов.
    MultiChoice {
        /// С 0.
        indices: Vec<u32>,
    },
    /// Текст.
    TypeAnswer {
        /// Как ввёл ребёнок.
        text: String,
    },
    /// Плитки по порядку (тексты из вида).
    Assemble {
        /// Тексты плиток.
        tokens: Vec<String>,
    },
    /// Пары `[левое, правое]` (тексты из вида).
    MatchPairs {
        /// Пары.
        pairs: Vec<[String; 2]>,
    },
    /// Числа текстом, по полю.
    Numeric {
        /// Тексты.
        values: Vec<String>,
    },
    /// Индекс варианта.
    ListenChoose {
        /// С 0.
        index: u32,
    },
}

/// Результат проверки. `expected`/`explanation` — `None`, пока положена ещё попытка.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AnswerResultDto {
    /// Верно.
    pub correct: bool,
    /// Правильный ответ (после последней попытки).
    pub expected: Option<AnswerDto>,
    /// Пояснение (после последней попытки).
    pub explanation: Option<LocalizedTextDto>,
    /// Верность полей `numeric`; у остальных типов пусто.
    pub fields: Vec<bool>,
}

impl From<CardTemplate> for CardTemplateDto {
    fn from(value: CardTemplate) -> Self {
        match value {
            CardTemplate::Recognize => Self::Recognize,
            CardTemplate::Recall => Self::Recall,
            CardTemplate::Listen => Self::Listen,
            CardTemplate::FormulaMeaning => Self::FormulaMeaning,
            CardTemplate::MeaningFormula => Self::MeaningFormula,
        }
    }
}

impl From<NumericForm> for NumericFormDto {
    fn from(value: NumericForm) -> Self {
        match value {
            NumericForm::Any => Self::Any,
            NumericForm::Fraction => Self::Fraction,
            NumericForm::Decimal => Self::Decimal,
        }
    }
}

impl From<NumericFieldView> for NumericFieldViewDto {
    #[allow(clippy::todo)] // реализация — T-402.4
    fn from(value: NumericFieldView) -> Self {
        let _ = value;
        todo!()
    }
}

impl From<QuizBodyView> for QuizBodyViewDto {
    #[allow(clippy::todo)] // реализация — T-402.4
    fn from(value: QuizBodyView) -> Self {
        let _ = value;
        todo!()
    }
}

impl From<QuizItemView> for QuizItemViewDto {
    #[allow(clippy::todo)] // реализация — T-402.4
    fn from(value: QuizItemView) -> Self {
        let _ = value;
        todo!()
    }
}

impl From<AnswerDto> for Answer {
    #[allow(clippy::todo)] // реализация — T-402.4
    fn from(value: AnswerDto) -> Self {
        let _ = value;
        todo!()
    }
}

impl From<Answer> for AnswerDto {
    #[allow(clippy::todo)] // реализация — T-402.4
    fn from(value: Answer) -> Self {
        let _ = value;
        todo!()
    }
}

impl From<AnswerResult> for AnswerResultDto {
    #[allow(clippy::todo)] // реализация — T-402.4
    fn from(value: AnswerResult) -> Self {
        let _ = value;
        todo!()
    }
}
