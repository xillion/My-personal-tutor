//! `mptc build <dir> [-o <file>]` (T-106): проверка и озвучка курса → медиа →
//! детерминированный zip `.mpt` (`docs/02_COURSE_FORMAT.md` §3).
//!
//! Пакет собирается в памяти (курс маленький) и пишется в `<out>.tmp`, затем переименовывается.
//! Порядок записей, время, права и уровень Deflate зафиксированы: две сборки с тёплым кэшем и
//! одним `SOURCE_DATE_EPOCH` побайтно совпадают.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs::{self, File};
use std::io::{Seek, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use mpt_core::model::{
    Block, CompiledLesson, CompiledLexicon, CompilerInfo, ExamRef, FORMAT_VERSION, Inline,
    LessonRef, LexiconEntry, Manifest, QuizItem, TtsVoiceCredit, tts_voice,
};
use mpt_core::package::{compile_exam, content_hash, sha256_tag};
use mpt_core::validate::resolve_path;
use serde::Serialize;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, System, ZipWriter};

use crate::course::LoadedCourse;
use crate::media::{MediaCache, MediaError};
use crate::tts::TtsCache;
use crate::tts::voice::{VoiceReport, voice_course};

/// Минимальная версия приложения, semver (ADR-18). Поднимается, когда пакет получает поле,
/// которого старое приложение не умеет читать, и это нельзя выразить версией формата (§4).
const MIN_APP_VERSION: &str = "0.1.0";

/// Явный уровень Deflate (flate2 по умолчанию): смена default в крейте не изменит байты.
const DEFLATE_LEVEL: i64 = 6;

/// Разрешённые пути медиа: путь от корня курса → имя файла в пакете.
type MediaNames = BTreeMap<String, String>;

/// Медиа пакета: имя файла → файл в кэше.
type MediaFiles = BTreeMap<String, PathBuf>;

/// Ошибка сборки пакета. `Display` — одна строка без префикса `mptc: `.
#[derive(Debug)]
enum BuildError {
    /// Ошибка ввода-вывода.
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    /// Медиа-конвейер (ffmpeg).
    Media(MediaError),
    /// Сериализация JSON пакета.
    Json {
        path: String,
        source: serde_json::Error,
    },
    /// Запись zip.
    Zip(zip::result::ZipError),
    /// `SOURCE_DATE_EPOCH` задан, но не неотрицательное целое число секунд.
    InvalidSourceDateEpoch,
    /// Нарушен внутренний инвариант после успешной проверки курса.
    Internal(String),
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, source } => write!(f, "{}: {source}", path.display()),
            Self::Media(err) => write!(f, "{err}"),
            Self::Json { path, source } => write!(f, "{path}: {source}"),
            Self::Zip(err) => write!(f, "zip: {err}"),
            Self::InvalidSourceDateEpoch => write!(f, "invalid SOURCE_DATE_EPOCH"),
            Self::Internal(message) => write!(f, "internal error: {message}"),
        }
    }
}

impl From<zip::result::ZipError> for BuildError {
    fn from(err: zip::result::ZipError) -> Self {
        Self::Zip(err)
    }
}

impl std::error::Error for BuildError {}

/// Собирает пакет. `out` — `None`: `dist/courses/<id>.mpt` относительно текущего каталога.
pub(crate) fn run(root: &Path, out: Option<&Path>) -> ExitCode {
    let mut course = match crate::load_course_report(root) {
        Some(course) => course,
        None => return ExitCode::FAILURE,
    };

    // Ошибка окружения видна до долгой озвучки и не оставляет выходного файла.
    let built_at = match built_at() {
        Ok(value) => value,
        Err(err) => {
            eprintln!("mptc: {err}");
            return ExitCode::FAILURE;
        }
    };

    let absolute = std::path::absolute(root).unwrap_or_else(|_| root.to_path_buf());
    let mut tts = TtsCache::new(absolute.join(".mptc-cache/tts"), None);
    let mut media = MediaCache::new(absolute.join(".mptc-cache/media"), None);
    let voice = match voice_course(&mut course, &mut tts, &mut media) {
        Ok(report) => report,
        Err(err) => {
            eprintln!("mptc: {err}");
            return ExitCode::FAILURE;
        }
    };
    if !crate::print_coverage(&voice) {
        return ExitCode::FAILURE;
    }

    let out = match out {
        Some(path) => path.to_path_buf(),
        None => PathBuf::from("dist/courses").join(format!("{}.mpt", course.course.id)),
    };
    match build_package(&absolute, &mut course, &voice, &mut media, &built_at, &out) {
        Ok((files, size)) => {
            eprintln!(
                "mptc: built {} ({files} files, {size} bytes)",
                out.display()
            );
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("mptc: {err}");
            ExitCode::FAILURE
        }
    }
}

/// Собирает все файлы пакета и записывает zip. Возвращает `(число файлов, размер в байтах)`.
fn build_package(
    root: &Path,
    course: &mut LoadedCourse,
    voice: &VoiceReport,
    media_cache: &mut MediaCache,
    built_at: &str,
    out: &Path,
) -> Result<(usize, u64), BuildError> {
    let (names, media) = process_course_media(root, course, voice, media_cache)?;
    rewrite_lessons(course, &names)?;
    rewrite_lexicon(course, voice, &names)?;

    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    insert_json(
        &mut files,
        "lexicon.json",
        &CompiledLexicon {
            entries: course.entries.clone(),
            rules: course.rules.clone(),
        },
    )?;
    for loaded in &course.lessons {
        insert_json(
            &mut files,
            &format!("lessons/{}.json", loaded.lesson.id),
            &loaded.lesson,
        )?;
    }

    let quizzes: Vec<(String, String, Vec<QuizItem>)> = course
        .lessons
        .iter()
        .filter(|lesson| !lesson.quiz.is_empty())
        .map(|lesson| {
            (
                format!("{}/quiz.yaml", lesson.dir),
                lesson.lesson.id.clone(),
                lesson.quiz.clone(),
            )
        })
        .collect();
    for exam in &course.exams {
        let refs: Vec<(&str, &str, &[QuizItem])> = quizzes
            .iter()
            .map(|(path, lesson, items)| (path.as_str(), lesson.as_str(), items.as_slice()))
            .collect();
        let compiled = compile_exam(exam, &refs);
        insert_json(&mut files, &format!("exams/{}.json", exam.id), &compiled)?;
    }

    for (name, path) in &media {
        let bytes = fs::read(path).map_err(|source| BuildError::Io {
            path: path.clone(),
            source,
        })?;
        files.insert(format!("media/{name}"), bytes);
    }

    let manifest_files: BTreeMap<String, String> = files
        .iter()
        .map(|(path, bytes)| (path.clone(), sha256_tag(bytes)))
        .collect();
    let manifest = Manifest {
        format_version: FORMAT_VERSION,
        id: course.course.id.clone(),
        version: course.course.version.clone(),
        title: course.course.title.clone(),
        subject: course.course.subject.clone(),
        content_lang: course.course.content_lang.clone(),
        ui_lang: course.course.ui_lang.clone(),
        age: course.course.age,
        authors: course.course.authors.clone(),
        license: course.course.license.clone(),
        tts_voices: voice_credits(voice)?,
        lessons: course
            .lessons
            .iter()
            .map(|lesson| LessonRef {
                id: lesson.lesson.id.clone(),
                title: lesson.lesson.title.clone(),
                file: format!("lessons/{}.json", lesson.lesson.id),
            })
            .collect(),
        exams: course
            .exams
            .iter()
            .map(|exam| ExamRef {
                id: exam.id.clone(),
                kind: exam.kind,
                file: format!("exams/{}.json", exam.id),
            })
            .collect(),
        compiler: CompilerInfo {
            name: "mptc".to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
        },
        min_app_version: MIN_APP_VERSION.to_owned(),
        built_at: built_at.to_owned(),
        content_hash: content_hash(&manifest_files),
        files: manifest_files,
        signature: None,
    };
    let manifest_bytes =
        serde_json::to_vec_pretty(&manifest).map_err(|source| BuildError::Json {
            path: "manifest.json".to_owned(),
            source,
        })?;
    write_zip(out, &manifest_bytes, &files)
}

/// Собирает и перекодирует все медиа, которые не сделала озвучка: картинки/аудио AST урока
/// (база — каталог урока) и `audio`/`image` словаря (база — корень курса).
fn process_course_media(
    root: &Path,
    course: &LoadedCourse,
    voice: &VoiceReport,
    cache: &mut MediaCache,
) -> Result<(MediaNames, MediaFiles), BuildError> {
    let mut sources = BTreeSet::new();
    for loaded in &course.lessons {
        collect_lesson_media(&loaded.lesson, &loaded.dir, &mut sources)?;
    }
    for entry in &course.entries {
        if !voice.entry_audio.contains_key(entry.id())
            && let Some(audio) = entry_audio(entry)
        {
            add_source("", audio, &mut sources)?;
        }
        if let Some(image) = entry_image(entry) {
            add_source("", image, &mut sources)?;
        }
    }

    let mut media = voice.media.clone();
    let mut names = BTreeMap::new();
    for resolved in &sources {
        let output = cache
            .process(&root.join(resolved))
            .map_err(BuildError::Media)?;
        names.insert(resolved.clone(), output.name.clone());
        media.entry(output.name).or_insert(output.path);
    }
    Ok((names, media))
}

/// Записывает в `out` zip: первым `manifest.json`, затем остальные пути побайтно по возрастанию.
fn write_zip(
    out: &Path,
    manifest: &[u8],
    files: &BTreeMap<String, Vec<u8>>,
) -> Result<(usize, u64), BuildError> {
    if let Some(parent) = out.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|source| BuildError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let tmp = tmp_path(out);
    let result = (|| -> Result<u64, BuildError> {
        let file = File::create(&tmp).map_err(|source| BuildError::Io {
            path: tmp.clone(),
            source,
        })?;
        let mut zip = ZipWriter::new(file);
        write_entry(&mut zip, "manifest.json", manifest, true)?;
        for (path, bytes) in files {
            write_entry(&mut zip, path, bytes, path.ends_with(".json"))?;
        }
        let file = zip.finish()?;
        let size = file
            .metadata()
            .map_err(|source| BuildError::Io {
                path: tmp.clone(),
                source,
            })?
            .len();
        file.sync_all().map_err(|source| BuildError::Io {
            path: tmp.clone(),
            source,
        })?;
        drop(file);
        replace_file(&tmp, out)?;
        Ok(size)
    })();

    match result {
        Ok(size) => Ok((files.len() + 1, size)),
        Err(err) => {
            let _ = fs::remove_file(&tmp);
            Err(err)
        }
    }
}

/// Одна запись zip: время 1980-01-01, права `0o644`, Unix, без extra-полей и комментариев.
fn write_entry<W: Write + Seek>(
    zip: &mut ZipWriter<W>,
    path: &str,
    bytes: &[u8],
    deflated: bool,
) -> Result<(), BuildError> {
    let method = if deflated {
        CompressionMethod::Deflated
    } else {
        CompressionMethod::Stored
    };
    let mut options = SimpleFileOptions::DEFAULT
        .compression_method(method)
        .last_modified_time(DateTime::default())
        .unix_permissions(0o644)
        .system(System::Unix)
        .large_file(false);
    if deflated {
        options = options.compression_level(Some(DEFLATE_LEVEL));
    }
    zip.start_file(path, options)?;
    zip.write_all(bytes).map_err(|source| BuildError::Io {
        path: PathBuf::from(path),
        source,
    })
}

/// `<out>.tmp` в каталоге результата.
fn tmp_path(out: &Path) -> PathBuf {
    let mut name = out.as_os_str().to_os_string();
    name.push(".tmp");
    PathBuf::from(name)
}

/// Атомарная замена `to` файлом `from` (на Windows `rename` не перезаписывает цель).
fn replace_file(from: &Path, to: &Path) -> Result<(), BuildError> {
    match fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists || to.exists() => {
            fs::remove_file(to).map_err(|source| BuildError::Io {
                path: to.to_path_buf(),
                source,
            })?;
            fs::rename(from, to).map_err(|source| BuildError::Io {
                path: to.to_path_buf(),
                source,
            })
        }
        Err(source) => Err(BuildError::Io {
            path: to.to_path_buf(),
            source,
        }),
    }
}

/// `built_at`: `SOURCE_DATE_EPOCH` (секунды, UTC) или текущее время; RFC 3339 без долей.
fn built_at() -> Result<String, BuildError> {
    match std::env::var_os("SOURCE_DATE_EPOCH") {
        Some(value) => {
            let text = value.to_str().ok_or(BuildError::InvalidSourceDateEpoch)?;
            if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(BuildError::InvalidSourceDateEpoch);
            }
            let seconds = text
                .parse::<u64>()
                .map_err(|_| BuildError::InvalidSourceDateEpoch)?;
            Ok(rfc3339_utc(seconds))
        }
        None => {
            let seconds = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|duration| duration.as_secs())
                .unwrap_or(0);
            Ok(rfc3339_utc(seconds))
        }
    }
}

/// RFC 3339 UTC с `Z` и без долей секунды (`2026-11-26T09:00:00Z`).
fn rfc3339_utc(seconds: u64) -> String {
    // Дней в u64 максимум ~2.1e14 — в i64 помещается; алгоритм гражданского календаря
    // (Howard Hinnant) работает с днями от 1970-01-01.
    let days = (seconds / 86_400) as i64;
    let day_seconds = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    let hour = (day_seconds / 3_600) as u32;
    let minute = ((day_seconds % 3_600) / 60) as u32;
    let second = (day_seconds % 60) as u32;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Гражданская дата по числу дней от 1970-01-01 (алгоритм Hinnant, ≤ 30 строк).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (year + i64::from(month <= 2), month as u32, day as u32)
}

/// Голоса для `manifest.tts_voices` в порядке id.
fn voice_credits(voice: &VoiceReport) -> Result<Vec<TtsVoiceCredit>, BuildError> {
    voice
        .voices
        .iter()
        .map(|id| {
            tts_voice(id)
                .map(TtsVoiceCredit::from)
                .ok_or_else(|| BuildError::Internal(format!("voice `{id}` is not in TTS_VOICES")))
        })
        .collect()
}

/// JSON-файл пакета: компактно, без завершающего перевода строки.
fn insert_json<T: Serialize>(
    files: &mut BTreeMap<String, Vec<u8>>,
    path: &str,
    value: &T,
) -> Result<(), BuildError> {
    let bytes = serde_json::to_vec(value).map_err(|source| BuildError::Json {
        path: path.to_owned(),
        source,
    })?;
    files.insert(path.to_owned(), bytes);
    Ok(())
}

/// Медиа конкретного урока: `Block::Image` и `Inline::Image` на любой глубине.
fn collect_lesson_media(
    lesson: &CompiledLesson,
    base: &str,
    out: &mut BTreeSet<String>,
) -> Result<(), BuildError> {
    for block in &lesson.blocks {
        collect_block_media(block, base, out)?;
    }
    Ok(())
}

fn collect_block_media(
    block: &Block,
    base: &str,
    out: &mut BTreeSet<String>,
) -> Result<(), BuildError> {
    match block {
        Block::Heading { inlines, .. } | Block::Paragraph { inlines } => {
            collect_inlines_media(inlines, base, out)
        }
        Block::List { items, .. } => {
            for item in items {
                for block in item {
                    collect_block_media(block, base, out)?;
                }
            }
            Ok(())
        }
        Block::Table { head, rows, .. } => {
            for cell in head {
                collect_inlines_media(cell, base, out)?;
            }
            for row in rows {
                for cell in row {
                    collect_inlines_media(cell, base, out)?;
                }
            }
            Ok(())
        }
        Block::Image { src, .. } => add_source(base, src, out),
        Block::Reading { sentences, .. } => {
            for sentence in sentences {
                collect_inlines_media(&sentence.inlines, base, out)?;
            }
            Ok(())
        }
        Block::Theory { blocks } | Block::Callout { blocks, .. } => {
            for block in blocks {
                collect_block_media(block, base, out)?;
            }
            Ok(())
        }
        Block::MathBlock { .. } | Block::Practice { .. } => Ok(()),
    }
}

fn collect_inlines_media(
    inlines: &[Inline],
    base: &str,
    out: &mut BTreeSet<String>,
) -> Result<(), BuildError> {
    for inline in inlines {
        match inline {
            Inline::Image { src, .. } => add_source(base, src, out)?,
            Inline::Span { children, .. } | Inline::Link { children, .. } => {
                collect_inlines_media(children, base, out)?;
            }
            _ => {}
        }
    }
    Ok(())
}

/// Переписывает `src` уроков на `media/…` и заполняет `quiz` (нужен Rust-стороне приложения).
fn rewrite_lessons(
    course: &mut LoadedCourse,
    names: &BTreeMap<String, String>,
) -> Result<(), BuildError> {
    for loaded in &mut course.lessons {
        let base = loaded.dir.clone();
        rewrite_lesson_media(&mut loaded.lesson, &base, names)?;
        loaded.lesson.quiz = loaded.quiz.clone();
    }
    Ok(())
}

fn rewrite_lesson_media(
    lesson: &mut CompiledLesson,
    base: &str,
    names: &BTreeMap<String, String>,
) -> Result<(), BuildError> {
    for block in &mut lesson.blocks {
        rewrite_block_media(block, base, names)?;
    }
    Ok(())
}

fn rewrite_block_media(
    block: &mut Block,
    base: &str,
    names: &BTreeMap<String, String>,
) -> Result<(), BuildError> {
    match block {
        Block::Heading { inlines, .. } | Block::Paragraph { inlines } => {
            rewrite_inlines_media(inlines, base, names)
        }
        Block::List { items, .. } => {
            for item in items {
                for block in item {
                    rewrite_block_media(block, base, names)?;
                }
            }
            Ok(())
        }
        Block::Table { head, rows, .. } => {
            for cell in head {
                rewrite_inlines_media(cell, base, names)?;
            }
            for row in rows {
                for cell in row {
                    rewrite_inlines_media(cell, base, names)?;
                }
            }
            Ok(())
        }
        Block::Image { src, .. } => {
            *src = mapped_media(base, src, names)?;
            Ok(())
        }
        Block::Reading { sentences, .. } => {
            for sentence in sentences {
                rewrite_inlines_media(&mut sentence.inlines, base, names)?;
            }
            Ok(())
        }
        Block::Theory { blocks } | Block::Callout { blocks, .. } => {
            for block in blocks {
                rewrite_block_media(block, base, names)?;
            }
            Ok(())
        }
        Block::MathBlock { .. } | Block::Practice { .. } => Ok(()),
    }
}

fn rewrite_inlines_media(
    inlines: &mut [Inline],
    base: &str,
    names: &BTreeMap<String, String>,
) -> Result<(), BuildError> {
    for inline in inlines {
        match inline {
            Inline::Image { src, .. } => {
                *src = mapped_media(base, src, names)?;
            }
            Inline::Span { children, .. } | Inline::Link { children, .. } => {
                rewrite_inlines_media(children, base, names)?;
            }
            _ => {}
        }
    }
    Ok(())
}

/// Переписывает `audio`/`image` словаря; TTS-аудио берёт готовый `AudioRef.src`.
fn rewrite_lexicon(
    course: &mut LoadedCourse,
    voice: &VoiceReport,
    names: &BTreeMap<String, String>,
) -> Result<(), BuildError> {
    for entry in &mut course.entries {
        let id = entry.id().to_owned();
        if let Some(slot) = entry_audio_mut(entry)
            && let Some(src) = slot.as_deref()
        {
            *slot = Some(mapped_media("", src, names)?);
        }
        if let Some(audio) = voice.entry_audio.get(&id)
            && let Some(slot) = entry_audio_mut(entry)
        {
            *slot = Some(audio.src.clone());
        }
        if let Some(slot) = entry_image_mut(entry)
            && let Some(src) = slot.as_deref()
        {
            *slot = Some(mapped_media("", src, names)?);
        }
    }
    Ok(())
}

/// `audio` элемента `word`/`phrase`.
fn entry_audio(entry: &LexiconEntry) -> Option<&str> {
    match entry {
        LexiconEntry::Word(word) => word.audio.as_deref(),
        LexiconEntry::Phrase(phrase) => phrase.audio.as_deref(),
        _ => None,
    }
}

fn entry_audio_mut(entry: &mut LexiconEntry) -> Option<&mut Option<String>> {
    match entry {
        LexiconEntry::Word(word) => Some(&mut word.audio),
        LexiconEntry::Phrase(phrase) => Some(&mut phrase.audio),
        _ => None,
    }
}

/// `image` элемента (есть у `word`, `phrase`, `term`).
fn entry_image(entry: &LexiconEntry) -> Option<&str> {
    match entry {
        LexiconEntry::Word(word) => word.image.as_deref(),
        LexiconEntry::Phrase(phrase) => phrase.image.as_deref(),
        LexiconEntry::Term(term) => term.image.as_deref(),
        _ => None,
    }
}

fn entry_image_mut(entry: &mut LexiconEntry) -> Option<&mut Option<String>> {
    match entry {
        LexiconEntry::Word(word) => Some(&mut word.image),
        LexiconEntry::Phrase(phrase) => Some(&mut phrase.image),
        LexiconEntry::Term(term) => Some(&mut term.image),
        _ => None,
    }
}

/// Разрешает путь медиа от `base` и добавляет его в набор.
fn add_source(base: &str, src: &str, out: &mut BTreeSet<String>) -> Result<(), BuildError> {
    let resolved = resolve_path(base, src, true)
        .ok_or_else(|| BuildError::Internal(format!("cannot resolve media path `{src}`")))?;
    out.insert(resolved);
    Ok(())
}

/// Готовое имя `media/<name>` по исходному `src`.
fn mapped_media(
    base: &str,
    src: &str,
    names: &BTreeMap<String, String>,
) -> Result<String, BuildError> {
    let resolved = resolve_path(base, src, true)
        .ok_or_else(|| BuildError::Internal(format!("cannot resolve media path `{src}`")))?;
    let name = names
        .get(&resolved)
        .ok_or_else(|| BuildError::Internal(format!("media `{resolved}` was not transcoded")))?;
    Ok(format!("media/{name}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc3339_formats_known_epoch_seconds() {
        assert_eq!(rfc3339_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339_utc(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(rfc3339_utc(1_795_000_000), "2026-11-18T11:06:40Z");
    }
}
