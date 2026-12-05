//! Озвучка курса и отладочной фразы (ADR-29, `docs/02_COURSE_FORMAT.md` §2.3): задания из
//! курса → помощник Piper ([`super::TtsCache`]) → таймкоды слов (`mpt_core::align`) → WAV в
//! медиа-конвейер ([`crate::media::MediaCache`]).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use mpt_core::align::{WordSpan, align_sentence, split_interval};
use mpt_core::markup::{LessonContext, parse_lesson};
use mpt_core::model::{
    AudioRef, Block, DEFAULT_TTS_RATE_PERCENT, Inline, LexiconEntry, Sentence, Timing, tts_voice,
};
use serde::Serialize;

use super::{SentenceText, Synthesized, TtsCache, TtsError, Utterance};
use crate::course::LoadedCourse;
use crate::media::{MediaCache, MediaError};

/// Версия формата `<база>.json` у `mptc tts --say`.
pub(crate) const SAY_FORMAT: u32 = 1;

/// Произносимая единица предложения: слово или спан с `say`.
struct Unit {
    tids: Vec<String>,
    weights: Vec<u64>,
}

/// Покрытие таймкодами одного урока (или фразы `--say`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Coverage {
    /// Каталог урока (`lessons/01-knight`); у `--say` — пусто.
    pub(crate) dir: String,
    /// Слова озвученных `reading` с собственным интервалом (`WordSpan::matched`) или правкой.
    pub(crate) matched: usize,
    /// Все слова озвученных `reading` урока.
    pub(crate) total: usize,
}

impl Coverage {
    /// Доля `matched / total`; `total == 0` — `1.0`.
    #[must_use]
    pub(crate) fn ratio(&self) -> f64 {
        if self.total == 0 {
            1.0
        } else {
            self.matched as f64 / self.total as f64
        }
    }
}

/// Итог озвучки курса.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct VoiceReport {
    /// Покрытие по урокам в порядке `LoadedCourse::lessons`.
    pub(crate) lessons: Vec<Coverage>,
    /// Id элемента `word`/`phrase`, озвученного синтезом → аудио в пакете.
    pub(crate) entry_audio: BTreeMap<String, AudioRef>,
    /// Все файлы озвучки для пакета: имя в `media/` → файл в кэше `.mptc-cache/media`.
    pub(crate) media: BTreeMap<String, PathBuf>,
    /// Голоса, которыми что-то озвучено (для `manifest.tts_voices`), в порядке id.
    pub(crate) voices: BTreeSet<&'static str>,
}

/// Ошибка озвучки.
#[derive(Debug)]
pub(crate) enum VoiceError {
    /// Помощник Piper или кэш озвучки.
    Tts(TtsError),
    /// Медиа-конвейер (ffmpeg).
    Media(MediaError),
    /// Голос `--say` не из `TTS_VOICES`.
    UnknownVoice(String),
    /// Текст `--say` пуст или не разобрался как абзац `reading`.
    BadSayText(String),
    /// Запись `<база>.m4a`/`<база>.json`.
    Io {
        /// Файл.
        path: PathBuf,
        /// Причина.
        source: std::io::Error,
    },
}

impl fmt::Display for VoiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Tts(err) => write!(f, "{err}"),
            Self::Media(err) => write!(f, "{err}"),
            Self::UnknownVoice(voice) => {
                let allowed = mpt_core::model::TTS_VOICES
                    .iter()
                    .map(|voice| voice.id)
                    .collect::<Vec<_>>()
                    .join(", ");
                write!(f, "unknown voice `{voice}`; allowed: {allowed}")
            }
            Self::BadSayText(reason) => write!(f, "cannot synthesize the text: {reason}"),
            Self::Io { path, source } => write!(f, "{}: {source}", path.display()),
        }
    }
}

impl std::error::Error for VoiceError {}

/// Озвучивает курс: каждый `reading` без `audio` и каждый `word`/`phrase` без `audio`, если для
/// языка есть голос (`TtsConfig::voice_for`). Заполняет в `course.lessons[*].lesson` поля
/// `Block::Reading::audio` (`media/<имя>`, длительность), `t` у слов и предложений
/// (`timings.override.yaml` применён). Покрытие ниже `MIN_COVERAGE` — не ошибка здесь: её
/// объявляет вызывающий по [`VoiceReport::lessons`].
pub(crate) fn voice_course(
    course: &mut LoadedCourse,
    tts: &mut TtsCache,
    media: &mut MediaCache,
) -> Result<VoiceReport, VoiceError> {
    let mut report = VoiceReport {
        lessons: course
            .lessons
            .iter()
            .map(|lesson| Coverage {
                dir: lesson.dir.clone(),
                matched: 0,
                total: 0,
            })
            .collect(),
        entry_audio: BTreeMap::new(),
        media: BTreeMap::new(),
        voices: BTreeSet::new(),
    };
    let Some(cfg) = course.course.tts.as_ref() else {
        return Ok(report);
    };
    let rate = cfg.rate_percent.unwrap_or(DEFAULT_TTS_RATE_PERCENT);

    // Задания по голосам: сначала чтение, затем словарь.
    let mut jobs: BTreeMap<&'static str, Vec<(Target, Utterance)>> = BTreeMap::new();
    for (lesson_index, lesson) in course.lessons.iter().enumerate() {
        for (block_index, block) in lesson.lesson.blocks.iter().enumerate() {
            let Block::Reading {
                lang,
                audio: None,
                sentences,
                ..
            } = block
            else {
                continue;
            };
            if sentences.is_empty() {
                continue;
            }
            let Some(voice) = cfg.voice_for(lang).and_then(tts_voice) else {
                continue;
            };
            let utterance = Utterance {
                sentences: sentences.iter().map(|s| sentence_text(s).0).collect(),
            };
            jobs.entry(voice.id).or_default().push((
                Target::Reading {
                    lesson: lesson_index,
                    block: block_index,
                },
                utterance,
            ));
        }
    }
    for (entry_index, entry) in course.entries.iter().enumerate() {
        let (lang, audio, headword) = match entry {
            LexiconEntry::Word(word) => (&word.lang, word.audio.as_deref(), &word.headword),
            LexiconEntry::Phrase(phrase) => {
                (&phrase.lang, phrase.audio.as_deref(), &phrase.headword)
            }
            _ => continue,
        };
        if audio.is_some() {
            continue;
        }
        let Some(voice) = cfg.voice_for(lang).and_then(tts_voice) else {
            continue;
        };
        let utterance = Utterance {
            sentences: vec![SentenceText {
                text: headword.clone(),
                words: vec![headword.clone()],
            }],
        };
        jobs.entry(voice.id)
            .or_default()
            .push((Target::Entry { entry: entry_index }, utterance));
    }

    for (voice, plans) in jobs {
        let utterances: Vec<Utterance> = plans
            .iter()
            .map(|(_, utterance)| utterance.clone())
            .collect();
        let synthesized = tts
            .synthesize(voice, rate, &utterances)
            .map_err(VoiceError::Tts)?;
        for ((target, _), synth) in plans.into_iter().zip(synthesized) {
            let out = media.process(&synth.wav).map_err(VoiceError::Media)?;
            let audio = AudioRef {
                src: format!("media/{}", out.name),
                duration: out
                    .duration
                    .unwrap_or_else(|| seconds(synth.samples, synth.sample_rate)),
            };
            report.media.insert(out.name, out.path);
            report.voices.insert(voice);
            match target {
                Target::Reading { lesson, block } => {
                    let loaded = &mut course.lessons[lesson];
                    let overrides: HashMap<&str, (f64, f64)> = loaded
                        .overrides
                        .iter()
                        .map(|o| (o.tid.as_str(), (o.start, o.end)))
                        .collect();
                    let Some(Block::Reading {
                        audio: slot,
                        sentences,
                        ..
                    }) = loaded.lesson.blocks.get_mut(block)
                    else {
                        continue;
                    };
                    *slot = Some(audio);
                    let units: Vec<Vec<Unit>> = sentences
                        .iter()
                        .map(|sentence| sentence_text(sentence).1)
                        .collect();
                    let (matched, total) = apply_block(sentences, &units, &synth, &overrides);
                    report.lessons[lesson].matched += matched;
                    report.lessons[lesson].total += total;
                }
                Target::Entry { entry } => {
                    let id = course
                        .entries
                        .get(entry)
                        .map(LexiconEntry::id)
                        .unwrap_or_default()
                        .to_owned();
                    report.entry_audio.insert(id, audio);
                }
            }
        }
    }

    Ok(report)
}

/// Озвучивает одну фразу голосом `voice` (темп 100): `text` разбирается как один блок
/// `reading` на языке голоса; пишет `<base>.m4a` и `<base>.json` ([`SayDocument`]).
pub(crate) fn say(
    text: &str,
    voice: &str,
    base: &Path,
    tts: &mut TtsCache,
    media: &mut MediaCache,
) -> Result<Coverage, VoiceError> {
    let voice = tts_voice(voice).ok_or_else(|| VoiceError::UnknownVoice(voice.to_owned()))?;
    let text = text.trim();
    if text.is_empty() {
        return Err(VoiceError::BadSayText("empty text".to_owned()));
    }

    let source = format!(
        "---\nid: say\ntitle: {{ en: say }}\n---\n\n::: reading {{lang={}}}\n{}\n:::\n",
        voice.lang, text
    );
    let context = LessonContext {
        course_id: "local.say",
        content_lang: voice.lang,
        entries: &[],
        rules: &[],
        quiz: &[],
    };
    let parsed = parse_lesson(&source, &context).map_err(|diagnostics| {
        VoiceError::BadSayText(
            diagnostics
                .first()
                .map(ToString::to_string)
                .unwrap_or_else(|| "invalid text".to_owned()),
        )
    })?;
    let mut sentences = match parsed
        .lesson
        .blocks
        .into_iter()
        .find_map(|block| match block {
            Block::Reading { sentences, .. } => Some(sentences),
            _ => None,
        }) {
        Some(sentences) if !sentences.is_empty() => sentences,
        _ => return Err(VoiceError::BadSayText("no sentences".to_owned())),
    };

    let utterance = Utterance {
        sentences: sentences
            .iter()
            .map(|sentence| sentence_text(sentence).0)
            .collect(),
    };
    let synthesized = tts
        .synthesize(voice.id, DEFAULT_TTS_RATE_PERCENT, &[utterance])
        .map_err(VoiceError::Tts)?;
    let Some(synth) = synthesized.into_iter().next() else {
        return Err(VoiceError::BadSayText("no sentences".to_owned()));
    };
    let out = media.process(&synth.wav).map_err(VoiceError::Media)?;

    let units: Vec<Vec<Unit>> = sentences
        .iter()
        .map(|sentence| sentence_text(sentence).1)
        .collect();
    let overrides = HashMap::new();
    let (matched, total) = apply_block(&mut sentences, &units, &synth, &overrides);
    let duration = out
        .duration
        .unwrap_or_else(|| seconds(synth.samples, synth.sample_rate));

    let audio_path = append_extension(base, "m4a");
    let json_path = append_extension(base, "json");
    if let Some(parent) = audio_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|source| VoiceError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    fs::copy(&out.path, &audio_path).map_err(|source| VoiceError::Io {
        path: audio_path.clone(),
        source,
    })?;

    let document = SayDocument {
        format: SAY_FORMAT,
        voice: voice.id.to_owned(),
        lang: voice.lang.to_owned(),
        license: voice.license.to_owned(),
        attribution: voice.attribution.to_owned(),
        text: text.to_owned(),
        audio: AudioRef {
            src: audio_path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            duration,
        },
        coverage: SayCoverage { matched, total },
        sentences,
    };
    let json = serde_json::to_string_pretty(&document).map_err(|err| VoiceError::Io {
        path: json_path.clone(),
        source: std::io::Error::other(err.to_string()),
    })?;
    fs::write(&json_path, format!("{json}\n")).map_err(|source| VoiceError::Io {
        path: json_path,
        source,
    })?;

    Ok(Coverage {
        dir: String::new(),
        matched,
        total,
    })
}

/// Цель озвучки: блок урока или элемент словаря.
#[derive(Debug, Clone, Copy)]
enum Target {
    Reading { lesson: usize, block: usize },
    Entry { entry: usize },
}

/// Текст для помощника и единицы одного предложения.
fn sentence_text(sentence: &Sentence) -> (SentenceText, Vec<Unit>) {
    let mut text = SentenceText {
        text: String::new(),
        words: Vec::new(),
    };
    let mut units = Vec::new();
    text_inlines(&sentence.inlines, &mut text, &mut units);
    (text, units)
}

/// Собирает текст и произносимые единицы инлайнов в порядке документа.
fn text_inlines(inlines: &[Inline], text: &mut SentenceText, units: &mut Vec<Unit>) {
    for inline in inlines {
        match inline {
            Inline::Word {
                tid, text: word, ..
            } => {
                text.text.push_str(word);
                text.words.push(word.clone());
                units.push(Unit {
                    tids: vec![tid.clone()],
                    weights: vec![word.chars().count() as u64],
                });
            }
            Inline::Space {} => text.text.push(' '),
            Inline::Punct { text: punct } => text.text.push_str(punct),
            Inline::Span {
                say: Some(say),
                children,
                ..
            } => {
                text.text.push_str(say);
                let words = child_words(children);
                if !words.is_empty() {
                    units.push(Unit {
                        tids: words.iter().map(|(tid, _)| tid.clone()).collect(),
                        weights: words.iter().map(|(_, weight)| *weight).collect(),
                    });
                    text.words.push(say.clone());
                }
            }
            Inline::Span { children, .. } | Inline::Link { children, .. } => {
                text_inlines(children, text, units);
            }
            Inline::Text { text: value } | Inline::Code { text: value } => {
                text.text.push_str(value);
            }
            Inline::Break {} => text.text.push(' '),
            Inline::Math { .. } | Inline::Image { .. } => {}
        }
    }
}

/// Слова внутри спана с `say`: `tid` и длина текста, в порядке документа.
fn child_words(inlines: &[Inline]) -> Vec<(String, u64)> {
    let mut words = Vec::new();
    collect_words(inlines, &mut words);
    words
}

fn collect_words(inlines: &[Inline], words: &mut Vec<(String, u64)>) {
    for inline in inlines {
        match inline {
            Inline::Word { tid, text, .. } => {
                words.push((tid.clone(), text.chars().count() as u64));
            }
            Inline::Span { children, .. } | Inline::Link { children, .. } => {
                collect_words(children, words);
            }
            _ => {}
        }
    }
}

/// Таймкоды блока по ответу помощника; возвращает `(matched, total)` слов блока.
fn apply_block(
    sentences: &mut [Sentence],
    units: &[Vec<Unit>],
    synth: &Synthesized,
    overrides: &HashMap<&str, (f64, f64)>,
) -> (usize, usize) {
    let sample_rate = synth.sample_rate;
    let mut matched = 0usize;
    let mut total = 0usize;

    for (index, sentence) in sentences.iter_mut().enumerate() {
        let sentence_units = units.get(index).map(Vec::as_slice).unwrap_or(&[]);
        total += sentence_units
            .iter()
            .map(|unit| unit.tids.len())
            .sum::<usize>();

        let alignment = synth.sentences.get(index);
        let spans = alignment
            .map(|alignment| align_sentence(&alignment.words, &alignment.phonemes))
            .unwrap_or_default();
        let (start, samples) = alignment
            .map(|alignment| (alignment.start, alignment.samples))
            .unwrap_or((0, 0));

        let mut first: Option<f64> = None;
        let mut last: Option<f64> = None;
        for (unit_index, unit) in sentence_units.iter().enumerate() {
            let span = spans.get(unit_index).copied().unwrap_or(WordSpan {
                start: 0,
                end: 0,
                matched: false,
            });
            let intervals = if unit.tids.len() == 1 {
                vec![(span.start, span.end)]
            } else {
                split_interval(span.start, span.end, &unit.weights)
            };
            for (position, tid) in unit.tids.iter().enumerate() {
                let Some(&(part_start, part_end)) = intervals.get(position) else {
                    continue;
                };
                let is_override = overrides.contains_key(tid.as_str());
                let timing = match overrides.get(tid.as_str()) {
                    Some(&(override_start, override_end)) => Timing(override_start, override_end),
                    None => Timing(
                        seconds(start.saturating_add(part_start), sample_rate),
                        seconds(start.saturating_add(part_end), sample_rate),
                    ),
                };
                if is_override || span.matched {
                    matched += 1;
                }
                first.get_or_insert(timing.0);
                last = Some(timing.1);
                let _ = write_word_timing(&mut sentence.inlines, tid, timing);
            }
        }

        sentence.t = Some(match (first, last) {
            (Some(first), Some(last)) => Timing(first, last),
            _ => Timing(
                seconds(start, sample_rate),
                seconds(start.saturating_add(samples), sample_rate),
            ),
        });
    }

    (matched, total)
}

/// Записывает таймкод в `Word` с `tid` (внутри спанов и ссылок — тоже).
fn write_word_timing(inlines: &mut [Inline], tid: &str, timing: Timing) -> bool {
    for inline in inlines {
        match inline {
            Inline::Word {
                tid: word_tid, t, ..
            } if word_tid == tid => {
                *t = Some(timing);
                return true;
            }
            Inline::Span { children, .. } | Inline::Link { children, .. } => {
                if write_word_timing(children, tid, timing) {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// Сэмпл → секунды с округлением до миллисекунды.
fn seconds(sample: u64, sample_rate: u32) -> f64 {
    let rate = u64::from(sample_rate);
    if rate == 0 {
        return 0.0;
    }
    let millis = sample
        .saturating_mul(1000)
        .saturating_add(rate / 2)
        .saturating_div(rate);
    millis as f64 / 1000.0
}

/// Дописывает расширение к имени файла (`speech` → `speech.m4a`).
fn append_extension(base: &Path, extension: &str) -> PathBuf {
    let mut name = base.as_os_str().to_os_string();
    name.push(".");
    name.push(extension);
    PathBuf::from(name)
}

/// `<база>.json` у `mptc tts --say` (формат §2.3, версия [`SAY_FORMAT`]).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct SayDocument {
    /// [`SAY_FORMAT`].
    pub(crate) format: u32,
    /// Id голоса.
    pub(crate) voice: String,
    /// Язык голоса (BCP-47) — язык блока.
    pub(crate) lang: String,
    /// Лицензия голоса, SPDX.
    pub(crate) license: String,
    /// Атрибуция голоса; пусто — поле не пишется.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub(crate) attribution: String,
    /// Исходный текст.
    pub(crate) text: String,
    /// Аудио: `src` — имя файла `<база>.m4a` без каталога.
    pub(crate) audio: AudioRef,
    /// Покрытие таймкодами.
    pub(crate) coverage: SayCoverage,
    /// Предложения как в AST урока (§3.2) с `t` у слов и предложений.
    pub(crate) sentences: Vec<Sentence>,
}

/// Покрытие в [`SayDocument`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(crate) struct SayCoverage {
    /// Слова с собственным интервалом.
    pub(crate) matched: usize,
    /// Все слова.
    pub(crate) total: usize,
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::tts::helper::SentenceAlignment;

    fn reading_sentence(source: &str) -> Sentence {
        let context = LessonContext {
            course_id: "local.say",
            content_lang: "en",
            entries: &[],
            rules: &[],
            quiz: &[],
        };
        let parsed = parse_lesson(source, &context).expect("parse lesson");
        parsed
            .lesson
            .blocks
            .into_iter()
            .find_map(|block| match block {
                Block::Reading { mut sentences, .. } => sentences.drain(..).next(),
                _ => None,
            })
            .expect("reading sentence")
    }

    fn spoken(source: &str) -> (SentenceText, Vec<Unit>) {
        sentence_text(&reading_sentence(source))
    }

    fn synth(
        sample_rate: u32,
        start: u64,
        samples: u64,
        phonemes: &[(&str, u32)],
        words: &[&[&str]],
    ) -> Synthesized {
        Synthesized {
            wav: PathBuf::new(),
            sample_rate,
            samples,
            sentences: vec![SentenceAlignment {
                start,
                samples,
                phonemes: phonemes
                    .iter()
                    .map(|(phoneme, count)| ((*phoneme).to_owned(), *count))
                    .collect(),
                words: words
                    .iter()
                    .map(|word| word.iter().map(|part| (*part).to_owned()).collect())
                    .collect(),
            }],
            cached: false,
        }
    }

    fn word_inline(tid: &str, text: &str) -> Inline {
        Inline::Word {
            tid: tid.to_owned(),
            text: text.to_owned(),
            t: None,
            entry: None,
        }
    }

    fn sentence(inlines: Vec<Inline>) -> Sentence {
        Sentence {
            id: "s0".to_owned(),
            t: None,
            paragraph: false,
            inlines,
        }
    }

    #[test]
    fn sentence_text_uses_say_and_one_unit_per_word() {
        let (text, units) = spoken(
            "---\nid: say\ntitle: { en: say }\n---\n\n::: reading\n[Mr.]{say=\"Mister\"} Smith didn't.\n:::\n",
        );
        assert_eq!(text.text, "Mister Smith didn't.");
        assert_eq!(text.words, vec!["Mister", "Smith", "didn't"]);
        assert_eq!(units.len(), 3);
        assert_eq!(units[0].tids, vec!["s0.w0"]);
        assert_eq!(units[1].tids, vec!["s0.w1"]);
        assert_eq!(units[2].tids, vec!["s0.w2"]);
    }

    #[test]
    fn sentence_text_keeps_say_span_as_one_unit_with_word_weights() {
        let (text, units) = spoken(
            "---\nid: say\ntitle: { en: say }\n---\n\n::: reading\n[twenty one]{say=\"twenty-one\"} cats.\n:::\n",
        );
        assert_eq!(text.text, "twenty-one cats.");
        assert_eq!(text.words, vec!["twenty-one", "cats"]);
        assert_eq!(units[0].tids, vec!["s0.w0", "s0.w1"]);
        assert_eq!(units[0].weights, vec![6, 3]);
    }

    #[test]
    fn apply_block_converts_alignment_to_seconds() {
        let mut sentences = vec![sentence(vec![word_inline("s0.w0", "Sword")])];
        let units = vec![vec![Unit {
            tids: vec!["s0.w0".to_owned()],
            weights: vec![5],
        }]];
        let synth = synth(
            1000,
            1400,
            1000,
            &[("^", 100), ("s", 300), ("ɔː", 300), ("d", 200), ("!", 100)],
            &[&["s", "ˈ", "ɔː", "d"]],
        );

        let coverage = apply_block(
            &mut sentences,
            &units,
            &synth,
            &HashMap::<&str, (f64, f64)>::new(),
        );

        assert_eq!(coverage, (1, 1));
        let Inline::Word { t, .. } = &sentences[0].inlines[0] else {
            panic!("word expected");
        };
        assert_eq!(*t, Some(Timing(1.5, 2.3)));
        assert_eq!(sentences[0].t, Some(Timing(1.5, 2.3)));
    }

    #[test]
    fn apply_block_splits_say_span_between_words() {
        let mut sentences = vec![sentence(vec![
            word_inline("s0.w0", "twenty"),
            word_inline("s0.w1", "one"),
        ])];
        let units = vec![vec![Unit {
            tids: vec!["s0.w0".to_owned(), "s0.w1".to_owned()],
            weights: vec![6, 3],
        }]];
        let synth = synth(1000, 0, 900, &[("a", 900)], &[&["a"]]);

        let coverage = apply_block(
            &mut sentences,
            &units,
            &synth,
            &HashMap::<&str, (f64, f64)>::new(),
        );

        assert_eq!(coverage, (2, 2));
        let Inline::Word { t, .. } = &sentences[0].inlines[0] else {
            panic!("word expected");
        };
        assert_eq!(*t, Some(Timing(0.0, 0.6)));
        let Inline::Word { t, .. } = &sentences[0].inlines[1] else {
            panic!("word expected");
        };
        assert_eq!(*t, Some(Timing(0.6, 0.9)));
    }

    #[test]
    fn apply_block_override_wins_and_counts_as_matched() {
        let mut sentences = vec![sentence(vec![word_inline("s0.w0", "Sword")])];
        let units = vec![vec![Unit {
            tids: vec!["s0.w0".to_owned()],
            weights: vec![5],
        }]];
        let synth = synth(1000, 0, 1000, &[("k", 1000)], &[&["z"]]);
        let overrides = HashMap::from([("s0.w0", (0.1, 0.5))]);

        let coverage = apply_block(&mut sentences, &units, &synth, &overrides);

        assert_eq!(coverage, (1, 1));
        let Inline::Word { t, .. } = &sentences[0].inlines[0] else {
            panic!("word expected");
        };
        assert_eq!(*t, Some(Timing(0.1, 0.5)));
        assert_eq!(sentences[0].t, Some(Timing(0.1, 0.5)));
    }

    #[test]
    fn seconds_rounds_to_milliseconds() {
        assert_eq!(seconds(0, 22050), 0.0);
        assert_eq!(seconds(11025, 22050), 0.5);
        assert_eq!(seconds(100, 22050), 0.005);
        let _ = seconds(u64::MAX, 1);
    }

    #[cfg(unix)]
    #[test]
    fn voice_course_voices_readings_and_entries_then_reuses_caches() {
        use crate::media::Tools;
        use crate::tts::TtsCache;
        use crate::tts::helper::TtsEnv;

        let dir = temp_dir("voice-course");
        let course_dir = dir.join("course");
        copy_dir(Path::new(FIXTURES), &course_dir);
        let log = dir.join("python.log");
        let ffmpeg_log = dir.join("ffmpeg.log");
        let request_log = dir.join("request.json");
        let python = fake_python(&dir, &log, &request_log, &response(), 2);
        let voices = dir.join("voices");
        fs::create_dir_all(&voices).expect("voices dir");
        let onnx = voices.join("en_GB-alba-medium.onnx");
        let config = voices.join("en_GB-alba-medium.onnx.json");
        fs::write(&onnx, b"onnx").expect("onnx");
        fs::write(&config, b"config").expect("config");
        let lock = format!(
            "en_GB-alba-medium {} {} https://example.test/\n",
            sha256(b"onnx"),
            sha256(b"config")
        );
        let env = TtsEnv {
            python,
            voices_dir: voices,
        };
        let mut tts = TtsCache::new(dir.join("cache/tts"), Some(env)).with_lock(&lock);
        let mut media = MediaCache::new(
            dir.join("cache/media"),
            Some(Tools {
                ffmpeg: fake_tool(&dir, "ffmpeg", true),
                ffprobe: fake_tool(&dir, "ffprobe", false),
            }),
        );

        let (mut course, _) = crate::course::load_course(&course_dir).expect("load");
        let report = voice_course(&mut course, &mut tts, &mut media).expect("voice");
        assert_eq!(
            fs::read_to_string(&log).expect("log"),
            "run\n",
            "one helper run for all voices"
        );
        let request: serde_json::Value =
            serde_json::from_slice(&fs::read(&request_log).expect("request")).expect("json");
        assert_eq!(
            request["jobs"],
            serde_json::json!([
                {
                    "sentences": [
                        {"text": "Knight!", "words": ["Knight"]},
                        {"text": "Sword!", "words": ["Sword"]}
                    ]
                },
                {"sentences": [{"text": "sword", "words": ["sword"]}]}
            ])
        );

        assert_eq!(report.voices, BTreeSet::from(["en_GB-alba-medium"]));
        assert_eq!(
            report.lessons,
            vec![Coverage {
                dir: "lessons/01-knight".to_owned(),
                matched: 2,
                total: 2,
            }]
        );
        assert_eq!(report.entry_audio.len(), 1);
        assert!(report.entry_audio.contains_key("sword"));
        assert_eq!(report.media.len(), 2);

        let Some(Block::Reading {
            audio, sentences, ..
        }) = course.lessons[0].lesson.blocks.first()
        else {
            panic!("reading expected");
        };
        let audio = audio.as_ref().expect("reading audio");
        assert!(audio.src.starts_with("media/"));
        assert_eq!(audio.duration, 2.4);
        assert_eq!(sentences[0].t, Some(Timing(0.1, 0.5)));
        assert_eq!(sentences[1].t, Some(Timing(1.5, 2.3)));

        let (mut course, _) = crate::course::load_course(&course_dir).expect("load again");
        let second = voice_course(&mut course, &mut tts, &mut media).expect("voice again");
        assert_eq!(second, report);
        assert_eq!(fs::read_to_string(&log).expect("log"), "run\n");
        assert_eq!(
            fs::read_to_string(&ffmpeg_log).expect("ffmpeg log"),
            "ffmpeg\nffmpeg\n"
        );
    }

    const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/good-minimal");

    #[cfg(unix)]
    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mptc-voice-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    #[cfg(unix)]
    fn copy_dir(from: &Path, to: &Path) {
        fs::create_dir_all(to).expect("create dir");
        for entry in fs::read_dir(from).expect("read dir") {
            let entry = entry.expect("entry");
            let target = to.join(entry.file_name());
            if entry.file_type().expect("file type").is_dir() {
                copy_dir(&entry.path(), &target);
            } else {
                fs::copy(entry.path(), &target).expect("copy file");
            }
        }
    }

    fn sha256(bytes: &[u8]) -> String {
        use sha2::{Digest, Sha256};

        let mut hasher = Sha256::new();
        hasher.update(bytes);
        let digest = hasher.finalize();
        digest.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    #[cfg(unix)]
    fn fake_python(dir: &Path, log: &Path, request: &Path, response: &str, wavs: usize) -> PathBuf {
        let path = dir.join("python.sh");
        let mut body = format!(
            "#!/bin/sh\nprintf 'run\\n' >> '{log}'\ncat > '{request}'\nout=\nprev=\n\
             for arg in \"$@\"; do\n  if [ \"$prev\" = \"--out-dir\" ]; then out=\"$arg\"; fi\n  prev=\"$arg\"\ndone\n",
            log = log.display(),
            request = request.display()
        );
        for index in 0..wavs {
            body.push_str(&format!("printf 'wav-{index}' > \"$out/{index}.wav\"\n"));
        }
        body.push_str(&format!(
            "cat > \"$out/response.json\" <<'EOF'\n{response}\nEOF\ncat \"$out/response.json\"\n"
        ));
        write_executable(&path, &body);
        path
    }

    #[cfg(unix)]
    fn fake_tool(dir: &Path, name: &str, ffmpeg: bool) -> PathBuf {
        let path = dir.join(format!("{name}.sh"));
        let body = if ffmpeg {
            format!(
                "#!/bin/sh\nprintf 'ffmpeg\\n' >> '{log}'\nif [ \"$1\" = \"-version\" ]; then exit 0; fi\n\
                 input=\nlast=\nprev=\n\
                 for arg in \"$@\"; do\n  if [ \"$prev\" = \"-i\" ]; then input=\"$arg\"; fi\n  prev=\"$arg\"\n  last=\"$arg\"\ndone\n\
                 printf 'fake:' > \"$last\"\ncat \"$input\" >> \"$last\"\n",
                log = dir.join("ffmpeg.log").display()
            )
        } else {
            "#!/bin/sh\nif [ \"$1\" = \"-version\" ]; then exit 0; fi\nprintf '2.4\\n'\n".to_owned()
        };
        write_executable(&path, &body);
        path
    }

    #[cfg(unix)]
    fn write_executable(path: &Path, body: &str) {
        use std::os::unix::fs::PermissionsExt as _;

        fs::write(path, body).expect("write script");
        let mut permissions = fs::metadata(path).expect("metadata").permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(path, permissions).expect("chmod");
    }

    #[cfg(unix)]
    fn response() -> String {
        serde_json::json!({
            "protocol": 1,
            "piper_version": "1.8.0",
            "onnxruntime_version": "1.32.0",
            "sample_rate": 1000,
            "jobs": [
                {
                    "samples": 2400,
                    "sentences": [
                        {
                            "start": 0,
                            "samples": 1000,
                            "phonemes": [["^", 100], ["n", 300], ["aɪ", 300], ["t", 200], ["!", 100]],
                            "words": [["n", "ˈ", "aɪ", "t"]]
                        },
                        {
                            "start": 1400,
                            "samples": 1000,
                            "phonemes": [["^", 100], ["s", 300], ["ɔː", 300], ["d", 200], ["!", 100]],
                            "words": [["s", "ˈ", "ɔː", "d"]]
                        }
                    ]
                },
                {
                    "samples": 500,
                    "sentences": [
                        {
                            "start": 0,
                            "samples": 500,
                            "phonemes": [["s", 200], ["ɔː", 200], ["d", 100]],
                            "words": [["s", "ˈ", "ɔː", "d"]]
                        }
                    ]
                }
            ]
        })
        .to_string()
    }
}
