//! Проверка курса целиком: загрузка YAML из снимка, уроки через `parse_lesson`, уникальность
//! id, ссылки, переводы, медиа, экзамены, правки таймкодов, неиспользуемые элементы (ADR-28).

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::Deserialize;
use serde_saphyr::Spanned;

use super::is_well_formed_lang;
use super::items;
use super::syntax::{glob_match, is_course_id, is_semver, is_valid_id, media_kind, resolve_path};
use super::{CourseDiagnostic, CourseDiagnosticKind, CourseSources};
use crate::markup::{LessonContext, MediaKind, Pos, parse_lesson, parse_yaml};
use crate::model::{
    Block, CourseSource, EntryKind, ExamPool, ExamSpec, FORMAT_VERSION, Inline, LexiconEntry,
    LocalizedList, LocalizedText, QuizItem, QuizType, Rule, TimingOverride,
};

/// Позиция «файл целиком»: 1:1.
const P1: Pos = Pos { line: 1, col: 1 };

/// Все диагностики курса в произвольном порядке (сортирует [`super::check_course`]).
pub(crate) fn check(sources: &CourseSources) -> Vec<CourseDiagnostic> {
    let mut out = Vec::new();

    // 1. `course.yaml`: без него проверять нечего (каскад, ADR-28 п. 2).
    let Some(text) = sources.texts.get("course.yaml") else {
        out.push(diag(
            "course.yaml",
            P1,
            CourseDiagnosticKind::MissingFile {
                path: "course.yaml".to_owned(),
            },
        ));
        return out;
    };
    let course: CourseSource = match parse_yaml(text) {
        Ok(course) => course,
        Err(d) => {
            out.push(diag(
                "course.yaml",
                d.pos,
                CourseDiagnosticKind::Markup(d.kind),
            ));
            return out;
        }
    };
    // Позиции полей — из теневой структуры без `deny_unknown_fields`; её ошибка не должна
    // случаться после успешного разбора `CourseSource`, тогда все позиции — `1:1`.
    let spans = parse_yaml::<CourseSpans>(text).ok();
    let fmt_pos = field_pos(spans.as_ref(), |s| &s.format_version);
    let id_pos = field_pos(spans.as_ref(), |s| &s.id);
    let version_pos = field_pos(spans.as_ref(), |s| &s.version);
    let title_pos = field_pos(spans.as_ref(), |s| &s.title);
    let content_lang_pos = field_pos(spans.as_ref(), |s| &s.content_lang);
    let ui_lang_pos = field_pos(spans.as_ref(), |s| &s.ui_lang);
    let age_pos = field_pos(spans.as_ref(), |s| &s.age);
    let lesson_spans = item_spans(spans.as_ref().map(|s| s.lessons.as_slice()));
    let exam_spans = item_spans(spans.as_ref().map(|s| s.exams.as_slice()));

    if course.format_version != FORMAT_VERSION {
        out.push(diag(
            "course.yaml",
            fmt_pos,
            CourseDiagnosticKind::FormatVersion {
                found: course.format_version,
                expected: FORMAT_VERSION,
            },
        ));
    }
    if !is_course_id(&course.id) {
        out.push(diag(
            "course.yaml",
            id_pos,
            CourseDiagnosticKind::InvalidCourseId {
                id: course.id.clone(),
            },
        ));
    }
    if !is_semver(&course.version) {
        out.push(diag(
            "course.yaml",
            version_pos,
            CourseDiagnosticKind::InvalidVersion {
                version: course.version.clone(),
            },
        ));
    }
    let [age_from, age_to] = course.age;
    if age_from > age_to {
        out.push(diag(
            "course.yaml",
            age_pos,
            CourseDiagnosticKind::InvalidAge {
                from: age_from,
                to: age_to,
            },
        ));
    }
    if !is_well_formed_lang(&course.content_lang) {
        out.push(diag(
            "course.yaml",
            content_lang_pos,
            CourseDiagnosticKind::InvalidLang {
                tag: course.content_lang.clone(),
            },
        ));
    }
    if !is_well_formed_lang(&course.ui_lang) {
        out.push(diag(
            "course.yaml",
            ui_lang_pos,
            CourseDiagnosticKind::InvalidLang {
                tag: course.ui_lang.clone(),
            },
        ));
    }
    let ui = course.ui_lang.clone();
    check_text(
        &mut out,
        &ui,
        "course.yaml",
        title_pos,
        "title",
        &course.title,
    );

    // Уроки: путь без `..`, без повторов, `lesson.md` должен существовать.
    let mut dirs: Vec<String> = Vec::new();
    let mut dir_first: HashMap<String, Pos> = HashMap::new();
    for (i, raw) in course.lessons.iter().enumerate() {
        let pos = lesson_spans.get(i).copied().unwrap_or(P1);
        let Some(dir) = resolve_path("", raw, false) else {
            out.push(diag(
                "course.yaml",
                pos,
                CourseDiagnosticKind::InvalidPath { path: raw.clone() },
            ));
            continue;
        };
        if let Some(first) = dir_first.get(&dir) {
            out.push(diag(
                "course.yaml",
                pos,
                CourseDiagnosticKind::DuplicateId {
                    id: dir,
                    first: loc("course.yaml", *first),
                },
            ));
            continue;
        }
        dir_first.insert(dir.clone(), pos);
        let md = format!("{dir}/lesson.md");
        if !sources.texts.contains_key(&md) {
            out.push(diag(
                "course.yaml",
                pos,
                CourseDiagnosticKind::MissingFile { path: md },
            ));
            continue;
        }
        dirs.push(dir);
    }

    // Экзамены: те же правила путей, файл должен существовать.
    let mut exam_paths: Vec<String> = Vec::new();
    let mut exam_first: HashMap<String, Pos> = HashMap::new();
    for (i, raw) in course.exams.iter().enumerate() {
        let pos = exam_spans.get(i).copied().unwrap_or(P1);
        let Some(path) = resolve_path("", raw, false) else {
            out.push(diag(
                "course.yaml",
                pos,
                CourseDiagnosticKind::InvalidPath { path: raw.clone() },
            ));
            continue;
        };
        if let Some(first) = exam_first.get(&path) {
            out.push(diag(
                "course.yaml",
                pos,
                CourseDiagnosticKind::DuplicateId {
                    id: path,
                    first: loc("course.yaml", *first),
                },
            ));
            continue;
        }
        exam_first.insert(path.clone(), pos);
        if !sources.texts.contains_key(&path) {
            out.push(diag(
                "course.yaml",
                pos,
                CourseDiagnosticKind::MissingFile { path },
            ));
            continue;
        }
        exam_paths.push(path);
    }

    // 2. Словарь: файлы `lexicon/<name>.yaml` в порядке `BTreeMap`.
    let mut lexicon_failed = false;
    let mut ns_lexicon: HashMap<String, String> = HashMap::new();
    let mut entries: Vec<LexiconEntry> = Vec::new();
    let mut entry_meta: Vec<(String, Pos)> = Vec::new();
    let mut rules: Vec<Rule> = Vec::new();
    let mut rule_meta: Vec<(String, Pos)> = Vec::new();

    for (file, text) in &sources.texts {
        let Some(name) = lexicon_file_name(file) else {
            continue;
        };
        if name == "rules" {
            match parse_yaml::<Vec<Spanned<Rule>>>(text) {
                Ok(parsed) => {
                    for span in parsed {
                        let pos = pos_of(&span);
                        check_id(&mut out, file, pos, &span.value.id, &mut ns_lexicon);
                        rules.push(span.value);
                        rule_meta.push((file.clone(), pos));
                    }
                }
                Err(d) => {
                    out.push(diag(file, d.pos, CourseDiagnosticKind::Markup(d.kind)));
                    lexicon_failed = true;
                }
            }
        } else {
            match parse_yaml::<Vec<Spanned<LexiconEntry>>>(text) {
                Ok(parsed) => {
                    for span in parsed {
                        let pos = pos_of(&span);
                        check_id(&mut out, file, pos, span.value.id(), &mut ns_lexicon);
                        for alias in span.value.aliases() {
                            check_id(&mut out, file, pos, alias, &mut ns_lexicon);
                        }
                        entries.push(span.value);
                        entry_meta.push((file.clone(), pos));
                    }
                }
                Err(d) => {
                    out.push(diag(file, d.pos, CourseDiagnosticKind::Markup(d.kind)));
                    lexicon_failed = true;
                }
            }
        }
    }

    // Значения элементов словаря: языки, переводы, медиа.
    for (entry, (file, pos)) in entries.iter().zip(&entry_meta) {
        match entry {
            LexiconEntry::Word(word) => {
                check_lang(&mut out, file, *pos, &word.lang);
                check_list(
                    &mut out,
                    &ui,
                    file,
                    *pos,
                    "translations",
                    &word.translations,
                );
                for example in &word.examples {
                    check_text(&mut out, &ui, file, *pos, "tr", &example.tr);
                }
                check_media(
                    &mut out,
                    sources,
                    file,
                    *pos,
                    "",
                    word.audio.as_deref(),
                    MediaKind::Audio,
                );
                check_media(
                    &mut out,
                    sources,
                    file,
                    *pos,
                    "",
                    word.image.as_deref(),
                    MediaKind::Image,
                );
            }
            LexiconEntry::Phrase(phrase) => {
                check_lang(&mut out, file, *pos, &phrase.lang);
                check_list(
                    &mut out,
                    &ui,
                    file,
                    *pos,
                    "translations",
                    &phrase.translations,
                );
                if let Some(grammar) = &phrase.grammar {
                    check_text(&mut out, &ui, file, *pos, "grammar", grammar);
                }
                for example in &phrase.examples {
                    check_text(&mut out, &ui, file, *pos, "tr", &example.tr);
                }
                check_media(
                    &mut out,
                    sources,
                    file,
                    *pos,
                    "",
                    phrase.audio.as_deref(),
                    MediaKind::Audio,
                );
                check_media(
                    &mut out,
                    sources,
                    file,
                    *pos,
                    "",
                    phrase.image.as_deref(),
                    MediaKind::Image,
                );
            }
            LexiconEntry::Term(term) => {
                check_text(&mut out, &ui, file, *pos, "headword", &term.headword);
                check_text(&mut out, &ui, file, *pos, "definition", &term.definition);
                check_media(
                    &mut out,
                    sources,
                    file,
                    *pos,
                    "",
                    term.image.as_deref(),
                    MediaKind::Image,
                );
            }
            LexiconEntry::Formula(formula) => {
                check_text(&mut out, &ui, file, *pos, "headword", &formula.headword);
                if let Some(definition) = &formula.definition {
                    check_text(&mut out, &ui, file, *pos, "definition", definition);
                }
            }
            LexiconEntry::Constant(constant) => {
                check_text(&mut out, &ui, file, *pos, "headword", &constant.headword);
                check_text(
                    &mut out,
                    &ui,
                    file,
                    *pos,
                    "definition",
                    &constant.definition,
                );
            }
            LexiconEntry::Law(law) => {
                check_text(&mut out, &ui, file, *pos, "headword", &law.headword);
                check_text(&mut out, &ui, file, *pos, "definition", &law.definition);
            }
            LexiconEntry::Definition(definition) => {
                check_text(&mut out, &ui, file, *pos, "headword", &definition.headword);
                check_text(
                    &mut out,
                    &ui,
                    file,
                    *pos,
                    "definition",
                    &definition.definition,
                );
            }
        }
    }
    for (rule, (file, pos)) in rules.iter().zip(&rule_meta) {
        check_text(&mut out, &ui, file, *pos, "title", &rule.title);
        check_text(&mut out, &ui, file, *pos, "explanation", &rule.explanation);
    }

    let entry_ids: HashSet<&str> = entries.iter().map(LexiconEntry::id).collect();
    let entry_kinds: HashMap<&str, EntryKind> = entries
        .iter()
        .map(|entry| (entry.id(), entry.kind()))
        .collect();
    let rule_ids: HashSet<&str> = rules.iter().map(|rule| rule.id.as_str()).collect();
    let course_prefix = format!("{}/", course.id);

    // 3. Уроки курса.
    let mut used: HashSet<String> = HashSet::new();
    let mut ns_lessons: HashMap<String, String> = HashMap::new();
    let mut ns_quiz: HashMap<String, String> = HashMap::new();
    let mut quiz_types: BTreeMap<String, Option<Vec<QuizType>>> = BTreeMap::new();
    let mut any_lesson_failed = false;
    let mut any_quiz_failed = false;

    for dir in &dirs {
        let md = format!("{dir}/lesson.md");
        let qf = format!("{dir}/quiz.yaml");
        let tf = format!("{dir}/timings.override.yaml");

        // Упражнения урока: ошибка разбора отключает только его `practice`-ошибки.
        let mut quiz_failed = false;
        let mut quiz_spans: Vec<Spanned<QuizItem>> = Vec::new();
        let mut items_values: Vec<QuizItem> = Vec::new();
        if let Some(text) = sources.texts.get(&qf) {
            match parse_yaml::<Vec<Spanned<QuizItem>>>(text) {
                Ok(parsed) => {
                    quiz_types.insert(
                        qf.clone(),
                        Some(parsed.iter().map(|span| span.value.quiz_type()).collect()),
                    );
                    items_values = parsed.iter().map(|span| span.value.clone()).collect();
                    quiz_spans = parsed;
                }
                Err(d) => {
                    out.push(diag(&qf, d.pos, CourseDiagnosticKind::Markup(d.kind)));
                    quiz_failed = true;
                    quiz_types.insert(qf.clone(), None);
                }
            }
        }
        any_quiz_failed |= quiz_failed;

        let md_text = sources.texts.get(&md).map(String::as_str).unwrap_or("");
        let ctx = LessonContext {
            course_id: &course.id,
            content_lang: &course.content_lang,
            entries: &entries,
            rules: &rules,
            quiz: &items_values,
        };
        let (lesson, media, diags) = match parse_lesson(md_text, &ctx) {
            Ok(parsed) => (Some(parsed.lesson), parsed.media, parsed.warnings),
            Err(diags) => {
                any_lesson_failed = true;
                (None, Vec::new(), diags)
            }
        };
        for d in diags {
            let code = d.kind.code();
            if lexicon_failed
                && matches!(
                    code,
                    "markup.unknown_entry"
                        | "markup.ref_kind_mismatch"
                        | "markup.unknown_rule"
                        | "markup.word_not_in_lexicon"
                        | "markup.ambiguous_word"
                )
            {
                continue;
            }
            if quiz_failed && matches!(code, "markup.unknown_quiz_item" | "markup.empty_practice") {
                continue;
            }
            out.push(diag(&md, d.pos, CourseDiagnosticKind::Markup(d.kind)));
        }

        let lesson_ok = lesson.is_some();
        let mut tids: HashSet<String> = HashSet::new();
        if let Some(lesson) = lesson {
            let id = &lesson.id;
            if !is_valid_id(id) {
                out.push(diag(
                    &md,
                    P1,
                    CourseDiagnosticKind::InvalidId { id: id.clone() },
                ));
            }
            if let Some(first) = ns_lessons.get(id) {
                out.push(diag(
                    &md,
                    P1,
                    CourseDiagnosticKind::DuplicateId {
                        id: id.clone(),
                        first: first.clone(),
                    },
                ));
            } else {
                ns_lessons.insert(id.clone(), loc(&md, P1));
            }
            check_text(&mut out, &ui, &md, P1, "title", &lesson.title);
            for objective in &lesson.objectives {
                if !entry_ids.contains(objective.as_str())
                    && !rule_ids.contains(objective.as_str())
                    && !lexicon_failed
                {
                    out.push(diag(
                        &md,
                        P1,
                        CourseDiagnosticKind::UnknownEntry {
                            id: objective.clone(),
                        },
                    ));
                }
                used.insert(objective.clone());
            }
            for media_use in &media {
                check_media(
                    &mut out,
                    sources,
                    &md,
                    media_use.pos,
                    dir,
                    Some(&media_use.path),
                    media_use.kind,
                );
            }
            collect_blocks(&lesson.blocks, &course_prefix, &mut used, &mut tids);
        }

        // Упражнения: id, значения, ссылки на словарь.
        for span in &quiz_spans {
            let pos = pos_of(span);
            let item = &span.value;
            let id = item.id();
            if !is_valid_id(id) {
                out.push(diag(
                    &qf,
                    pos,
                    CourseDiagnosticKind::InvalidId { id: id.to_owned() },
                ));
            }
            if let Some(first) = ns_quiz.get(id) {
                out.push(diag(
                    &qf,
                    pos,
                    CourseDiagnosticKind::DuplicateId {
                        id: id.to_owned(),
                        first: first.clone(),
                    },
                ));
            } else {
                ns_quiz.insert(id.to_owned(), loc(&qf, pos));
            }
            for kind in items::check_quiz_item(item) {
                out.push(diag(&qf, pos, kind));
            }
            if let Some(prompt) = quiz_prompt(item) {
                check_text(&mut out, &ui, &qf, pos, "prompt", prompt);
            }
            if let Some(hint) = quiz_hint(item) {
                check_text(&mut out, &ui, &qf, pos, "hint", hint);
            }
            if let Some(explain) = quiz_explain(item) {
                check_text(&mut out, &ui, &qf, pos, "explain", explain);
            }
            if !lexicon_failed {
                for target in item.targets() {
                    if !entry_ids.contains(target.as_str()) {
                        out.push(diag(
                            &qf,
                            pos,
                            CourseDiagnosticKind::UnknownEntry { id: target.clone() },
                        ));
                    }
                }
                if let Some(audio) = quiz_prompt_audio(item) {
                    match entry_kinds.get(audio).copied() {
                        None => out.push(diag(
                            &qf,
                            pos,
                            CourseDiagnosticKind::UnknownEntry {
                                id: audio.to_owned(),
                            },
                        )),
                        Some(kind) if !matches!(kind, EntryKind::Word | EntryKind::Phrase) => {
                            out.push(diag(
                                &qf,
                                pos,
                                CourseDiagnosticKind::EntryKindMismatch {
                                    id: audio.to_owned(),
                                    kind,
                                },
                            ));
                        }
                        Some(_) => {}
                    }
                }
            }
            for target in item.targets() {
                used.insert(target.clone());
            }
            if let Some(audio) = quiz_prompt_audio(item) {
                used.insert(audio.to_owned());
            }
        }

        // Правки таймкодов: значения, повторы, неизвестные `tid`.
        if let Some(text) = sources.texts.get(&tf) {
            match parse_yaml::<TimingsSpans>(text) {
                Ok(parsed) => {
                    let mut seen: HashSet<String> = HashSet::new();
                    for span in &parsed.overrides {
                        let pos = pos_of(span);
                        let timing = &span.value;
                        if let Some(kind) = items::check_timing(timing) {
                            out.push(diag(&tf, pos, kind));
                        }
                        if !seen.insert(timing.tid.clone()) {
                            out.push(diag(
                                &tf,
                                pos,
                                CourseDiagnosticKind::DuplicateTid {
                                    tid: timing.tid.clone(),
                                },
                            ));
                        }
                        if lesson_ok && !tids.contains(&timing.tid) {
                            out.push(diag(
                                &tf,
                                pos,
                                CourseDiagnosticKind::UnknownTid {
                                    tid: timing.tid.clone(),
                                },
                            ));
                        }
                    }
                }
                Err(d) => out.push(diag(&tf, d.pos, CourseDiagnosticKind::Markup(d.kind))),
            }
        }
    }

    // 4. Экзамены курса.
    let mut ns_exams: HashMap<String, String> = HashMap::new();
    for path in &exam_paths {
        let Some(text) = sources.texts.get(path) else {
            continue;
        };
        let exam: ExamSpec = match parse_yaml(text) {
            Ok(exam) => exam,
            Err(d) => {
                out.push(diag(path, d.pos, CourseDiagnosticKind::Markup(d.kind)));
                continue;
            }
        };
        let spans = parse_yaml::<ExamSpans>(text).ok();
        let id_pos = field_pos(spans.as_ref(), |s| &s.id);
        let title_pos = field_pos(spans.as_ref(), |s| &s.title);
        let pass_pos = field_pos(spans.as_ref(), |s| &s.pass_ratio);
        let time_pos = spans
            .as_ref()
            .and_then(|s| s.time_limit_min.as_ref())
            .map_or(P1, pos_of);
        let pool_spans = item_spans(spans.as_ref().map(|s| s.pools.as_slice()));

        if !is_valid_id(&exam.id) {
            out.push(diag(
                path,
                id_pos,
                CourseDiagnosticKind::InvalidId {
                    id: exam.id.clone(),
                },
            ));
        }
        if let Some(first) = ns_exams.get(&exam.id) {
            out.push(diag(
                path,
                id_pos,
                CourseDiagnosticKind::DuplicateId {
                    id: exam.id.clone(),
                    first: first.clone(),
                },
            ));
        } else {
            ns_exams.insert(exam.id.clone(), loc(path, id_pos));
        }
        check_text(&mut out, &ui, path, title_pos, "title", &exam.title);
        for kind in items::check_exam_values(&exam) {
            let pos = match kind {
                CourseDiagnosticKind::InvalidTimeLimit => time_pos,
                _ => pass_pos,
            };
            out.push(diag(path, pos, kind));
        }
        for (i, pool) in exam.pools.iter().enumerate() {
            let pos = pool_spans.get(i).copied().unwrap_or(P1);
            let candidates: Vec<&Option<Vec<QuizType>>> = quiz_types
                .iter()
                .filter(|(key, _)| glob_match(&pool.from, key))
                .map(|(_, value)| value)
                .collect();
            if candidates.is_empty() {
                out.push(diag(
                    path,
                    pos,
                    CourseDiagnosticKind::PoolNoMatch {
                        from: pool.from.clone(),
                    },
                ));
                continue;
            }
            if candidates.iter().any(|value| value.is_none()) {
                continue;
            }
            let available: usize = candidates
                .iter()
                .filter_map(|value| value.as_ref())
                .flat_map(|types| types.iter())
                .filter(|quiz_type| {
                    pool.types
                        .as_ref()
                        .is_none_or(|allowed| allowed.contains(quiz_type))
                })
                .count();
            if pool.pick == 0 || pool.pick as usize > available {
                out.push(diag(
                    path,
                    pos,
                    CourseDiagnosticKind::PickOutOfRange {
                        pick: pool.pick,
                        available,
                    },
                ));
            }
        }
    }

    // 5. Ссылки словаря между собой (каскад: при ошибке словаря не проверяются).
    if !lexicon_failed {
        for (entry, (file, pos)) in entries.iter().zip(&entry_meta) {
            match entry {
                LexiconEntry::Word(word) => {
                    for rule in &word.rules {
                        if !rule_ids.contains(rule.as_str()) {
                            out.push(diag(
                                file,
                                *pos,
                                CourseDiagnosticKind::UnknownRule { id: rule.clone() },
                            ));
                        }
                    }
                }
                LexiconEntry::Phrase(phrase) => {
                    for rule in &phrase.rules {
                        if !rule_ids.contains(rule.as_str()) {
                            out.push(diag(
                                file,
                                *pos,
                                CourseDiagnosticKind::UnknownRule { id: rule.clone() },
                            ));
                        }
                    }
                }
                LexiconEntry::Formula(formula) => {
                    for id in formula.parts.values() {
                        if !entry_ids.contains(id.as_str()) {
                            out.push(diag(
                                file,
                                *pos,
                                CourseDiagnosticKind::UnknownEntry { id: id.clone() },
                            ));
                        }
                        used.insert(id.clone());
                    }
                }
                LexiconEntry::Law(law) => {
                    for id in law.parts.values() {
                        if !entry_ids.contains(id.as_str()) {
                            out.push(diag(
                                file,
                                *pos,
                                CourseDiagnosticKind::UnknownEntry { id: id.clone() },
                            ));
                        }
                        used.insert(id.clone());
                    }
                }
                _ => {}
            }
        }
    }

    // 6. Неиспользуемые элементы: только при полностью разобранном курсе.
    if !lexicon_failed && !any_lesson_failed && !any_quiz_failed {
        for (entry, (file, pos)) in entries.iter().zip(&entry_meta) {
            if !used.contains(entry.id()) {
                out.push(diag(
                    file,
                    *pos,
                    CourseDiagnosticKind::UnusedEntry {
                        id: entry.id().to_owned(),
                    },
                ));
            }
        }
    }

    out
}

/// Теневая структура `course.yaml` для позиций полей (без `deny_unknown_fields`).
#[derive(Deserialize)]
struct CourseSpans {
    format_version: Spanned<u32>,
    id: Spanned<String>,
    version: Spanned<String>,
    title: Spanned<LocalizedText>,
    content_lang: Spanned<String>,
    ui_lang: Spanned<String>,
    age: Spanned<[u8; 2]>,
    lessons: Vec<Spanned<String>>,
    #[serde(default)]
    exams: Vec<Spanned<String>>,
}

/// Теневая структура экзамена для позиций полей (без `deny_unknown_fields`).
#[derive(Deserialize)]
struct ExamSpans {
    id: Spanned<String>,
    title: Spanned<LocalizedText>,
    pass_ratio: Spanned<f64>,
    #[serde(default)]
    time_limit_min: Option<Spanned<u32>>,
    pools: Vec<Spanned<ExamPool>>,
}

/// Теневая структура `timings.override.yaml` для позиций элементов.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TimingsSpans {
    overrides: Vec<Spanned<TimingOverride>>,
}

/// Позиция обёрнутого значения; `1:1`, если позиция неизвестна (`0`).
fn pos_of<T>(span: &Spanned<T>) -> Pos {
    Pos {
        line: u32::try_from(span.referenced.line())
            .unwrap_or(u32::MAX)
            .max(1),
        col: u32::try_from(span.referenced.column())
            .unwrap_or(u32::MAX)
            .max(1),
    }
}

/// Позиция поля из теневой структуры; `1:1`, если её нет.
fn field_pos<S, T>(spans: Option<&S>, select: impl Fn(&S) -> &Spanned<T>) -> Pos {
    spans.map_or(P1, |spans| pos_of(select(spans)))
}

/// Позиции элементов списка обёрнутых значений.
fn item_spans<T>(spans: Option<&[Spanned<T>]>) -> Vec<Pos> {
    spans.map_or_else(Vec::new, |spans| spans.iter().map(pos_of).collect())
}

/// Имя файла словаря `lexicon/<name>.yaml` без `/` в `<name>`.
fn lexicon_file_name(path: &str) -> Option<&str> {
    let rest = path.strip_prefix("lexicon/")?;
    let name = rest.strip_suffix(".yaml")?;
    if name.is_empty() || name.contains('/') {
        return None;
    }
    Some(name)
}

/// Диагностика с файлом и позицией.
fn diag(file: &str, pos: Pos, kind: CourseDiagnosticKind) -> CourseDiagnostic {
    CourseDiagnostic {
        file: file.to_owned(),
        pos,
        kind,
    }
}

/// Первое определение в пространстве имён: `file:line:col`.
fn loc(file: &str, pos: Pos) -> String {
    format!("{file}:{pos}")
}

/// Проверяет id и уникальность в пространстве имён `namespace` (id → первое `file:line:col`).
fn check_id(
    out: &mut Vec<CourseDiagnostic>,
    file: &str,
    pos: Pos,
    id: &str,
    namespace: &mut HashMap<String, String>,
) {
    if !is_valid_id(id) {
        out.push(diag(
            file,
            pos,
            CourseDiagnosticKind::InvalidId { id: id.to_owned() },
        ));
    }
    if let Some(first) = namespace.get(id) {
        out.push(diag(
            file,
            pos,
            CourseDiagnosticKind::DuplicateId {
                id: id.to_owned(),
                first: first.clone(),
            },
        ));
    } else {
        namespace.insert(id.to_owned(), loc(file, pos));
    }
}

/// Тег языка элемента: `word`/`phrase` несут `lang`; остальные типы — только `LocalizedText`.
fn check_lang(out: &mut Vec<CourseDiagnostic>, file: &str, pos: Pos, tag: &str) {
    if !is_well_formed_lang(tag) {
        out.push(diag(
            file,
            pos,
            CourseDiagnosticKind::InvalidLang {
                tag: tag.to_owned(),
            },
        ));
    }
}

/// Текст для людей: корректные ключи-языки и непустой перевод на `ui_lang`.
fn check_text(
    out: &mut Vec<CourseDiagnostic>,
    ui: &str,
    file: &str,
    pos: Pos,
    field: &'static str,
    value: &LocalizedText,
) {
    for tag in value.keys() {
        if !is_well_formed_lang(tag) {
            out.push(diag(
                file,
                pos,
                CourseDiagnosticKind::InvalidLang { tag: tag.clone() },
            ));
        }
    }
    if value.get(ui).is_none_or(|text| text.trim().is_empty()) {
        out.push(diag(
            file,
            pos,
            CourseDiagnosticKind::MissingTranslation {
                lang: ui.to_owned(),
                field,
            },
        ));
    }
}

/// Список переводов: как [`check_text`], но пустой список и пустые строки — тоже пропуск.
fn check_list(
    out: &mut Vec<CourseDiagnostic>,
    ui: &str,
    file: &str,
    pos: Pos,
    field: &'static str,
    value: &LocalizedList,
) {
    for tag in value.keys() {
        if !is_well_formed_lang(tag) {
            out.push(diag(
                file,
                pos,
                CourseDiagnosticKind::InvalidLang { tag: tag.clone() },
            ));
        }
    }
    let missing = value
        .get(ui)
        .is_none_or(|items| items.is_empty() || items.iter().any(|item| item.trim().is_empty()));
    if missing {
        out.push(diag(
            file,
            pos,
            CourseDiagnosticKind::MissingTranslation {
                lang: ui.to_owned(),
                field,
            },
        ));
    }
}

/// Медиафайл: путь, формат и наличие; не больше одной диагностики.
fn check_media(
    out: &mut Vec<CourseDiagnostic>,
    sources: &CourseSources,
    file: &str,
    pos: Pos,
    base: &str,
    src: Option<&str>,
    expected: MediaKind,
) {
    let Some(src) = src else {
        return;
    };
    let Some(path) = resolve_path(base, src, true) else {
        out.push(diag(
            file,
            pos,
            CourseDiagnosticKind::InvalidPath {
                path: src.to_owned(),
            },
        ));
        return;
    };
    if media_kind(&path) != Some(expected) {
        out.push(diag(
            file,
            pos,
            CourseDiagnosticKind::UnsupportedMedia {
                path: src.to_owned(),
                expected: media_name(expected),
            },
        ));
        return;
    }
    if !sources.files.contains(&path) {
        out.push(diag(file, pos, CourseDiagnosticKind::MissingMedia { path }));
    }
}

/// Имя вида медиа для сообщения: `audio` или `image`.
const fn media_name(kind: MediaKind) -> &'static str {
    match kind {
        MediaKind::Audio => "audio",
        MediaKind::Image => "image",
    }
}

/// `prompt` упражнения любого варианта.
fn quiz_prompt(item: &QuizItem) -> Option<&LocalizedText> {
    match item {
        QuizItem::SingleChoice(q) => q.prompt.as_ref(),
        QuizItem::MultiChoice(q) => q.prompt.as_ref(),
        QuizItem::TypeAnswer(q) => q.prompt.as_ref(),
        QuizItem::Assemble(q) => q.prompt.as_ref(),
        QuizItem::MatchPairs(q) => q.prompt.as_ref(),
        QuizItem::Numeric(q) => q.prompt.as_ref(),
        QuizItem::ListenChoose(q) => q.prompt.as_ref(),
    }
}

/// `hint` упражнения любого варианта.
fn quiz_hint(item: &QuizItem) -> Option<&LocalizedText> {
    match item {
        QuizItem::SingleChoice(q) => q.hint.as_ref(),
        QuizItem::MultiChoice(q) => q.hint.as_ref(),
        QuizItem::TypeAnswer(q) => q.hint.as_ref(),
        QuizItem::Assemble(q) => q.hint.as_ref(),
        QuizItem::MatchPairs(q) => q.hint.as_ref(),
        QuizItem::Numeric(q) => q.hint.as_ref(),
        QuizItem::ListenChoose(q) => q.hint.as_ref(),
    }
}

/// `explain` упражнения любого варианта.
fn quiz_explain(item: &QuizItem) -> Option<&LocalizedText> {
    match item {
        QuizItem::SingleChoice(q) => q.explain.as_ref(),
        QuizItem::MultiChoice(q) => q.explain.as_ref(),
        QuizItem::TypeAnswer(q) => q.explain.as_ref(),
        QuizItem::Assemble(q) => q.explain.as_ref(),
        QuizItem::MatchPairs(q) => q.explain.as_ref(),
        QuizItem::Numeric(q) => q.explain.as_ref(),
        QuizItem::ListenChoose(q) => q.explain.as_ref(),
    }
}

/// `prompt_audio` упражнения: у `listen_choose` поле обязательно, у остальных — `Option`.
fn quiz_prompt_audio(item: &QuizItem) -> Option<&str> {
    match item {
        QuizItem::SingleChoice(q) => q.prompt_audio.as_deref(),
        QuizItem::MultiChoice(q) => q.prompt_audio.as_deref(),
        QuizItem::TypeAnswer(q) => q.prompt_audio.as_deref(),
        QuizItem::Assemble(q) => q.prompt_audio.as_deref(),
        QuizItem::MatchPairs(q) => q.prompt_audio.as_deref(),
        QuizItem::Numeric(q) => q.prompt_audio.as_deref(),
        QuizItem::ListenChoose(q) => Some(q.prompt_audio.as_str()),
    }
}

/// Обходит все блоки урока: собирает ссылки на словарь и `tid` слов `reading`.
fn collect_blocks(
    blocks: &[Block],
    course_prefix: &str,
    used: &mut HashSet<String>,
    tids: &mut HashSet<String>,
) {
    for block in blocks {
        match block {
            Block::Heading { inlines, .. } | Block::Paragraph { inlines } => {
                collect_inlines(inlines, course_prefix, false, used, tids);
            }
            Block::List { items, .. } => {
                for item in items {
                    collect_blocks(item, course_prefix, used, tids);
                }
            }
            Block::Table { head, rows, .. } => {
                for cell in head {
                    collect_inlines(cell, course_prefix, false, used, tids);
                }
                for row in rows {
                    for cell in row {
                        collect_inlines(cell, course_prefix, false, used, tids);
                    }
                }
            }
            Block::Image { .. } | Block::Practice { .. } => {}
            Block::Reading { sentences, .. } => {
                for sentence in sentences {
                    collect_inlines(&sentence.inlines, course_prefix, true, used, tids);
                }
            }
            Block::Theory { blocks } | Block::Callout { blocks, .. } => {
                collect_blocks(blocks, course_prefix, used, tids);
            }
            Block::MathBlock { entry, .. } => {
                if let Some(entry) = entry {
                    add_used(&entry.uid, course_prefix, used);
                }
            }
        }
    }
}

/// Обходит инлайны: ссылки и (в `reading`) `tid` слов, включая вложенные спаны.
fn collect_inlines(
    inlines: &[Inline],
    course_prefix: &str,
    in_reading: bool,
    used: &mut HashSet<String>,
    tids: &mut HashSet<String>,
) {
    for inline in inlines {
        match inline {
            Inline::Word { tid, entry, .. } => {
                if in_reading {
                    tids.insert(tid.clone());
                }
                if let Some(entry) = entry {
                    add_used(&entry.uid, course_prefix, used);
                }
            }
            Inline::Span {
                entry, children, ..
            } => {
                if let Some(entry) = entry {
                    add_used(&entry.uid, course_prefix, used);
                }
                collect_inlines(children, course_prefix, in_reading, used, tids);
            }
            Inline::Link { children, .. } => {
                collect_inlines(children, course_prefix, in_reading, used, tids);
            }
            Inline::Text { .. }
            | Inline::Space {}
            | Inline::Punct { .. }
            | Inline::Math { .. }
            | Inline::Code { .. }
            | Inline::Image { .. }
            | Inline::Break {} => {}
        }
    }
}

/// Добавляет в `used` id из UID `{course_id}/{entry_id}`.
fn add_used(uid: &str, course_prefix: &str, used: &mut HashSet<String>) {
    let id = uid.strip_prefix(course_prefix).unwrap_or(uid);
    used.insert(id.to_owned());
}
