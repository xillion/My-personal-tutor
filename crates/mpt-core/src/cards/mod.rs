//! Карточки SRS → упражнения (ADR-07, ADR-32, ADR-33 п. 5–6).
//!
//! Карточка = (профиль, запись словаря ученика, шаблон). [`generate`] строит из записи
//! [`VocabEntry`] и шаблона обычный [`QuizItem`]: SRS-сессия проверяет его тем же
//! `quiz::check_answer` и показывает тем же `QuizRunner`. Кода IO нет: кандидатов в
//! дистракторы подбирает вызывающий (`mpt-storage`) и передаёт в [`DistractorPool`].

use std::collections::HashSet;

use crate::model::vocab::headword_key;
use crate::model::{
    AssembleItem, CardTemplate, EntryKind, LexiconEntry, ListenChooseItem, LocalizedList,
    LocalizedText, Normalize, NumberLiteral, NumericField, NumericForm, NumericItem, QuizItem,
    QuizItemView, SingleChoiceItem, TypeAnswerItem, VocabEntry,
};
use crate::quiz::{self, parse_number};
use crate::rng::SeededRng;

/// Сколько вариантов в упражнении с выбором: верный + до 3 дистракторов.
pub const MAX_OPTIONS: usize = 4;

/// Минимум дистракторов для упражнения с выбором; меньше — [`CardError::NotEnoughDistractors`].
pub const MIN_DISTRACTORS: usize = 1;

/// Сколько лишних плиток добавляет `recall` фразы (`assemble`), если хватает кандидатов.
pub const MAX_ASSEMBLE_DISTRACTORS: usize = 2;

/// Наборы по умолчанию, ADR-33 п. 5.
const WORD_TEMPLATES: [CardTemplate; 3] = [
    CardTemplate::Recognize,
    CardTemplate::Recall,
    CardTemplate::Listen,
];
const BASIC_TEMPLATES: [CardTemplate; 2] = [CardTemplate::Recognize, CardTemplate::Recall];
const FORMULA_TEMPLATES: [CardTemplate; 2] =
    [CardTemplate::FormulaMeaning, CardTemplate::MeaningFormula];

/// Правила нормализации текста варианта (ADR-33 п. 6): все четыре.
const ALL_NORMALIZE: [Normalize; 4] = [
    Normalize::Case,
    Normalize::Trim,
    Normalize::Apostrophes,
    Normalize::Yo,
];

/// Кандидаты в дистракторы по ярусам приоритета (ADR-32): `tiers[0]` — словарь ученика,
/// `tiers[1]` — элементы курсов-источников, позже — внешние словари. Следующий ярус
/// используется, только если предыдущих не хватило. Вызывающий отбирает кандидатов того же
/// `kind` и `lang`; генератор всё равно отбрасывает чужие и саму цель.
#[derive(Debug, Clone, Copy, Default)]
pub struct DistractorPool<'a> {
    /// Ярусы по убыванию приоритета.
    pub tiers: &'a [&'a [LexiconEntry]],
}

/// Параметры генерации.
#[derive(Debug, Clone, Copy)]
pub struct CardContext<'a> {
    /// Родной язык ученика (BCP-47): язык переводов и определений в вариантах и стимулах.
    pub native_lang: &'a str,
    /// Seed сессии повторения; генерация детерминирована при фиксированном seed.
    pub seed: u64,
}

/// Упражнение карточки.
#[derive(Debug, Clone, PartialEq)]
pub struct CardQuiz {
    /// Шаблон.
    pub template: CardTemplate,
    /// Упражнение. `id` = `v{vocab_id}-{template}` (`v42-recognize`); `targets` =
    /// `[vocab_id]` десятичной строкой; `prompt_audio` (у `listen`) — тоже `vocab_id`:
    /// звук сессия берёт из медиа записи или TTS (ADR-33 п. 5).
    pub item: QuizItem,
}

/// Карточку построить нельзя. Сессия пропускает шаблон и берёт следующий.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CardError {
    /// Шаблон не применим к виду записи (`listen` у формулы).
    #[error("card template {template:?} is not applicable to {kind:?}")]
    NotApplicable {
        /// Вид записи.
        kind: EntryKind,
        /// Шаблон.
        template: CardTemplate,
    },
    /// У записи нет данных для шаблона: перевода на `native_lang`, `latex`, разбираемого
    /// `value` константы.
    #[error("entry lacks data for the card: {0}")]
    MissingData(&'static str),
    /// После отбора меньше [`MIN_DISTRACTORS`] дистракторов.
    #[error("not enough distractors")]
    NotEnoughDistractors,
}

/// Набор шаблонов по умолчанию для `kind` (поле `cards` не задано), ADR-33 п. 5.
#[must_use]
pub fn default_templates(kind: EntryKind) -> &'static [CardTemplate] {
    match kind {
        EntryKind::Word | EntryKind::Phrase => &WORD_TEMPLATES,
        EntryKind::Term | EntryKind::Definition | EntryKind::Law | EntryKind::Constant => {
            &BASIC_TEMPLATES
        }
        EntryKind::Formula => &FORMULA_TEMPLATES,
    }
}

/// Применим ли шаблон к элементу (таблица ADR-33 п. 5; `formula_meaning`/`meaning_formula`
/// у `law` — только при заданном `latex`).
#[must_use]
pub fn is_applicable(entry: &LexiconEntry, template: CardTemplate) -> bool {
    match template {
        CardTemplate::Recognize | CardTemplate::Recall => entry.kind() != EntryKind::Formula,
        CardTemplate::Listen => matches!(entry.kind(), EntryKind::Word | EntryKind::Phrase),
        CardTemplate::FormulaMeaning | CardTemplate::MeaningFormula => match entry {
            LexiconEntry::Formula(_) => true,
            LexiconEntry::Law(law) => law.latex.is_some(),
            _ => false,
        },
    }
}

/// Шаблоны карточек элемента: `cards` автора или [`default_templates`], без неприменимых,
/// без повторов, в исходном порядке.
#[must_use]
pub fn templates_for(entry: &LexiconEntry) -> Vec<CardTemplate> {
    let source = entry
        .cards()
        .unwrap_or_else(|| default_templates(entry.kind()));
    let mut templates = Vec::new();
    for &template in source {
        if is_applicable(entry, template) && !templates.contains(&template) {
            templates.push(template);
        }
    }
    templates
}

/// Построить упражнение карточки (семантика — ADR-33 п. 5–6, спецификация T-401.3).
///
/// # Errors
/// [`CardError`], если шаблон неприменим, у записи нет нужных данных или не хватает
/// дистракторов.
pub fn generate(
    entry: &VocabEntry,
    template: CardTemplate,
    pool: DistractorPool<'_>,
    ctx: CardContext<'_>,
) -> Result<CardQuiz, CardError> {
    let kind = entry.data.kind();
    if !is_applicable(&entry.data, template) {
        return Err(CardError::NotApplicable { kind, template });
    }

    let id = format!("v{}-{}", entry.id, template.as_str());
    let targets = vec![entry.id.to_string()];
    let native_lang = ctx.native_lang;
    let mut rng = SeededRng::for_key(ctx.seed, &id);

    let item = match (template, &entry.data) {
        (CardTemplate::Recognize, LexiconEntry::Word(_) | LexiconEntry::Phrase(_)) => {
            let headword = word_headword(&entry.data)
                .ok_or(CardError::MissingData("headword"))?
                .to_owned();
            let translations = translation_list(&entry.data, native_lang)
                .ok_or(CardError::MissingData("translations"))?;
            let correct = translations
                .first()
                .ok_or(CardError::MissingData("translations"))?;
            let prompt_lang = entry
                .lang
                .as_deref()
                .or_else(|| entry.data.lang())
                .unwrap_or_default();
            let prompt = localized_map(prompt_lang, &headword);
            let picked = pick_choice_distractors(
                entry,
                template,
                native_lang,
                correct,
                translations,
                pool,
                &mut rng,
            )?;
            let (options, answer) = shuffled_choice(correct, picked, &mut rng);
            QuizItem::SingleChoice(SingleChoiceItem {
                id,
                prompt: Some(prompt),
                prompt_audio: None,
                options,
                answer,
                targets,
                hint: None,
                explain: None,
            })
        }
        (
            CardTemplate::Recognize,
            LexiconEntry::Term(_)
            | LexiconEntry::Definition(_)
            | LexiconEntry::Law(_)
            | LexiconEntry::Constant(_),
        ) => {
            let headword = localized_headword(&entry.data)
                .and_then(|text| text.get(native_lang))
                .ok_or(CardError::MissingData("headword"))?
                .to_owned();
            let correct = localized_definition(&entry.data)
                .and_then(|text| text.get(native_lang))
                .ok_or(CardError::MissingData("definition"))?
                .to_owned();
            let prompt = localized_map(native_lang, &headword);
            let picked = pick_choice_distractors(
                entry,
                template,
                native_lang,
                &correct,
                &[],
                pool,
                &mut rng,
            )?;
            let (options, answer) = shuffled_choice(&correct, picked, &mut rng);
            QuizItem::SingleChoice(SingleChoiceItem {
                id,
                prompt: Some(prompt),
                prompt_audio: None,
                options,
                answer,
                targets,
                hint: None,
                explain: None,
            })
        }
        (CardTemplate::Recall, LexiconEntry::Word(_)) => {
            recall_type_answer(entry, native_lang, id, targets)?
        }
        (CardTemplate::Recall, LexiconEntry::Phrase(phrase)) => {
            if phrase.headword.split_whitespace().nth(1).is_some() {
                let translations = translation_list(&entry.data, native_lang)
                    .ok_or(CardError::MissingData("translations"))?;
                let correct = translations
                    .first()
                    .ok_or(CardError::MissingData("translations"))?;
                let prompt = localized_map(native_lang, correct);
                let tokens: Vec<String> = phrase
                    .headword
                    .split_whitespace()
                    .map(str::to_owned)
                    .collect();
                let distractors = pick_assemble_distractors(entry, pool, &tokens, &mut rng);
                QuizItem::Assemble(AssembleItem {
                    id,
                    prompt: Some(prompt),
                    prompt_audio: None,
                    tokens,
                    distractors,
                    targets,
                    hint: None,
                    explain: None,
                })
            } else {
                recall_type_answer(entry, native_lang, id, targets)?
            }
        }
        (
            CardTemplate::Recall,
            LexiconEntry::Term(_) | LexiconEntry::Definition(_) | LexiconEntry::Law(_),
        ) => {
            let prompt_text = localized_definition(&entry.data)
                .and_then(|text| text.get(native_lang))
                .ok_or(CardError::MissingData("definition"))?
                .to_owned();
            let correct = localized_headword(&entry.data)
                .and_then(|text| text.get(native_lang))
                .ok_or(CardError::MissingData("headword"))?
                .to_owned();
            let prompt = localized_map(native_lang, &prompt_text);
            let picked = pick_choice_distractors(
                entry,
                template,
                native_lang,
                &correct,
                &[],
                pool,
                &mut rng,
            )?;
            let (options, answer) = shuffled_choice(&correct, picked, &mut rng);
            QuizItem::SingleChoice(SingleChoiceItem {
                id,
                prompt: Some(prompt),
                prompt_audio: None,
                options,
                answer,
                targets,
                hint: None,
                explain: None,
            })
        }
        (CardTemplate::Recall, LexiconEntry::Constant(constant)) => {
            let headword = localized_headword(&entry.data)
                .and_then(|text| text.get(native_lang))
                .ok_or(CardError::MissingData("headword"))?;
            let prompt_text = match &constant.symbol {
                Some(symbol) => format!("{headword} ({symbol})"),
                None => headword.to_owned(),
            };
            parse_number(&constant.value, None).map_err(|_| CardError::MissingData("value"))?;
            let prompt = localized_map(native_lang, &prompt_text);
            QuizItem::Numeric(NumericItem {
                id,
                prompt: Some(prompt),
                prompt_audio: None,
                answers: vec![NumericField {
                    answer: NumberLiteral(constant.value.clone()),
                    tolerance: None,
                    unit: constant.unit.clone(),
                    label: None,
                    form: NumericForm::Any,
                    reduced: false,
                }],
                ordered: true,
                targets,
                hint: None,
                explain: None,
            })
        }
        (CardTemplate::Listen, LexiconEntry::Word(_) | LexiconEntry::Phrase(_)) => {
            let headword = word_headword(&entry.data)
                .ok_or(CardError::MissingData("headword"))?
                .to_owned();
            let prompt_audio = entry.id.to_string();
            let picked = pick_choice_distractors(
                entry,
                template,
                native_lang,
                &headword,
                &[],
                pool,
                &mut rng,
            )?;
            let (options, answer) = shuffled_choice(&headword, picked, &mut rng);
            QuizItem::ListenChoose(ListenChooseItem {
                id,
                prompt: None,
                prompt_audio,
                options,
                answer,
                targets,
                hint: None,
                explain: None,
            })
        }
        (CardTemplate::FormulaMeaning, LexiconEntry::Formula(_) | LexiconEntry::Law(_)) => {
            let latex = latex_of(&entry.data).ok_or(CardError::MissingData("latex"))?;
            let correct = localized_headword(&entry.data)
                .and_then(|text| text.get(native_lang))
                .ok_or(CardError::MissingData("headword"))?
                .to_owned();
            let prompt = localized_map(native_lang, &format!("${latex}$"));
            let picked = pick_choice_distractors(
                entry,
                template,
                native_lang,
                &correct,
                &[],
                pool,
                &mut rng,
            )?;
            let (options, answer) = shuffled_choice(&correct, picked, &mut rng);
            QuizItem::SingleChoice(SingleChoiceItem {
                id,
                prompt: Some(prompt),
                prompt_audio: None,
                options,
                answer,
                targets,
                hint: None,
                explain: None,
            })
        }
        (CardTemplate::MeaningFormula, LexiconEntry::Formula(_) | LexiconEntry::Law(_)) => {
            let headword = localized_headword(&entry.data)
                .and_then(|text| text.get(native_lang))
                .ok_or(CardError::MissingData("headword"))?
                .to_owned();
            let latex = latex_of(&entry.data).ok_or(CardError::MissingData("latex"))?;
            let correct = format!("${latex}$");
            let prompt = localized_map(native_lang, &headword);
            let picked = pick_choice_distractors(
                entry,
                template,
                native_lang,
                &correct,
                &[],
                pool,
                &mut rng,
            )?;
            let (options, answer) = shuffled_choice(&correct, picked, &mut rng);
            QuizItem::SingleChoice(SingleChoiceItem {
                id,
                prompt: Some(prompt),
                prompt_audio: None,
                options,
                answer,
                targets,
                hint: None,
                explain: None,
            })
        }
        // `is_applicable` уже отсеял такие сочетания; ветка не паникует.
        _ => {
            return Err(CardError::NotApplicable { kind, template });
        }
    };

    Ok(CardQuiz { template, item })
}

/// Вид упражнения карточки: `quiz::view` + `template`.
#[must_use]
pub fn card_view(card: &CardQuiz, seed: u64) -> QuizItemView {
    let mut view = quiz::view(&card.item, seed);
    view.template = Some(card.template);
    view
}

/// `recall` слова или однословной фразы: ввод перевода, ответ — `headword`.
fn recall_type_answer(
    entry: &VocabEntry,
    native_lang: &str,
    id: String,
    targets: Vec<String>,
) -> Result<QuizItem, CardError> {
    let translations =
        translation_list(&entry.data, native_lang).ok_or(CardError::MissingData("translations"))?;
    if translations.is_empty() {
        return Err(CardError::MissingData("translations"));
    }
    let headword = word_headword(&entry.data)
        .ok_or(CardError::MissingData("headword"))?
        .to_owned();
    let prompt = localized_map(native_lang, &translations.join(", "));
    Ok(QuizItem::TypeAnswer(TypeAnswerItem {
        id,
        prompt: Some(prompt),
        prompt_audio: None,
        accept: vec![headword],
        normalize: ALL_NORMALIZE.to_vec(),
        targets,
        hint: None,
        explain: None,
    }))
}

/// Собрать варианты: верный + дистракторы, перемешать, найти позицию верного.
fn shuffled_choice(correct: &str, picked: Vec<String>, rng: &mut SeededRng) -> (Vec<String>, u32) {
    let mut options = Vec::with_capacity(picked.len() + 1);
    options.push(correct.to_owned());
    options.extend(picked);
    rng.shuffle(&mut options);
    // `picked` не содержит текста, равного верному после нормализации, поэтому позиция
    // единственная; `map_or` — без паники на недостижимом нарушении инварианта.
    let answer = options
        .iter()
        .position(|option| option == correct)
        .map_or(0, |index| index as u32);
    (options, answer)
}

/// Отобрать до [`MAX_OPTIONS`] − 1 дистракторов по ярусам (ADR-33 п. 6).
fn pick_choice_distractors(
    entry: &VocabEntry,
    template: CardTemplate,
    native_lang: &str,
    correct: &str,
    target_translations: &[String],
    pool: DistractorPool<'_>,
    rng: &mut SeededRng,
) -> Result<Vec<String>, CardError> {
    let target_key =
        anchor_key(&entry.data, native_lang).ok_or(CardError::MissingData("headword"))?;
    let need = MAX_OPTIONS - 1;
    let mut seen: HashSet<String> = HashSet::new();
    seen.insert(normalize_text(correct));
    let mut picked = Vec::new();

    for tier in pool.tiers {
        if picked.len() == need {
            break;
        }
        let mut texts = Vec::new();
        for candidate in *tier {
            if let Some(text) = choice_distractor_text(
                candidate,
                entry,
                template,
                native_lang,
                &target_key,
                target_translations,
            ) {
                texts.push(text);
            }
        }
        rng.shuffle(&mut texts);
        for text in texts {
            if picked.len() < need && seen.insert(normalize_text(&text)) {
                picked.push(text);
            }
        }
    }

    if picked.len() < MIN_DISTRACTORS {
        return Err(CardError::NotEnoughDistractors);
    }
    Ok(picked)
}

/// Годен ли кандидат в дистракторы выбора и какой текст варианта он даёт.
fn choice_distractor_text(
    candidate: &LexiconEntry,
    entry: &VocabEntry,
    template: CardTemplate,
    native_lang: &str,
    target_key: &str,
    target_translations: &[String],
) -> Option<String> {
    if candidate.kind() != entry.kind {
        return None;
    }
    if candidate.lang() != entry.lang.as_deref() {
        return None;
    }
    let key = anchor_key(candidate, native_lang)?;
    if headword_key(&key) == headword_key(target_key) {
        return None;
    }
    if template == CardTemplate::Listen
        && let (LexiconEntry::Word(target), LexiconEntry::Word(other)) = (&entry.data, candidate)
        && let (Some(target_ipa), Some(other_ipa)) = (&target.ipa, &other.ipa)
        && target_ipa.trim() == other_ipa.trim()
    {
        return None;
    }
    if template == CardTemplate::Recognize
        && matches!(candidate, LexiconEntry::Word(_) | LexiconEntry::Phrase(_))
    {
        let target_set: HashSet<String> = target_translations
            .iter()
            .map(|text| normalize_text(text))
            .collect();
        let translations = translation_list(candidate, native_lang)?;
        if translations
            .iter()
            .any(|text| target_set.contains(&normalize_text(text)))
        {
            return None;
        }
    }
    variant_text(candidate, template, native_lang)
}

/// Отобрать до [`MAX_ASSEMBLE_DISTRACTORS`] слов-плиток из `headword` фраз-кандидатов.
fn pick_assemble_distractors(
    entry: &VocabEntry,
    pool: DistractorPool<'_>,
    tokens: &[String],
    rng: &mut SeededRng,
) -> Vec<String> {
    let target_key = word_headword(&entry.data).unwrap_or(entry.headword.as_str());
    let need = MAX_ASSEMBLE_DISTRACTORS;
    let mut seen: HashSet<String> = tokens.iter().map(|token| normalize_text(token)).collect();
    let mut picked = Vec::new();

    for tier in pool.tiers {
        if picked.len() == need {
            break;
        }
        let mut texts = Vec::new();
        for candidate in *tier {
            if candidate.kind() != entry.kind {
                continue;
            }
            if candidate.lang() != entry.lang.as_deref() {
                continue;
            }
            let Some(headword) = word_headword(candidate) else {
                continue;
            };
            if headword_key(headword) == headword_key(target_key) {
                continue;
            }
            texts.extend(headword.split_whitespace().map(str::to_owned));
        }
        rng.shuffle(&mut texts);
        for text in texts {
            if picked.len() < need && seen.insert(normalize_text(&text)) {
                picked.push(text);
            }
        }
    }

    picked
}

/// Текст варианта кандидата для шаблона; `None` — кандидат пропускается.
fn variant_text(
    candidate: &LexiconEntry,
    template: CardTemplate,
    native_lang: &str,
) -> Option<String> {
    match (template, candidate) {
        (CardTemplate::Recognize, LexiconEntry::Word(word)) => {
            first_translation(&word.translations, native_lang)
        }
        (CardTemplate::Recognize, LexiconEntry::Phrase(phrase)) => {
            first_translation(&phrase.translations, native_lang)
        }
        (CardTemplate::Recognize, other) => {
            localized_definition(other).and_then(|text| text.get(native_lang).cloned())
        }
        (CardTemplate::Recall, other) => {
            localized_headword(other).and_then(|text| text.get(native_lang).cloned())
        }
        (CardTemplate::Listen, LexiconEntry::Word(word)) => Some(word.headword.clone()),
        (CardTemplate::Listen, LexiconEntry::Phrase(phrase)) => Some(phrase.headword.clone()),
        (CardTemplate::Listen, _) => None,
        (CardTemplate::FormulaMeaning, other) => {
            localized_headword(other).and_then(|text| text.get(native_lang).cloned())
        }
        (CardTemplate::MeaningFormula, other) => latex_of(other).map(|latex| format!("${latex}$")),
    }
}

/// Ключ дедупликации варианта: `headword` у слова/фразы, `L(headword)` у прочих.
fn anchor_key(entry: &LexiconEntry, native_lang: &str) -> Option<String> {
    match entry {
        LexiconEntry::Word(word) => Some(word.headword.clone()),
        LexiconEntry::Phrase(phrase) => Some(phrase.headword.clone()),
        other => localized_headword(other).and_then(|text| text.get(native_lang).cloned()),
    }
}

/// `headword` слова или фразы (у прочих видов локализован).
fn word_headword(entry: &LexiconEntry) -> Option<&str> {
    match entry {
        LexiconEntry::Word(word) => Some(word.headword.as_str()),
        LexiconEntry::Phrase(phrase) => Some(phrase.headword.as_str()),
        _ => None,
    }
}

/// Локализованный `headword` не-словарных видов.
fn localized_headword(entry: &LexiconEntry) -> Option<&LocalizedText> {
    match entry {
        LexiconEntry::Term(term) => Some(&term.headword),
        LexiconEntry::Formula(formula) => Some(&formula.headword),
        LexiconEntry::Constant(constant) => Some(&constant.headword),
        LexiconEntry::Law(law) => Some(&law.headword),
        LexiconEntry::Definition(definition) => Some(&definition.headword),
        LexiconEntry::Word(_) | LexiconEntry::Phrase(_) => None,
    }
}

/// Локализованное определение вида.
fn localized_definition(entry: &LexiconEntry) -> Option<&LocalizedText> {
    match entry {
        LexiconEntry::Term(term) => Some(&term.definition),
        LexiconEntry::Constant(constant) => Some(&constant.definition),
        LexiconEntry::Law(law) => Some(&law.definition),
        LexiconEntry::Definition(definition) => Some(&definition.definition),
        LexiconEntry::Formula(formula) => formula.definition.as_ref(),
        LexiconEntry::Word(_) | LexiconEntry::Phrase(_) => None,
    }
}

/// LaTeX формулы или закона.
fn latex_of(entry: &LexiconEntry) -> Option<&str> {
    match entry {
        LexiconEntry::Formula(formula) => Some(formula.latex.as_str()),
        LexiconEntry::Law(law) => law.latex.as_deref(),
        _ => None,
    }
}

/// Переводы слова/фразы на `lang`; `None` — ключа нет.
fn translation_list<'a>(entry: &'a LexiconEntry, lang: &str) -> Option<&'a [String]> {
    let translations: &LocalizedList = match entry {
        LexiconEntry::Word(word) => &word.translations,
        LexiconEntry::Phrase(phrase) => &phrase.translations,
        _ => return None,
    };
    translations.get(lang).map(Vec::as_slice)
}

/// Первый перевод на `lang` (пустой список — нет перевода).
fn first_translation(translations: &LocalizedList, lang: &str) -> Option<String> {
    translations.get(lang)?.first().cloned()
}

/// [`LocalizedText`] с одним ключом.
fn localized_map(lang: &str, text: &str) -> LocalizedText {
    LocalizedText::from([(lang.to_owned(), text.to_owned())])
}

/// Нормализация текста варианта — все правила ADR-33 п. 3.
fn normalize_text(text: &str) -> String {
    quiz::normalize(text, &ALL_NORMALIZE)
}

#[cfg(test)]
mod tests;
