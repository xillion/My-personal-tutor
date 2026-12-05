#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::HashSet;

use serde_json::Value;

use super::*;
use crate::model::{
    Answer, ConstantEntry, DefinitionEntry, FormulaEntry, LawEntry, PhraseEntry, QuizBodyView,
    QuizType, TermEntry, WordEntry,
};

const ALL_TEMPLATES: [CardTemplate; 5] = [
    CardTemplate::Recognize,
    CardTemplate::Recall,
    CardTemplate::Listen,
    CardTemplate::FormulaMeaning,
    CardTemplate::MeaningFormula,
];

fn text(lang: &str, value: &str) -> LocalizedText {
    LocalizedText::from([(lang.to_string(), value.to_string())])
}

fn translations(ru: &[&str]) -> LocalizedList {
    let mut list = LocalizedList::new();
    if !ru.is_empty() {
        list.insert(
            "ru".to_string(),
            ru.iter().map(|value| (*value).to_string()).collect(),
        );
    }
    list
}

fn word(id: &str, headword: &str, ru: &[&str], ipa: Option<&str>) -> LexiconEntry {
    LexiconEntry::Word(WordEntry {
        id: id.to_string(),
        lang: "en".to_string(),
        headword: headword.to_string(),
        pos: None,
        ipa: ipa.map(str::to_string),
        translations: translations(ru),
        rules: Vec::new(),
        audio: None,
        image: None,
        examples: Vec::new(),
        aliases: Vec::new(),
        cards: None,
    })
}

fn phrase(id: &str, headword: &str, ru: &[&str]) -> LexiconEntry {
    LexiconEntry::Phrase(PhraseEntry {
        id: id.to_string(),
        lang: "en".to_string(),
        headword: headword.to_string(),
        translations: translations(ru),
        grammar: None,
        rules: Vec::new(),
        audio: None,
        image: None,
        examples: Vec::new(),
        aliases: Vec::new(),
        cards: None,
    })
}

fn term(id: &str, ru: &str, definition: &str) -> LexiconEntry {
    LexiconEntry::Term(TermEntry {
        id: id.to_string(),
        headword: text("ru", ru),
        symbol: None,
        unit: None,
        definition: text("ru", definition),
        image: None,
        aliases: Vec::new(),
        cards: None,
    })
}

fn definition(id: &str, ru: &str, definition: &str) -> LexiconEntry {
    LexiconEntry::Definition(DefinitionEntry {
        id: id.to_string(),
        headword: text("ru", ru),
        definition: text("ru", definition),
        aliases: Vec::new(),
        cards: None,
    })
}

fn law(id: &str, ru: &str, definition: &str, latex: Option<&str>) -> LexiconEntry {
    LexiconEntry::Law(LawEntry {
        id: id.to_string(),
        headword: text("ru", ru),
        definition: text("ru", definition),
        latex: latex.map(str::to_string),
        parts: std::collections::BTreeMap::new(),
        aliases: Vec::new(),
        cards: None,
    })
}

fn constant(
    id: &str,
    ru: &str,
    definition: &str,
    symbol: Option<&str>,
    value: &str,
    unit: Option<&str>,
) -> LexiconEntry {
    LexiconEntry::Constant(ConstantEntry {
        id: id.to_string(),
        headword: text("ru", ru),
        symbol: symbol.map(str::to_string),
        value: value.to_string(),
        unit: unit.map(str::to_string),
        definition: text("ru", definition),
        aliases: Vec::new(),
        cards: None,
    })
}

fn formula(id: &str, ru: &str, latex: &str) -> LexiconEntry {
    LexiconEntry::Formula(FormulaEntry {
        id: id.to_string(),
        headword: text("ru", ru),
        latex: latex.to_string(),
        parts: std::collections::BTreeMap::new(),
        definition: None,
        aliases: Vec::new(),
        cards: None,
    })
}

fn vocab(id: i64, data: LexiconEntry) -> VocabEntry {
    let headword = data.display_headword("ru", "ru");
    VocabEntry {
        id,
        profile_id: "profile-1".to_string(),
        kind: data.kind(),
        lang: data.lang().map(str::to_string),
        headword,
        data,
        audio: None,
        image: None,
        user_edited: false,
        origin: None,
        sources: Vec::new(),
        added_at_ms: 0,
        updated_at_ms: 0,
    }
}

fn with_cards(entry: LexiconEntry, cards: Vec<CardTemplate>) -> LexiconEntry {
    match entry {
        LexiconEntry::Word(mut data) => {
            data.cards = Some(cards);
            LexiconEntry::Word(data)
        }
        LexiconEntry::Term(mut data) => {
            data.cards = Some(cards);
            LexiconEntry::Term(data)
        }
        _ => panic!("fixture does not support cards"),
    }
}

fn with_word_lang(entry: LexiconEntry, lang: &str) -> LexiconEntry {
    let LexiconEntry::Word(mut data) = entry else {
        panic!("expected word");
    };
    data.lang = lang.to_string();
    LexiconEntry::Word(data)
}

fn ctx(seed: u64) -> CardContext<'static> {
    CardContext {
        native_lang: "ru",
        seed,
    }
}

fn prompt_of(item: &QuizItem) -> Option<&LocalizedText> {
    match item {
        QuizItem::SingleChoice(q) => q.prompt.as_ref(),
        QuizItem::TypeAnswer(q) => q.prompt.as_ref(),
        QuizItem::Assemble(q) => q.prompt.as_ref(),
        QuizItem::Numeric(q) => q.prompt.as_ref(),
        QuizItem::ListenChoose(q) => q.prompt.as_ref(),
        QuizItem::MultiChoice(q) => q.prompt.as_ref(),
        QuizItem::MatchPairs(q) => q.prompt.as_ref(),
    }
}

fn options_of(item: &QuizItem) -> &[String] {
    match item {
        QuizItem::SingleChoice(q) => &q.options,
        QuizItem::ListenChoose(q) => &q.options,
        _ => &[],
    }
}

fn answer_index(item: &QuizItem) -> u32 {
    match item {
        QuizItem::SingleChoice(q) => q.answer,
        QuizItem::ListenChoose(q) => q.answer,
        _ => panic!("expected a choice item"),
    }
}

fn correct_option(item: &QuizItem) -> &str {
    &options_of(item)[answer_index(item) as usize]
}

fn applicable(entry: &LexiconEntry) -> Vec<CardTemplate> {
    ALL_TEMPLATES
        .iter()
        .copied()
        .filter(|template| is_applicable(entry, *template))
        .collect()
}

#[test]
fn default_templates_and_applicability_follow_the_table() {
    use CardTemplate::{FormulaMeaning, Listen, MeaningFormula, Recall, Recognize};

    let word_entry = word("knight", "knight", &["рыцарь"], None);
    let term_entry = term("velocity", "скорость", "векторная величина");
    let law_entry = law("ohms-law", "закон Ома", "сила тока", None);
    let law_latex = law("ohms-law", "закон Ома", "сила тока", Some("I = U/R"));
    let formula_entry = formula("kinetic", "кинетическая энергия", "E_k = m v^2/2");

    assert_eq!(
        default_templates(EntryKind::Word),
        &[Recognize, Recall, Listen]
    );
    assert_eq!(
        default_templates(EntryKind::Phrase),
        &[Recognize, Recall, Listen]
    );
    for kind in [
        EntryKind::Term,
        EntryKind::Definition,
        EntryKind::Law,
        EntryKind::Constant,
    ] {
        assert_eq!(default_templates(kind), &[Recognize, Recall], "{kind:?}");
    }
    assert_eq!(
        default_templates(EntryKind::Formula),
        &[FormulaMeaning, MeaningFormula]
    );

    assert_eq!(applicable(&word_entry), vec![Recognize, Recall, Listen]);
    assert_eq!(applicable(&term_entry), vec![Recognize, Recall]);
    assert_eq!(applicable(&law_entry), vec![Recognize, Recall]);
    assert_eq!(
        applicable(&law_latex),
        vec![Recognize, Recall, FormulaMeaning, MeaningFormula]
    );
    assert_eq!(
        applicable(&formula_entry),
        vec![FormulaMeaning, MeaningFormula]
    );
}

#[test]
fn templates_for_keeps_order_and_drops_inapplicable_and_duplicates() {
    let custom = with_cards(
        term("velocity", "скорость", "векторная величина"),
        vec![
            CardTemplate::Listen,
            CardTemplate::Recall,
            CardTemplate::Listen,
        ],
    );
    assert_eq!(templates_for(&custom), vec![CardTemplate::Recall]);

    let plain = word("knight", "knight", &["рыцарь"], None);
    assert_eq!(
        templates_for(&plain),
        vec![
            CardTemplate::Recognize,
            CardTemplate::Recall,
            CardTemplate::Listen
        ]
    );

    let formula_entry = formula("kinetic", "кинетическая энергия", "E_k = m v^2/2");
    assert_eq!(
        templates_for(&formula_entry),
        vec![CardTemplate::FormulaMeaning, CardTemplate::MeaningFormula]
    );
}

#[test]
fn recognize_word_uses_headword_and_first_translation() {
    let target = vocab(7, word("knight", "knight", &["рыцарь", "витязь"], None));
    let candidates = vec![
        word("sword", "sword", &["меч"], None),
        word("knife", "knife", &["нож"], None),
        word("night", "night", &["ночь"], None),
        word("king", "king", &["король"], None),
    ];
    let tiers = [candidates.as_slice()];
    let card = generate(
        &target,
        CardTemplate::Recognize,
        DistractorPool { tiers: &tiers },
        ctx(1),
    )
    .unwrap();

    assert_eq!(card.template, CardTemplate::Recognize);
    assert_eq!(card.item.quiz_type(), QuizType::SingleChoice);
    assert_eq!(card.item.id(), "v7-recognize");
    assert_eq!(card.item.targets(), ["7"]);
    assert_eq!(prompt_of(&card.item), Some(&text("en", "knight")));
    let options = options_of(&card.item);
    assert_eq!(options.len(), MAX_OPTIONS);
    assert_eq!(
        options.iter().filter(|option| *option == "рыцарь").count(),
        1
    );
    assert_eq!(correct_option(&card.item), "рыцарь");
}

#[test]
fn recognize_non_word_uses_headword_prompt_and_definition_options() {
    let cases: Vec<(LexiconEntry, Vec<LexiconEntry>, &str, &str)> = vec![
        (
            term("velocity", "скорость", "векторная величина"),
            vec![
                term("mass", "масса", "мера инертности"),
                term("force", "сила", "мера взаимодействия"),
            ],
            "скорость",
            "векторная величина",
        ),
        (
            definition("photosynthesis", "фотосинтез", "синтез органики на свету"),
            vec![
                definition("respiration", "дыхание", "окисление органики"),
                definition("osmosis", "осмос", "движение воды"),
            ],
            "фотосинтез",
            "синтез органики на свету",
        ),
        (
            law(
                "ohms-law",
                "закон Ома",
                "сила тока пропорциональна напряжению",
                None,
            ),
            vec![
                law(
                    "hookes-law",
                    "закон Гука",
                    "деформация пропорциональна силе",
                    None,
                ),
                law(
                    "pascal-law",
                    "закон Паскаля",
                    "давление передаётся жидкостью",
                    None,
                ),
            ],
            "закон Ома",
            "сила тока пропорциональна напряжению",
        ),
        (
            constant(
                "g",
                "ускорение свободного падения",
                "9,8 м/с²",
                Some("g"),
                "9,8",
                None,
            ),
            vec![
                constant(
                    "c",
                    "скорость света",
                    "299792458 м/с",
                    Some("c"),
                    "300000000",
                    None,
                ),
                constant(
                    "e",
                    "заряд электрона",
                    "1,6·10⁻¹⁹ Кл",
                    Some("e"),
                    "1,6",
                    None,
                ),
            ],
            "ускорение свободного падения",
            "9,8 м/с²",
        ),
    ];

    for (data, candidates, headword, expected) in cases {
        let target = vocab(7, data);
        let tiers = [candidates.as_slice()];
        let card = generate(
            &target,
            CardTemplate::Recognize,
            DistractorPool { tiers: &tiers },
            ctx(2),
        )
        .unwrap();
        assert_eq!(card.item.quiz_type(), QuizType::SingleChoice);
        assert_eq!(prompt_of(&card.item), Some(&text("ru", headword)));
        assert_eq!(correct_option(&card.item), expected);
    }
}

#[test]
fn recall_word_asks_for_translations_and_accepts_the_headword() {
    let target = vocab(7, word("knight", "knight", &["рыцарь", "витязь"], None));
    let card = generate(
        &target,
        CardTemplate::Recall,
        DistractorPool::default(),
        ctx(3),
    )
    .unwrap();

    assert_eq!(card.item.quiz_type(), QuizType::TypeAnswer);
    assert_eq!(card.item.id(), "v7-recall");
    assert_eq!(card.item.targets(), ["7"]);
    assert_eq!(prompt_of(&card.item), Some(&text("ru", "рыцарь, витязь")));
    let QuizItem::TypeAnswer(item) = &card.item else {
        panic!("expected type_answer");
    };
    assert_eq!(item.accept, ["knight"]);
    assert_eq!(
        item.normalize,
        vec![
            Normalize::Case,
            Normalize::Trim,
            Normalize::Apostrophes,
            Normalize::Yo
        ]
    );
}

#[test]
fn recall_phrase_assembles_tokens_and_takes_distractor_words() {
    let target = vocab(
        8,
        phrase(
            "never-give-up",
            "I will never give up",
            &["Я никогда не сдамся"],
        ),
    );
    let candidates = vec![phrase("never-mind", "never mind", &["неважно"])];
    let tiers = [candidates.as_slice()];
    let card = generate(
        &target,
        CardTemplate::Recall,
        DistractorPool { tiers: &tiers },
        ctx(4),
    )
    .unwrap();

    assert_eq!(card.item.quiz_type(), QuizType::Assemble);
    assert_eq!(
        prompt_of(&card.item),
        Some(&text("ru", "Я никогда не сдамся"))
    );
    let QuizItem::Assemble(item) = &card.item else {
        panic!("expected assemble");
    };
    assert_eq!(
        item.tokens,
        ["I", "will", "never", "give", "up"]
            .map(str::to_string)
            .to_vec()
    );
    assert_eq!(item.distractors, ["mind"]);
}

#[test]
fn recall_single_word_phrase_is_type_answer() {
    let target = vocab(8, phrase("hello", "hello", &["привет"]));
    let card = generate(
        &target,
        CardTemplate::Recall,
        DistractorPool::default(),
        ctx(5),
    )
    .unwrap();

    assert_eq!(card.item.quiz_type(), QuizType::TypeAnswer);
    assert_eq!(prompt_of(&card.item), Some(&text("ru", "привет")));
    let QuizItem::TypeAnswer(item) = &card.item else {
        panic!("expected type_answer");
    };
    assert_eq!(item.accept, ["hello"]);
}

#[test]
fn recall_non_word_uses_definition_prompt_and_headword_options() {
    let cases: Vec<(LexiconEntry, Vec<LexiconEntry>, &str, &str)> = vec![
        (
            term("velocity", "скорость", "векторная величина"),
            vec![
                term("mass", "масса", "мера инертности"),
                term("force", "сила", "мера взаимодействия"),
            ],
            "векторная величина",
            "скорость",
        ),
        (
            definition("photosynthesis", "фотосинтез", "синтез органики на свету"),
            vec![
                definition("respiration", "дыхание", "окисление органики"),
                definition("osmosis", "осмос", "движение воды"),
            ],
            "синтез органики на свету",
            "фотосинтез",
        ),
        (
            law(
                "ohms-law",
                "закон Ома",
                "сила тока пропорциональна напряжению",
                None,
            ),
            vec![
                law(
                    "hookes-law",
                    "закон Гука",
                    "деформация пропорциональна силе",
                    None,
                ),
                law(
                    "pascal-law",
                    "закон Паскаля",
                    "давление передаётся жидкостью",
                    None,
                ),
            ],
            "сила тока пропорциональна напряжению",
            "закон Ома",
        ),
    ];

    for (data, candidates, prompt, expected) in cases {
        let target = vocab(9, data);
        let tiers = [candidates.as_slice()];
        let card = generate(
            &target,
            CardTemplate::Recall,
            DistractorPool { tiers: &tiers },
            ctx(6),
        )
        .unwrap();
        assert_eq!(card.item.quiz_type(), QuizType::SingleChoice);
        assert_eq!(prompt_of(&card.item), Some(&text("ru", prompt)));
        assert_eq!(correct_option(&card.item), expected);
    }
}

#[test]
#[ignore = "T-401.4: parse_number/check_numeric — todo!()"]
fn recall_constant_is_numeric_with_symbol_and_unit() {
    let target = vocab(
        9,
        constant(
            "g",
            "ускорение свободного падения",
            "",
            Some("g"),
            "9,8",
            Some("м/с²"),
        ),
    );
    let card = generate(
        &target,
        CardTemplate::Recall,
        DistractorPool::default(),
        ctx(7),
    )
    .unwrap();

    assert_eq!(card.item.quiz_type(), QuizType::Numeric);
    assert_eq!(card.item.id(), "v9-recall");
    assert_eq!(
        prompt_of(&card.item),
        Some(&text("ru", "ускорение свободного падения (g)"))
    );
    let QuizItem::Numeric(item) = &card.item else {
        panic!("expected numeric");
    };
    assert_eq!(item.answers.len(), 1);
    assert_eq!(item.answers[0].answer.as_str(), "9.8");
    assert_eq!(item.answers[0].tolerance, None);
    assert_eq!(item.answers[0].unit.as_deref(), Some("м/с²"));
}

#[test]
fn listen_word_has_no_prompt_and_excludes_homophones() {
    let target = vocab(7, word("knight", "knight", &["рыцарь"], Some("naɪt")));
    let candidates = vec![
        word("night", "night", &["ночь"], Some(" naɪt ")),
        word("sword", "sword", &["меч"], Some("sɔːd")),
        word("knife", "knife", &["нож"], Some("naɪf")),
        word("king", "king", &["король"], None),
    ];
    let tiers = [candidates.as_slice()];
    let card = generate(
        &target,
        CardTemplate::Listen,
        DistractorPool { tiers: &tiers },
        ctx(8),
    )
    .unwrap();

    assert_eq!(card.item.quiz_type(), QuizType::ListenChoose);
    assert_eq!(card.item.id(), "v7-listen");
    assert_eq!(prompt_of(&card.item), None);
    let QuizItem::ListenChoose(item) = &card.item else {
        panic!("expected listen_choose");
    };
    assert_eq!(item.prompt_audio, "7");
    assert_eq!(item.options.len(), MAX_OPTIONS);
    assert!(!item.options.iter().any(|option| option == "night"));
    assert_eq!(correct_option(&card.item), "knight");
}

#[test]
fn formula_meaning_uses_latex_prompt_and_headword_options() {
    let target = vocab(
        20,
        law(
            "ohms-law",
            "закон Ома",
            "сила тока пропорциональна напряжению",
            Some("I = U/R"),
        ),
    );
    let candidates = vec![
        law("power-law", "закон мощности", "мощность", Some("P = U I")),
        law(
            "coulomb-law",
            "закон Кулона",
            "сила взаимодействия",
            Some("F = k q_1 q_2 / r^2"),
        ),
    ];
    let tiers = [candidates.as_slice()];
    let card = generate(
        &target,
        CardTemplate::FormulaMeaning,
        DistractorPool { tiers: &tiers },
        ctx(9),
    )
    .unwrap();

    assert_eq!(card.item.quiz_type(), QuizType::SingleChoice);
    assert_eq!(prompt_of(&card.item), Some(&text("ru", "$I = U/R$")));
    assert_eq!(correct_option(&card.item), "закон Ома");
    assert!(
        options_of(&card.item)
            .iter()
            .all(|option| !option.starts_with('$'))
    );
}

#[test]
fn meaning_formula_uses_headword_prompt_and_latex_options() {
    let target = vocab(
        11,
        formula(
            "kinetic-energy",
            "кинетическая энергия",
            "E_k = \\frac{m v^2}{2}",
        ),
    );
    let candidates = vec![
        formula("potential-energy", "потенциальная энергия", "E_p = m g h"),
        formula("momentum", "импульс", "p = m v"),
    ];
    let tiers = [candidates.as_slice()];
    let card = generate(
        &target,
        CardTemplate::MeaningFormula,
        DistractorPool { tiers: &tiers },
        ctx(10),
    )
    .unwrap();

    assert_eq!(card.item.quiz_type(), QuizType::SingleChoice);
    assert_eq!(
        prompt_of(&card.item),
        Some(&text("ru", "кинетическая энергия"))
    );
    assert_eq!(correct_option(&card.item), "$E_k = \\frac{m v^2}{2}$");
    assert!(
        options_of(&card.item)
            .iter()
            .all(|option| option.starts_with('$') && option.ends_with('$'))
    );
}

#[test]
fn distractors_stop_after_filling_the_first_tier() {
    let target = vocab(7, word("knight", "knight", &["рыцарь"], None));
    let tier0 = vec![
        word("sword", "sword", &["меч"], None),
        word("knife", "knife", &["нож"], None),
        word("king", "king", &["король"], None),
    ];
    let tier1 = vec![
        word("night", "night", &["ночь"], None),
        word("moon", "moon", &["луна"], None),
        word("star", "star", &["звезда"], None),
    ];
    let tiers = [tier0.as_slice(), tier1.as_slice()];
    let card = generate(
        &target,
        CardTemplate::Recognize,
        DistractorPool { tiers: &tiers },
        ctx(11),
    )
    .unwrap();

    let mut options = options_of(&card.item).to_vec();
    options.sort();
    assert_eq!(options, ["король", "меч", "нож", "рыцарь"]);
}

#[test]
fn second_tier_supplies_the_remaining_distractors() {
    let target = vocab(7, word("knight", "knight", &["рыцарь"], None));
    let tier0 = vec![word("sword", "sword", &["меч"], None)];
    let tier1 = vec![
        word("knife", "knife", &["нож"], None),
        word("night", "night", &["ночь"], None),
        word("king", "king", &["король"], None),
        word("moon", "moon", &["луна"], None),
        word("star", "star", &["звезда"], None),
    ];
    let tiers = [tier0.as_slice(), tier1.as_slice()];
    let card = generate(
        &target,
        CardTemplate::Recognize,
        DistractorPool { tiers: &tiers },
        ctx(12),
    )
    .unwrap();

    let options = options_of(&card.item);
    assert_eq!(options.len(), MAX_OPTIONS);
    assert!(options.iter().any(|option| option == "меч"));
    let tier1_texts = ["нож", "ночь", "король", "луна", "звезда"];
    let from_tier1 = options
        .iter()
        .filter(|option| tier1_texts.contains(&option.as_str()))
        .count();
    assert_eq!(from_tier1, MAX_OPTIONS - 2);
}

#[test]
fn recognize_rejects_homonyms_synonyms_duplicates_and_aliens() {
    let data = word("knight", "knight", &["рыцарь", "витязь"], None);
    let target = vocab(7, data.clone());
    let candidates = vec![
        data,
        with_word_lang(word("fremd", "fremd", &["чужой"], None), "de"),
        word("knight-2", "knight", &["воин"], None),
        word("chevalier", "chevalier", &["витязь"], None),
        word("blade", "blade", &["меч"], None),
        word("sword", "sword", &["меч"], None),
        phrase("hello", "hello", &["привет"]),
        word("knife", "knife", &["нож"], None),
        word("king", "king", &["король"], None),
    ];
    let tiers = [candidates.as_slice()];
    let card = generate(
        &target,
        CardTemplate::Recognize,
        DistractorPool { tiers: &tiers },
        ctx(13),
    )
    .unwrap();

    let options = options_of(&card.item);
    assert_eq!(options.len(), MAX_OPTIONS);
    assert_eq!(options.iter().filter(|option| *option == "меч").count(), 1);
    for excluded in ["воин", "витязь", "чужой", "привет"] {
        assert!(
            !options.iter().any(|option| option == excluded),
            "{excluded:?} leaked into {options:?}"
        );
    }
    let mut sorted = options.to_vec();
    sorted.sort();
    assert_eq!(sorted, ["король", "меч", "нож", "рыцарь"]);
}

#[test]
fn not_enough_distractors_and_inapplicable_template_are_errors() {
    let target = vocab(7, word("knight", "knight", &["рыцарь"], None));
    assert_eq!(
        generate(
            &target,
            CardTemplate::Recognize,
            DistractorPool::default(),
            ctx(1),
        ),
        Err(CardError::NotEnoughDistractors)
    );

    let formula_target = vocab(
        11,
        formula("kinetic", "кинетическая энергия", "E_k = m v^2/2"),
    );
    assert_eq!(
        generate(
            &formula_target,
            CardTemplate::Listen,
            DistractorPool::default(),
            ctx(1),
        ),
        Err(CardError::NotApplicable {
            kind: EntryKind::Formula,
            template: CardTemplate::Listen,
        })
    );
}

#[test]
fn assemble_without_distractors_is_allowed() {
    let target = vocab(
        8,
        phrase(
            "never-give-up",
            "I will never give up",
            &["Я никогда не сдамся"],
        ),
    );
    let card = generate(
        &target,
        CardTemplate::Recall,
        DistractorPool::default(),
        ctx(1),
    )
    .unwrap();
    let QuizItem::Assemble(item) = &card.item else {
        panic!("expected assemble");
    };
    assert!(item.distractors.is_empty());
}

#[test]
#[ignore = "T-401.4: parse_number/check_numeric — todo!()"]
fn missing_data_is_reported() {
    let no_translation = vocab(7, word("knight", "knight", &[], None));
    assert_eq!(
        generate(
            &no_translation,
            CardTemplate::Recognize,
            DistractorPool::default(),
            ctx(1),
        ),
        Err(CardError::MissingData("translations"))
    );

    let bad_constant = vocab(
        8,
        constant(
            "g",
            "ускорение свободного падения",
            "",
            None,
            "около 10",
            None,
        ),
    );
    assert_eq!(
        generate(
            &bad_constant,
            CardTemplate::Recall,
            DistractorPool::default(),
            ctx(1),
        ),
        Err(CardError::MissingData("value"))
    );
}

#[test]
fn generation_is_deterministic_for_the_same_seed() {
    let target = vocab(7, word("knight", "knight", &["рыцарь"], None));
    let candidates = vec![
        word("sword", "sword", &["меч"], None),
        word("knife", "knife", &["нож"], None),
        word("king", "king", &["король"], None),
        word("night", "night", &["ночь"], None),
    ];
    let tiers = [candidates.as_slice()];
    let pool = DistractorPool { tiers: &tiers };

    let first = generate(&target, CardTemplate::Recognize, pool, ctx(42)).unwrap();
    let second = generate(&target, CardTemplate::Recognize, pool, ctx(42)).unwrap();
    assert_eq!(first, second);

    let mut positions = HashSet::new();
    for seed in 0..50 {
        let card = generate(&target, CardTemplate::Recognize, pool, ctx(seed)).unwrap();
        positions.insert(answer_index(&card.item));
    }
    assert!(positions.len() >= 2, "answer positions: {positions:?}");
}

fn expected_answer(item: &QuizItem) -> Answer {
    match item {
        QuizItem::SingleChoice(q) => Answer::SingleChoice { index: q.answer },
        QuizItem::ListenChoose(q) => Answer::ListenChoose { index: q.answer },
        QuizItem::TypeAnswer(q) => Answer::TypeAnswer {
            text: q.accept.first().cloned().unwrap_or_default(),
        },
        QuizItem::Assemble(q) => Answer::Assemble {
            tokens: q.tokens.clone(),
        },
        QuizItem::Numeric(q) => Answer::Numeric {
            values: q
                .answers
                .iter()
                .map(|field| field.answer.as_str().to_owned())
                .collect(),
        },
        _ => panic!("unexpected card quiz type"),
    }
}

fn representative_cards() -> Vec<(VocabEntry, CardQuiz)> {
    let mut cards = Vec::new();

    let word_target = vocab(
        7,
        word("knight", "knight", &["рыцарь", "витязь"], Some("naɪt")),
    );
    let word_candidates = vec![
        word("sword", "sword", &["меч"], None),
        word("knife", "knife", &["нож"], None),
        word("king", "king", &["король"], None),
    ];
    let tiers = [word_candidates.as_slice()];
    for template in [
        CardTemplate::Recognize,
        CardTemplate::Recall,
        CardTemplate::Listen,
    ] {
        let card = generate(
            &word_target,
            template,
            DistractorPool { tiers: &tiers },
            ctx(21),
        )
        .unwrap();
        cards.push((word_target.clone(), card));
    }

    let phrase_target = vocab(
        8,
        phrase(
            "never-give-up",
            "I will never give up",
            &["Я никогда не сдамся"],
        ),
    );
    let phrase_candidates = vec![phrase("never-mind", "never mind", &["неважно"])];
    let tiers = [phrase_candidates.as_slice()];
    let card = generate(
        &phrase_target,
        CardTemplate::Recall,
        DistractorPool { tiers: &tiers },
        ctx(22),
    )
    .unwrap();
    cards.push((phrase_target.clone(), card));

    let term_target = vocab(9, term("velocity", "скорость", "векторная величина"));
    let term_candidates = vec![
        term("mass", "масса", "мера инертности"),
        term("force", "сила", "мера взаимодействия"),
    ];
    let tiers = [term_candidates.as_slice()];
    for template in [CardTemplate::Recognize, CardTemplate::Recall] {
        let card = generate(
            &term_target,
            template,
            DistractorPool { tiers: &tiers },
            ctx(23),
        )
        .unwrap();
        cards.push((term_target.clone(), card));
    }

    let constant_target = vocab(
        10,
        constant(
            "g",
            "ускорение свободного падения",
            "",
            Some("g"),
            "9,8",
            Some("м/с²"),
        ),
    );
    let card = generate(
        &constant_target,
        CardTemplate::Recall,
        DistractorPool::default(),
        ctx(24),
    )
    .unwrap();
    cards.push((constant_target.clone(), card));

    let formula_target = vocab(
        11,
        formula(
            "kinetic-energy",
            "кинетическая энергия",
            "E_k = \\frac{m v^2}{2}",
        ),
    );
    let formula_candidates = vec![
        formula("potential-energy", "потенциальная энергия", "E_p = m g h"),
        formula("momentum", "импульс", "p = m v"),
    ];
    let tiers = [formula_candidates.as_slice()];
    for template in [CardTemplate::FormulaMeaning, CardTemplate::MeaningFormula] {
        let card = generate(
            &formula_target,
            template,
            DistractorPool { tiers: &tiers },
            ctx(25),
        )
        .unwrap();
        cards.push((formula_target.clone(), card));
    }

    let law_target = vocab(
        12,
        law(
            "ohms-law",
            "закон Ома",
            "сила тока пропорциональна напряжению",
            Some("I = U/R"),
        ),
    );
    let law_candidates = vec![law(
        "power-law",
        "закон мощности",
        "мощность",
        Some("P = U I"),
    )];
    let tiers = [law_candidates.as_slice()];
    let card = generate(
        &law_target,
        CardTemplate::FormulaMeaning,
        DistractorPool { tiers: &tiers },
        ctx(26),
    )
    .unwrap();
    cards.push((law_target.clone(), card));

    cards
}

#[test]
#[ignore = "T-401.4: parse_number/check_numeric — todo!()"]
fn check_answer_accepts_the_expected_answer_for_every_template() {
    for (_, card) in representative_cards() {
        let result = crate::quiz::check_answer(&card.item, &expected_answer(&card.item)).unwrap();
        assert!(result.correct, "{:?}", card.template);
    }
}

const FORBIDDEN_KEYS: [&str; 12] = [
    "answer",
    "answers",
    "accept",
    "targets",
    "explain",
    "tokens",
    "pairs",
    "promptAudio",
    "prompt_audio",
    "normalize",
    "tolerance",
    "distractors",
];

fn find_forbidden_key(value: &Value) -> Option<String> {
    match value {
        Value::Object(map) => {
            for key in map.keys() {
                if FORBIDDEN_KEYS.contains(&key.as_str()) {
                    return Some(key.clone());
                }
            }
            map.values().find_map(find_forbidden_key)
        }
        Value::Array(items) => items.iter().find_map(find_forbidden_key),
        _ => None,
    }
}

fn collect_strings(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::String(text) => out.push(text.clone()),
        Value::Array(items) => {
            for item in items {
                collect_strings(item, out);
            }
        }
        Value::Object(map) => {
            for item in map.values() {
                collect_strings(item, out);
            }
        }
        _ => {}
    }
}

#[test]
#[ignore = "T-401.4: parse_number/check_numeric — todo!()"]
fn card_view_carries_template_and_hides_answers() {
    for (entry, card) in representative_cards() {
        let view = card_view(&card, 31);
        assert_eq!(view.template, Some(card.template));

        let value = serde_json::to_value(&view).unwrap();
        assert_eq!(
            find_forbidden_key(&value),
            None,
            "{:?} view leaks answer fields",
            card.template
        );

        let mut strings = Vec::new();
        collect_strings(&value, &mut strings);
        let id = entry.id.to_string();
        assert!(
            !strings.iter().any(|text| text == &id),
            "{:?} view leaks entry id {id}",
            card.template
        );
        if card.template == CardTemplate::Recall && entry.kind == EntryKind::Word {
            assert!(
                !strings.iter().any(|text| text == &entry.headword),
                "recall view leaks headword"
            );
        }
    }
}

#[test]
#[ignore = "T-401.4: parse_number/check_numeric — todo!()"]
fn choice_view_never_leaks_the_targets_or_prompt_audio() {
    let card = representative_cards()
        .into_iter()
        .find(|(_, card)| card.template == CardTemplate::Listen)
        .map(|(_, card)| card)
        .unwrap();
    let view = card_view(&card, 32);
    assert!(view.has_prompt_audio);
    let QuizBodyView::ListenChoose { options } = &view.body else {
        panic!("expected listen_choose body");
    };
    assert!(!options.iter().any(|option| option == "7"));
}
