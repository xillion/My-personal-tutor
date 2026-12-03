//! Токенизатор текста `reading` и разбиение на предложения (ADR-05, ADR-27).
//!
//! Основа — границы слов Unicode (UAX #29, `unicode-segmentation`), поверх них — правила проекта:
//! слова через дефис склеиваются, соседние пробелы и соседние знаки сливаются. Апострофы внутри
//! слова (`don't`, `rock’n’roll`) и числа (`3.14`, `1,000`) UAX #29 уже держит одним словом.
//! Нормативные правила и таблица крайних случаев — ADR-27.
//!
//! Инвариант: токены [`tokenize`] покрывают вход без пропусков и перекрытий, склейка их текстов
//! равна входу.

use unicode_segmentation::UnicodeSegmentation;

/// Вид токена.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TokenKind {
    /// Слово: в сегменте есть хотя бы одна буква или цифра (`char::is_alphanumeric`).
    Word,
    /// Пробельные символы (`char::is_whitespace`), включая переводы строк.
    Space,
    /// Всё остальное: знаки препинания, кавычки, тире, символы, эмодзи.
    Punct,
}

/// Токен: вид и диапазон байтов во входной строке `start..end` (`start < end`, границы — на
/// границах символов).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Token {
    /// Вид.
    pub kind: TokenKind,
    /// Начало, байт.
    pub start: usize,
    /// Конец (не включая), байт.
    pub end: usize,
}

impl Token {
    /// Текст токена в строке, которую токенизировали.
    ///
    /// Для строки, отличной от входа [`tokenize`], результат не определён; при выходе за
    /// границы или не на границе символа возвращает пустую строку (без паники).
    #[must_use]
    pub fn text<'a>(&self, source: &'a str) -> &'a str {
        source.get(self.start..self.end).unwrap_or("")
    }
}

/// Элемент последовательности для [`sentence_ends`]: токены текста и неделимые фрагменты
/// разметки (спан, формула, код), внутри которых предложение не разбивается.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Piece<'a> {
    /// Слово (текст токена).
    Word(&'a str),
    /// Пробел или мягкий/жёсткий перенос строки.
    Space,
    /// Знак(и) (текст токена).
    Punct(&'a str),
    /// Неделимый фрагмент; `first` — первый символ его видимого текста, если есть.
    Atom {
        /// Первый символ текста фрагмента (`None` — формула, код, пустой спан).
        first: Option<char>,
    },
}

/// Разбивает текст на токены по правилам ADR-27. Пустой вход — пустой вектор.
///
/// Сложность — линейная по длине входа.
#[must_use]
pub fn tokenize(text: &str) -> Vec<Token> {
    let mut tokens: Vec<Token> = Vec::new();
    // Дефис, который, возможно, соединит предыдущее слово со следующим (`well-known`).
    let mut pending_hyphen: Option<(usize, usize)> = None;

    for (start, segment) in text.split_word_bound_indices() {
        if segment.is_empty() {
            continue;
        }
        let end = start + segment.len();
        match classify(segment) {
            TokenKind::Word => {
                if pending_hyphen.is_some() {
                    // `pending_hyphen` ставится только сразу после слова, поэтому последний
                    // токен — слово; расширяем его до конца текущего слова.
                    if let Some(last) = tokens.last_mut() {
                        debug_assert_eq!(last.kind, TokenKind::Word);
                        last.end = end;
                    }
                    pending_hyphen = None;
                } else {
                    push(&mut tokens, TokenKind::Word, start, end);
                }
            }
            TokenKind::Space => {
                flush_hyphen(&mut tokens, &mut pending_hyphen);
                push(&mut tokens, TokenKind::Space, start, end);
            }
            TokenKind::Punct => {
                if is_single_hyphen(segment)
                    && pending_hyphen.is_none()
                    && tokens.last().is_some_and(|t| t.kind == TokenKind::Word)
                {
                    pending_hyphen = Some((start, end));
                } else {
                    flush_hyphen(&mut tokens, &mut pending_hyphen);
                    push(&mut tokens, TokenKind::Punct, start, end);
                }
            }
        }
    }
    flush_hyphen(&mut tokens, &mut pending_hyphen);
    tokens
}

/// Нормализованная форма слова для поиска в словаре и выравнивания (T-105): нижний регистр
/// (`str::to_lowercase`), апострофы `’ ‘ ʼ ′ \`` → `'`, дефисы `‐ ‑` → `-`, `ё` → `е`.
#[must_use]
pub fn normalize(word: &str) -> String {
    word.to_lowercase()
        .chars()
        .map(|c| match c {
            '’' | '‘' | 'ʼ' | '′' | '`' => '\'',
            '‐' | '‑' => '-',
            'ё' => 'е',
            c => c,
        })
        .collect()
}

/// Индексы элементов `pieces`, на которых заканчиваются предложения (по возрастанию). Последний
/// непробельный элемент всегда завершает предложение, если `pieces` содержит что-то кроме
/// [`Piece::Space`]; иначе результат пуст.
///
/// `lang` — тег BCP-47 текста; по первичному подтегу (`en`, `ru`) выбирается список
/// сокращений. Правила — ADR-27. Сложность — линейная.
#[must_use]
pub fn sentence_ends(pieces: &[Piece<'_>], lang: &str) -> Vec<usize> {
    let abbrevs = abbreviations(lang);
    let mut ends = Vec::new();
    // Элемент сразу перед текущим — для проверки сокращений (`Mr.`, инициалов).
    let mut prev: Option<Piece<'_>> = None;

    for (i, &piece) in pieces.iter().enumerate() {
        if let Piece::Punct(p) = piece
            && is_terminator(p)
        {
            match next_non_space(pieces, i + 1) {
                Some((_, next)) => {
                    if starts_sentence(next) && !is_abbreviation(p, prev, abbrevs) {
                        ends.push(i);
                    }
                }
                // Конец ввода всегда завершает предложение.
                None => ends.push(i),
            }
        }
        prev = Some(piece);
    }

    // Последний непробельный элемент всегда завершает предложение.
    if let Some(last) = pieces.iter().rposition(|&p| !matches!(p, Piece::Space))
        && ends.last() != Some(&last)
    {
        ends.push(last);
    }
    ends
}

/// Классифицирует сегмент границы слова по правилам ADR-27.
fn classify(segment: &str) -> TokenKind {
    if segment.chars().any(char::is_alphanumeric) {
        TokenKind::Word
    } else if segment.chars().all(char::is_whitespace) {
        TokenKind::Space
    } else {
        TokenKind::Punct
    }
}

/// Добавляет токен; соседние `Space` и соседние `Punct` сливаются, слова — нет (ADR-27 п. 6).
fn push(tokens: &mut Vec<Token>, kind: TokenKind, start: usize, end: usize) {
    if matches!(kind, TokenKind::Space | TokenKind::Punct)
        && let Some(last) = tokens.last_mut()
        && last.kind == kind
    {
        last.end = end;
        return;
    }
    tokens.push(Token { kind, start, end });
}

/// Дефис из правила склейки слов (`-`, `‐`, `‑`).
fn is_hyphen(c: char) -> bool {
    matches!(c, '-' | '‐' | '‑')
}

/// Сегмент — ровно один дефис из правила склейки.
fn is_single_hyphen(segment: &str) -> bool {
    let mut chars = segment.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => is_hyphen(c),
        _ => false,
    }
}

/// Выталкивает отложенный дефис как знак, если он не соединил два слова.
fn flush_hyphen(tokens: &mut Vec<Token>, pending: &mut Option<(usize, usize)>) {
    if let Some((start, end)) = pending.take() {
        push(tokens, TokenKind::Punct, start, end);
    }
}

/// Список сокращений по первичному подтегу языка (ADR-27 п. 7); иначе пусто.
fn abbreviations(lang: &str) -> &'static [&'static str] {
    let primary = lang.split_once('-').map_or(lang, |(p, _)| p);
    if primary.eq_ignore_ascii_case("en") {
        &[
            "mr", "mrs", "ms", "dr", "prof", "st", "jr", "sr", "vs", "e.g", "i.e",
        ]
    } else if primary.eq_ignore_ascii_case("ru") {
        &[
            "т.е", "т.д", "т.п", "г", "гг", "им", "ул", "см", "стр", "др", "проф",
        ]
    } else {
        &[]
    }
}

/// Знак, завершающий предложение.
fn is_terminator(p: &str) -> bool {
    p.chars().any(|c| matches!(c, '.' | '!' | '?' | '…'))
}

/// Символы, начинающие предложение (открывающие кавычки, скобки, тире).
fn is_opener(c: char) -> bool {
    matches!(
        c,
        '"' | '“' | '«' | '„' | '(' | '[' | '\'' | '‘' | '—' | '–' | '¿' | '¡'
    )
}

/// Начинает ли элемент новое предложение.
fn starts_sentence(piece: Piece<'_>) -> bool {
    match piece {
        Piece::Word(w) => w
            .chars()
            .next()
            .is_some_and(|c| c.is_uppercase() || c.is_numeric()),
        Piece::Punct(q) => q.chars().next().is_some_and(is_opener),
        Piece::Atom { first: Some(c) } => c.is_uppercase() || c.is_numeric() || is_opener(c),
        Piece::Atom { first: None } => false,
        Piece::Space => false,
    }
}

/// Первый непробельный элемент, начиная с `from`.
fn next_non_space<'a>(pieces: &[Piece<'a>], from: usize) -> Option<(usize, Piece<'a>)> {
    pieces.iter().enumerate().skip(from).find_map(|(i, &p)| {
        if matches!(p, Piece::Space) {
            None
        } else {
            Some((i, p))
        }
    })
}

/// Слово — одиночная заглавная буква (инициал, `J. K. Rowling`).
fn is_single_uppercase(w: &str) -> bool {
    let mut chars = w.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => c.is_uppercase(),
        _ => false,
    }
}

/// Сокращение ли `p` после слова `prev`: точка за словом из списка или за инициалом.
fn is_abbreviation(p: &str, prev: Option<Piece<'_>>, abbrevs: &[&str]) -> bool {
    if p != "." {
        return false;
    }
    let Some(Piece::Word(w)) = prev else {
        return false;
    };
    abbrevs.contains(&normalize(w).as_str()) || is_single_uppercase(w)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    /// Токены в виде `(вид, текст)` — для табличных тестов.
    fn toks(s: &str) -> Vec<(TokenKind, &str)> {
        tokenize(s).iter().map(|t| (t.kind, t.text(s))).collect()
    }

    /// Вид токена по однобуквенному коду таблицы.
    fn kind(code: char) -> TokenKind {
        match code {
            'w' => TokenKind::Word,
            's' => TokenKind::Space,
            _ => TokenKind::Punct,
        }
    }

    /// Собирает [`Piece`] из токенов текста — для тестов `sentence_ends`.
    fn pieces(text: &str) -> Vec<Piece<'_>> {
        tokenize(text)
            .iter()
            .map(|t| match t.kind {
                TokenKind::Word => Piece::Word(t.text(text)),
                TokenKind::Space => Piece::Space,
                TokenKind::Punct => Piece::Punct(t.text(text)),
            })
            .collect()
    }

    #[test]
    fn tokenize_matches_edge_case_table() {
        let cases: &[(&str, &[(char, &str)])] = &[
            ("don't", &[('w', "don't")]),
            ("I'm", &[('w', "I'm")]),
            ("rock’n’roll", &[('w', "rock’n’roll")]),
            ("dogs'", &[('w', "dogs"), ('p', "'")]),
            ("'cause", &[('p', "'"), ('w', "cause")]),
            ("well-known", &[('w', "well-known")]),
            ("кто-то", &[('w', "кто-то")]),
            ("a--b", &[('w', "a"), ('p', "--"), ('w', "b")]),
            ("-5", &[('p', "-"), ('w', "5")]),
            ("3.14", &[('w', "3.14")]),
            ("1,000", &[('w', "1,000")]),
            ("3,14", &[('w', "3,14")]),
            ("3rd", &[('w', "3rd")]),
            ("10:30", &[('w', "10"), ('p', ":"), ('w', "30")]),
            ("e.g.", &[('w', "e.g"), ('p', ".")]),
            ("т.е.", &[('w', "т.е"), ('p', ".")]),
            ("...", &[('p', "...")]),
            ("!\"", &[('p', "!\"")]),
            ("«Привет»,", &[('p', "«"), ('w', "Привет"), ('p', "»,")]),
            ("👍🏽 ok", &[('p', "👍🏽"), ('s', " "), ('w', "ok")]),
            ("a \n\t b", &[('w', "a"), ('s', " \n\t "), ('w', "b")]),
            ("Hello мир", &[('w', "Hello"), ('s', " "), ('w', "мир")]),
        ];

        for (input, expected) in cases {
            let expected: Vec<(TokenKind, &str)> =
                expected.iter().map(|(c, t)| (kind(*c), *t)).collect();
            assert_eq!(toks(input), expected, "input: {input:?}");
        }
    }

    #[test]
    fn normalize_maps_case_and_symbols() {
        let cases = [
            ("Don’t", "don't"),
            ("Ёлка", "елка"),
            ("Well‑Known", "well-known"),
            ("KNIGHT", "knight"),
            ("I’M", "i'm"),
        ];
        for (input, expected) in cases {
            assert_eq!(normalize(input), expected, "input: {input:?}");
        }
    }

    #[test]
    fn sentence_ends_finds_boundaries() {
        let cases: &[(&str, &str, &[usize])] = &[
            ("Hello world. How are you?", "en", &[3, 10]),
            ("Mr. Smith came.", "en", &[6]),
            ("He said \"hi!\" and left.", "en", &[11]),
            ("Wait... what? Yes.", "en", &[4, 7]),
            ("J. K. Rowling wrote it.", "en", &[11]),
            ("Дом на ул. Ленина. Там тихо.", "ru", &[8, 13]),
            ("Price is 5. 10 apples.", "en", &[5, 10]),
            ("Hello world", "en", &[2]),
        ];
        for (text, lang, expected) in cases {
            let ps = pieces(text);
            assert_eq!(sentence_ends(&ps, lang), *expected, "text: {text:?}");
        }
    }

    #[test]
    fn sentence_ends_skips_abbreviations_en() {
        for text in ["Mr. Smith came.", "Dr. Smith came.", "Prof. Smith came."] {
            let ps = pieces(text);
            assert_eq!(sentence_ends(&ps, "en"), vec![6], "text: {text:?}");
        }
    }

    #[test]
    fn sentence_ends_skips_abbreviations_ru() {
        for (text, expected) in [("т.е. Текст.", vec![4]), ("ул. Ленина.", vec![4])]
        {
            let ps = pieces(text);
            assert_eq!(sentence_ends(&ps, "ru"), expected, "text: {text:?}");
        }
    }

    #[test]
    fn sentence_ends_single_uppercase_initial() {
        let ps = pieces("J. K. Rowling wrote it.");
        assert_eq!(sentence_ends(&ps, "en"), vec![11]);
    }

    #[test]
    fn sentence_ends_ellipsis_before_lowercase_does_not_end() {
        let ps = pieces("Wait... what");
        assert_eq!(sentence_ends(&ps, "en"), vec![3]);
    }

    #[test]
    fn sentence_ends_merged_terminator() {
        let ps = pieces("Is it?! Yes.");
        assert_eq!(sentence_ends(&ps, "en"), vec![3, 6]);
    }

    #[test]
    fn sentence_ends_unknown_language_has_no_abbreviations() {
        let ps = pieces("Dr. Müller");
        assert_eq!(sentence_ends(&ps, "de"), vec![1, 3]);
    }

    #[test]
    fn sentence_ends_atom_with_uppercase_starts_new() {
        let ps = [
            Piece::Word("The"),
            Piece::Space,
            Piece::Word("end"),
            Piece::Punct("."),
            Piece::Space,
            Piece::Atom { first: Some('T') },
        ];
        assert_eq!(sentence_ends(&ps, "en"), vec![3, 5]);
    }

    #[test]
    fn sentence_ends_atom_without_first_does_not_start() {
        let ps = [
            Piece::Word("The"),
            Piece::Space,
            Piece::Word("end"),
            Piece::Punct("."),
            Piece::Space,
            Piece::Atom { first: None },
        ];
        assert_eq!(sentence_ends(&ps, "en"), vec![5]);
    }

    #[test]
    fn sentence_ends_punct_followed_by_space_ends() {
        let ps = [Piece::Word("The"), Piece::Punct("."), Piece::Space];
        assert_eq!(sentence_ends(&ps, "en"), vec![1]);
    }

    #[test]
    fn sentence_ends_only_spaces_is_empty() {
        assert_eq!(
            sentence_ends(&[Piece::Space, Piece::Space], "en"),
            Vec::<usize>::new()
        );
        assert_eq!(sentence_ends(&[], "en"), Vec::<usize>::new());
    }

    /// Инварианты `tokenize` и `sentence_ends` для произвольной строки.
    fn check_tokenize_invariants(s: &str) -> Result<(), TestCaseError> {
        let tokens = tokenize(s);

        // Склейка текстов токенов равна входу.
        let joined: String = tokens.iter().map(|t| t.text(s)).collect();
        prop_assert_eq!(joined, s);

        // Токены покрывают вход: начало 0, соседние границы совпадают, все непустые.
        let mut pos = 0;
        for t in &tokens {
            prop_assert!(t.start < t.end);
            prop_assert_eq!(t.start, pos);
            pos = t.end;
        }
        prop_assert_eq!(pos, s.len());

        // Нет двух соседних пробелов и двух соседних знаков.
        for pair in tokens.windows(2) {
            let [a, b] = pair else { continue };
            prop_assert!(a.kind != TokenKind::Space || b.kind != TokenKind::Space);
            prop_assert!(a.kind != TokenKind::Punct || b.kind != TokenKind::Punct);
        }

        // Индексы концов предложений строго возрастают и указывают на непробельные элементы.
        let ps = pieces(s);
        let ends = sentence_ends(&ps, "en");
        for pair in ends.windows(2) {
            let [a, b] = pair else { continue };
            prop_assert!(*a < *b);
        }
        for i in ends {
            prop_assert!(ps.get(i).is_some_and(|p| !matches!(p, Piece::Space)));
        }
        Ok(())
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(512))]

        #[test]
        fn tokenize_invariants_hold_for_arbitrary_strings(s in any::<String>()) {
            check_tokenize_invariants(&s)?;
        }

        #[test]
        fn tokenize_invariants_hold_for_wordish_strings(
            s in "[a-zA-Zа-яёЁ0-9 .,!?'’\"«»:;—‐-]{0,80}"
        ) {
            check_tokenize_invariants(&s)?;
        }
    }
}
