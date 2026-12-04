//! Запуск Python-помощника Piper и кэш озвучки (ADR-29, `docs/02_COURSE_FORMAT.md` §2.3).
//!
//! Помощник встроен в бинарь ([`HELPER_SOURCE`]) и копируется в `.mptc-cache/tts`; с ним
//! общаемся JSON-протоколом v1 через stdin/stdout, WAV — файлами. Кэш — `<sha256>.{wav,json}`:
//! тёплая сборка не требует ни Python, ни голосов.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Закреплённая версия piper-tts (совпадает с requirements.txt и PIPER_VERSION помощника).
pub(crate) const PIPER_VERSION: &str = "1.8.0";
pub(crate) const PROTOCOL: u32 = 1;
/// Пауза между предложениями одного файла, мс (02_COURSE_FORMAT §2.3).
pub(crate) const SENTENCE_SILENCE_MS: u32 = 400;
/// Исходник помощника, встроенный в бинарь.
pub(crate) const HELPER_SOURCE: &str = include_str!("../../../../tools/mptc-tts/mptc_tts.py");
/// voices.lock, встроенный в бинарь.
pub(crate) const VOICES_LOCK: &str = include_str!("../../../../tools/mptc-tts/voices.lock");

/// Размер порции чтения файла при хешировании.
const HASH_CHUNK: usize = 64 * 1024;
/// Префикс ключа кэша: меняется вместе с протоколом помощника.
const KEY_PREFIX: &str = "mptc-tts/1";

/// Пути к Python и каталогу голосов Piper.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TtsEnv {
    pub(crate) python: PathBuf,
    pub(crate) voices_dir: PathBuf,
}

impl TtsEnv {
    /// `MPTC_PYTHON` (если задан и не пуст) иначе `python3`, затем `python` из PATH (на Windows
    /// ещё `.exe`); найден, если `<bin> --version` запускается и завершается с 0. Каталог
    /// голосов — `MPTC_TTS_VOICES` (обязателен, должен быть каталогом).
    pub(crate) fn locate() -> Result<TtsEnv, TtsError> {
        let python = locate_python()?;
        let voices = std::env::var_os("MPTC_TTS_VOICES")
            .filter(|value| !value.is_empty())
            .ok_or(TtsError::VoicesDirNotSet)?;
        let voices_dir = PathBuf::from(voices);
        if !voices_dir.is_dir() {
            return Err(TtsError::VoicesDirNotSet);
        }
        Ok(TtsEnv { python, voices_dir })
    }
}

/// Кандидаты имени Python в `PATH`.
fn python_names() -> &'static [&'static str] {
    if cfg!(windows) {
        &["python3", "python3.exe", "python", "python.exe"]
    } else {
        &["python3", "python"]
    }
}

/// Ищет Python: переменная окружения важнее `PATH`.
fn locate_python() -> Result<PathBuf, TtsError> {
    let candidates: Vec<PathBuf> = match std::env::var_os("MPTC_PYTHON") {
        Some(value) if !value.is_empty() => vec![PathBuf::from(value)],
        _ => python_names().iter().map(PathBuf::from).collect(),
    };
    for candidate in candidates {
        if python_is_available(&candidate) {
            return Ok(candidate);
        }
    }
    Err(TtsError::PythonNotFound)
}

/// Проверка `<bin> --version`: запускается и завершается с кодом 0.
fn python_is_available(bin: &Path) -> bool {
    let mut command = Command::new(bin);
    command
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    run_output(&mut command).is_ok_and(|output| output.status.success())
}

/// `Command::output` с повтором при `ETXTBSY`: только что записанный скрипт-заглушка в тестах
/// может быть ещё открыт на запись в дочернем процессе (см. `media.rs`).
fn run_output(command: &mut Command) -> io::Result<std::process::Output> {
    let mut attempt = 0;
    loop {
        match command.output() {
            Err(err) if err.kind() == io::ErrorKind::ExecutableFileBusy && attempt < 20 => {
                attempt += 1;
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            other => return other,
        }
    }
}

/// `Command::spawn` с повтором при `ETXTBSY`.
fn run_spawn(command: &mut Command) -> io::Result<Child> {
    let mut attempt = 0;
    loop {
        match command.spawn() {
            Err(err) if err.kind() == io::ErrorKind::ExecutableFileBusy && attempt < 20 => {
                attempt += 1;
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            other => return other,
        }
    }
}

/// Одно предложение задания: текст и слова-токены для отдельной фонемизации.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub(crate) struct SentenceText {
    pub(crate) text: String,
    pub(crate) words: Vec<String>,
}

/// Одно аудио: предложения подряд с паузой.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub(crate) struct Utterance {
    pub(crate) sentences: Vec<SentenceText>,
}

/// Выравнивание одного предложения в файле.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct SentenceAlignment {
    pub(crate) start: u64,
    pub(crate) samples: u64,
    pub(crate) phonemes: Vec<(String, u32)>,
    pub(crate) words: Vec<Vec<String>>,
}

/// Результат озвучки одной фразы.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Synthesized {
    /// `<cache>/<key>.wav`.
    pub(crate) wav: PathBuf,
    pub(crate) sample_rate: u32,
    pub(crate) samples: u64,
    pub(crate) sentences: Vec<SentenceAlignment>,
    pub(crate) cached: bool,
}

/// Закреплённый в `voices.lock` голос: SHA-256 файлов `.onnx` и `.onnx.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct VoicePin {
    onnx: String,
    config: String,
}

/// Кэш озвучки `.mptc-cache/tts`.
pub(crate) struct TtsCache {
    dir: PathBuf,
    env: Option<TtsEnv>,
    lock: HashMap<String, VoicePin>,
    /// Голоса, чьи файлы уже сверены с замком в этом кэше.
    verified: HashSet<String>,
    /// Счётчик запусков — для уникального `run-<pid>-<n>`.
    runs: u64,
}

impl TtsCache {
    /// `dir` — `<course>/.mptc-cache/tts`. `env` — `None`: [`TtsEnv::locate`] лениво, при
    /// первом промахе.
    pub(crate) fn new(dir: PathBuf, env: Option<TtsEnv>) -> Self {
        Self {
            dir,
            env,
            lock: parse_lock(VOICES_LOCK),
            verified: HashSet::new(),
            runs: 0,
        }
    }

    /// Подменить замок голосов (только тесты: настоящие хеши недоступны без голосов).
    #[cfg(test)]
    pub(crate) fn with_lock(mut self, lock: &str) -> Self {
        self.lock = parse_lock(lock);
        self
    }

    /// Озвучить фразы одним голосом; результат — в порядке `utterances`.
    pub(crate) fn synthesize(
        &mut self,
        voice: &str,
        rate_percent: u16,
        utterances: &[Utterance],
    ) -> Result<Vec<Synthesized>, TtsError> {
        let pin = self
            .lock
            .get(voice)
            .cloned()
            .ok_or_else(|| TtsError::VoiceNotPinned {
                voice: voice.to_owned(),
            })?;
        // 0 — «как задано по умолчанию», без деления на ноль.
        let rate = if rate_percent == 0 { 100 } else { rate_percent };
        let helper_hash = hex(&Sha256::digest(HELPER_SOURCE.as_bytes()));
        let keys = utterances
            .iter()
            .map(|utterance| cache_key(&helper_hash, voice, &pin, rate, utterance))
            .collect::<Result<Vec<_>, _>>()?;

        let mut results: Vec<Option<Synthesized>> = vec![None; utterances.len()];
        let mut misses = Vec::new();
        for (index, utterance) in utterances.iter().enumerate() {
            match read_hit(&self.dir, &keys[index], utterance.sentences.len()) {
                Some(entry) => results[index] = Some(entry),
                None => misses.push(index),
            }
        }
        if misses.is_empty() {
            return collect_results(results);
        }

        let env = self.ensure_env()?;
        self.verify_voice(&env, voice, &pin)?;
        let fresh = self.run_helper(&env, voice, rate, &keys, &misses, utterances)?;
        for (slot, entry) in misses.iter().zip(fresh) {
            results[*slot] = Some(entry);
        }
        collect_results(results)
    }

    /// `TtsEnv` из `locate()`; повторно не ищет.
    fn ensure_env(&mut self) -> Result<TtsEnv, TtsError> {
        if let Some(env) = &self.env {
            return Ok(env.clone());
        }
        let env = TtsEnv::locate()?;
        self.env = Some(env.clone());
        Ok(env)
    }

    /// Файлы голоса есть и совпадают с замком; каждый голос хешируется не больше раза.
    fn verify_voice(&mut self, env: &TtsEnv, voice: &str, pin: &VoicePin) -> Result<(), TtsError> {
        let onnx = env.voices_dir.join(format!("{voice}.onnx"));
        let config = env.voices_dir.join(format!("{voice}.onnx.json"));
        let files = [(&onnx, &pin.onnx), (&config, &pin.config)];
        for (path, _) in files {
            if !path.is_file() {
                return Err(TtsError::VoiceMissing { path: path.clone() });
            }
        }
        if self.verified.contains(voice) {
            return Ok(());
        }
        for (path, expected) in files {
            if hash_file(path)? != *expected {
                return Err(TtsError::VoiceHashMismatch { path: path.clone() });
            }
        }
        self.verified.insert(voice.to_owned());
        Ok(())
    }

    /// Один запуск помощника на все промахи; результат — в порядке `misses`.
    fn run_helper(
        &mut self,
        env: &TtsEnv,
        voice: &str,
        rate: u16,
        keys: &[String],
        misses: &[usize],
        utterances: &[Utterance],
    ) -> Result<Vec<Synthesized>, TtsError> {
        fs::create_dir_all(&self.dir).map_err(|source| TtsError::Io {
            path: self.dir.clone(),
            source,
        })?;
        let helper = write_helper(&self.dir)?;
        let out_dir = self
            .dir
            .join(format!("run-{}-{}", std::process::id(), self.runs));
        self.runs += 1;
        fs::create_dir(&out_dir).map_err(|source| TtsError::Io {
            path: out_dir.clone(),
            source,
        })?;

        let request = Request {
            protocol: PROTOCOL,
            length_scale: 100.0 / f64::from(rate),
            sentence_silence_ms: SENTENCE_SILENCE_MS,
            jobs: misses
                .iter()
                .map(|&index| RequestJob {
                    sentences: utterances[index]
                        .sentences
                        .iter()
                        .map(|sentence| RequestSentence {
                            text: &sentence.text,
                            words: &sentence.words,
                        })
                        .collect(),
                })
                .collect(),
        };
        let body = serde_json::to_vec(&request).map_err(|err| TtsError::BadResponse {
            reason: err.to_string(),
        })?;

        let onnx = env.voices_dir.join(format!("{voice}.onnx"));
        let mut command = Command::new(&env.python);
        command
            .arg("-I")
            .arg(&helper)
            .arg("--model")
            .arg(&onnx)
            .arg("--out-dir")
            .arg(&out_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let outcome = (|| {
            let (status, stdout, stderr) = run_child(&mut command, &body, &env.python)?;
            if !status.success() {
                return Err(TtsError::Helper {
                    status: status.code(),
                    stderr: stderr_tail(&stderr),
                });
            }
            let response: Response =
                serde_json::from_slice(&stdout).map_err(|err| TtsError::BadResponse {
                    reason: err.to_string(),
                })?;
            self.consume_response(response, &out_dir, keys, misses, utterances)
        })();
        // Каталог запуска не нужен ни при успехе (WAV уже переименованы), ни при ошибке.
        let _ = fs::remove_dir_all(&out_dir);
        outcome
    }

    /// Проверить ответ помощника и перенести WAV в кэш.
    fn consume_response(
        &self,
        response: Response,
        out_dir: &Path,
        keys: &[String],
        misses: &[usize],
        utterances: &[Utterance],
    ) -> Result<Vec<Synthesized>, TtsError> {
        if response.protocol != PROTOCOL {
            return Err(bad_response(format!(
                "protocol {} != {PROTOCOL}",
                response.protocol
            )));
        }
        if response.piper_version != PIPER_VERSION {
            return Err(bad_response(format!(
                "piper_version '{}' != '{PIPER_VERSION}'",
                response.piper_version
            )));
        }
        if response.jobs.len() != misses.len() {
            return Err(bad_response(format!(
                "{} jobs for {} utterances",
                response.jobs.len(),
                misses.len()
            )));
        }

        let mut outputs = Vec::with_capacity(misses.len());
        for (job_index, (job, &utterance_index)) in response.jobs.iter().zip(misses).enumerate() {
            let utterance = &utterances[utterance_index];
            if job.sentences.len() != utterance.sentences.len() {
                return Err(bad_response(format!(
                    "job {job_index}: {} sentences for {}",
                    job.sentences.len(),
                    utterance.sentences.len()
                )));
            }
            for (position, sentence) in job.sentences.iter().enumerate() {
                let sum: u64 = sentence
                    .phonemes
                    .iter()
                    .map(|(_, count)| u64::from(*count))
                    .sum();
                if sum != sentence.samples {
                    return Err(bad_response(format!(
                        "job {job_index}, sentence {position}: phonemes sum {sum} != samples {}",
                        sentence.samples
                    )));
                }
                let words = utterance.sentences[position].words.len();
                if sentence.words.len() != words {
                    return Err(bad_response(format!(
                        "job {job_index}, sentence {position}: {} words for {words}",
                        sentence.words.len()
                    )));
                }
            }
            let wav = out_dir.join(format!("{job_index}.wav"));
            if !wav.is_file() {
                return Err(bad_response(format!(
                    "job {job_index}: {} is missing",
                    wav.display()
                )));
            }

            let sentences: Vec<SentenceAlignment> = job
                .sentences
                .iter()
                .map(|sentence| SentenceAlignment {
                    start: sentence.start,
                    samples: sentence.samples,
                    phonemes: sentence.phonemes.clone(),
                    words: sentence.words.clone(),
                })
                .collect();
            let entry = CacheEntry {
                sample_rate: response.sample_rate,
                samples: job.samples,
                sentences,
            };
            let target = self.dir.join(format!("{}.wav", keys[utterance_index]));
            replace_file(&wav, &target)?;
            write_json(&self.dir, &keys[utterance_index], &entry)?;
            outputs.push(Synthesized {
                wav: target,
                sample_rate: entry.sample_rate,
                samples: entry.samples,
                sentences: entry.sentences,
                cached: false,
            });
        }
        Ok(outputs)
    }
}

/// Развернуть `Option`-слоты в результат; заполнены все — иначе внутренняя ошибка.
fn collect_results(results: Vec<Option<Synthesized>>) -> Result<Vec<Synthesized>, TtsError> {
    results
        .into_iter()
        .map(|item| item.ok_or_else(|| bad_response("missing utterance result".to_owned())))
        .collect()
}

/// Короткая ошибка «плохой ответ помощника».
fn bad_response(reason: String) -> TtsError {
    TtsError::BadResponse { reason }
}

/// Ошибка озвучки.
#[derive(Debug)]
pub(crate) enum TtsError {
    PythonNotFound,
    VoicesDirNotSet,
    /// Голоса нет в `voices.lock`.
    VoiceNotPinned {
        voice: String,
    },
    /// Нет `.onnx` или `.onnx.json`.
    VoiceMissing {
        path: PathBuf,
    },
    /// Файл голоса не совпал с замком.
    VoiceHashMismatch {
        path: PathBuf,
    },
    Io {
        path: PathBuf,
        source: io::Error,
    },
    /// Код ≠ 0; stderr — последние 20 строк.
    Helper {
        status: Option<i32>,
        stderr: String,
    },
    BadResponse {
        reason: String,
    },
}

impl fmt::Display for TtsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PythonNotFound => {
                write!(f, "python not found: install Python 3 or set MPTC_PYTHON")
            }
            Self::VoicesDirNotSet => write!(
                f,
                "MPTC_TTS_VOICES is not set: point it to the directory with Piper voices \
                 (tools/mptc-tts/README.md)"
            ),
            Self::VoiceNotPinned { voice } => {
                write!(f, "voice '{voice}' is not in tools/mptc-tts/voices.lock")
            }
            Self::VoiceMissing { path } => write!(
                f,
                "{}: voice file not found, run tools/mptc-tts/fetch_voices.py",
                path.display()
            ),
            Self::VoiceHashMismatch { path } => {
                write!(f, "{}: SHA-256 does not match voices.lock", path.display())
            }
            Self::Io { path, source } => write!(f, "{}: {source}", path.display()),
            Self::Helper { status, stderr } => {
                let code = match status {
                    Some(code) => code.to_string(),
                    None => "signal".to_owned(),
                };
                write!(f, "piper helper failed (exit {code}):\n{stderr}")
            }
            Self::BadResponse { reason } => {
                write!(f, "piper helper: bad response: {reason}")
            }
        }
    }
}

impl std::error::Error for TtsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// Запрос помощнику (протокол v1).
#[derive(Serialize)]
struct Request<'a> {
    protocol: u32,
    length_scale: f64,
    sentence_silence_ms: u32,
    jobs: Vec<RequestJob<'a>>,
}

#[derive(Serialize)]
struct RequestJob<'a> {
    sentences: Vec<RequestSentence<'a>>,
}

#[derive(Serialize)]
struct RequestSentence<'a> {
    text: &'a str,
    words: &'a [String],
}

/// Ответ помощника; лишние поля — ошибка протокола.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Response {
    protocol: u32,
    piper_version: String,
    #[allow(dead_code)]
    onnxruntime_version: String,
    sample_rate: u32,
    jobs: Vec<ResponseJob>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ResponseJob {
    samples: u64,
    sentences: Vec<ResponseSentence>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ResponseSentence {
    start: u64,
    samples: u64,
    phonemes: Vec<(String, u32)>,
    words: Vec<Vec<String>>,
}

/// Запись кэша рядом с WAV.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CacheEntry {
    sample_rate: u32,
    samples: u64,
    sentences: Vec<SentenceAlignment>,
}

/// Замок голосов: строки `<id> <onnx-sha256> <config-sha256> <base-url>`.
fn parse_lock(lock: &str) -> HashMap<String, VoicePin> {
    lock.lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                return None;
            }
            let mut fields = line.split_whitespace();
            let voice = fields.next()?.to_owned();
            let onnx = fields.next()?.to_owned();
            let config = fields.next()?.to_owned();
            // Четвёртое поле — base URL (Rust его не использует, качает fetch_voices.py).
            fields.next()?;
            if fields.next().is_some() {
                return None;
            }
            Some((voice, VoicePin { onnx, config }))
        })
        .collect()
}

/// Ключ кэша: поля через `\0` — префикс, хеш помощника, версия piper, голос, хеш голоса,
/// темп, пауза, JSON фразы.
fn cache_key(
    helper_hash: &str,
    voice: &str,
    pin: &VoicePin,
    rate: u16,
    utterance: &Utterance,
) -> Result<String, TtsError> {
    let json = serde_json::to_string(utterance).map_err(|err| TtsError::BadResponse {
        reason: err.to_string(),
    })?;
    let rate_text = rate.to_string();
    let silence_text = SENTENCE_SILENCE_MS.to_string();
    let fields = [
        KEY_PREFIX,
        helper_hash,
        PIPER_VERSION,
        voice,
        pin.onnx.as_str(),
        rate_text.as_str(),
        silence_text.as_str(),
        json.as_str(),
    ];
    let mut hasher = Sha256::new();
    for (index, field) in fields.iter().enumerate() {
        if index > 0 {
            hasher.update([0u8]);
        }
        hasher.update(field.as_bytes());
    }
    Ok(hex(&hasher.finalize()))
}

/// Попадание в кэш: оба файла есть, json разобран, число предложений совпало.
fn read_hit(dir: &Path, key: &str, sentence_count: usize) -> Option<Synthesized> {
    let wav = dir.join(format!("{key}.wav"));
    if !wav.is_file() {
        return None;
    }
    let bytes = fs::read(dir.join(format!("{key}.json"))).ok()?;
    let entry: CacheEntry = serde_json::from_slice(&bytes).ok()?;
    if entry.sentences.len() != sentence_count {
        return None;
    }
    Some(Synthesized {
        wav,
        sample_rate: entry.sample_rate,
        samples: entry.samples,
        sentences: entry.sentences,
        cached: true,
    })
}

/// Записать json кэша: tmp + rename, никогда не оставляя json без WAV.
fn write_json(dir: &Path, key: &str, entry: &CacheEntry) -> Result<(), TtsError> {
    let path = dir.join(format!("{key}.json"));
    let tmp = dir.join(format!("{key}.json.tmp"));
    let bytes = serde_json::to_vec(entry).map_err(|err| TtsError::Io {
        path: tmp.clone(),
        source: io::Error::other(err.to_string()),
    })?;
    fs::write(&tmp, bytes).map_err(|source| TtsError::Io {
        path: tmp.clone(),
        source,
    })?;
    replace_file(&tmp, &path)
}

/// Скопировать исходник помощника в кэш (один раз на версию).
fn write_helper(dir: &Path) -> Result<PathBuf, TtsError> {
    let hash = hex(&Sha256::digest(HELPER_SOURCE.as_bytes()));
    let name = format!("mptc_tts-{}.py", &hash[..16]);
    let path = dir.join(&name);
    if path.is_file() {
        return Ok(path);
    }
    let tmp = dir.join(format!("{name}.tmp"));
    fs::write(&tmp, HELPER_SOURCE).map_err(|source| TtsError::Io {
        path: tmp.clone(),
        source,
    })?;
    replace_file(&tmp, &path)?;
    Ok(path)
}

/// Запустить помощник: записать запрос в stdin, прочитать stdout и stderr без дедлока.
fn run_child(
    command: &mut Command,
    request: &[u8],
    python: &Path,
) -> Result<(ExitStatus, Vec<u8>, Vec<u8>), TtsError> {
    let mut child = run_spawn(command).map_err(|source| TtsError::Io {
        path: python.to_path_buf(),
        source,
    })?;
    {
        let mut stdin = child.stdin.take().ok_or_else(|| TtsError::Io {
            path: python.to_path_buf(),
            source: io::Error::new(io::ErrorKind::BrokenPipe, "no child stdin"),
        })?;
        // Помощник может выйти до чтения (неверная версия piper): EPIPE не наша ошибка —
        // код выхода и stderr всё равно ниже.
        if let Err(source) = stdin.write_all(request)
            && source.kind() != io::ErrorKind::BrokenPipe
        {
            return Err(TtsError::Io {
                path: python.to_path_buf(),
                source,
            });
        }
        // `stdin` закрывается здесь: помощник читает запрос до EOF.
    }
    let stderr = child.stderr.take().map(|mut pipe| {
        std::thread::spawn(move || {
            let mut buffer = Vec::new();
            let _ = pipe.read_to_end(&mut buffer);
            buffer
        })
    });
    let mut stdout = Vec::new();
    if let Some(mut pipe) = child.stdout.take() {
        pipe.read_to_end(&mut stdout)
            .map_err(|source| TtsError::Io {
                path: python.to_path_buf(),
                source,
            })?;
    }
    let status = child.wait().map_err(|source| TtsError::Io {
        path: python.to_path_buf(),
        source,
    })?;
    let stderr = match stderr {
        Some(handle) => handle.join().unwrap_or_default(),
        None => Vec::new(),
    };
    Ok((status, stdout, stderr))
}

/// Последние 20 строк stderr, без хвостовых пробелов.
fn stderr_tail(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(20);
    lines[start..].join("\n").trim().to_owned()
}

/// Хеш файла: потоковое содержимое порциями по 64 KiB.
fn hash_file(path: &Path) -> Result<String, TtsError> {
    let mut hasher = Sha256::new();
    let mut file = File::open(path).map_err(|source| TtsError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let mut buffer = [0u8; HASH_CHUNK];
    loop {
        match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => hasher.update(&buffer[..read]),
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(source) => {
                return Err(TtsError::Io {
                    path: path.to_path_buf(),
                    source,
                });
            }
        }
    }
    Ok(hex(&hasher.finalize()))
}

/// Нижний hex без `hex`-крейта.
fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(char::from(DIGITS[usize::from(byte >> 4)]));
        out.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
    out
}

/// Атомарная замена `to` файлом `from` (на Windows `rename` не перезаписывает цель).
fn replace_file(from: &Path, to: &Path) -> Result<(), TtsError> {
    match fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists || to.exists() => {
            fs::remove_file(to).map_err(|source| TtsError::Io {
                path: to.to_path_buf(),
                source,
            })?;
            fs::rename(from, to).map_err(|source| TtsError::Io {
                path: to.to_path_buf(),
                source,
            })
        }
        Err(source) => Err(TtsError::Io {
            path: to.to_path_buf(),
            source,
        }),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use std::collections::BTreeSet;

    use mpt_core::model::TTS_VOICES;
    use serde_json::{Value, json};

    use super::*;

    /// Голос, для которого тесты создают файлы-заглушки.
    const VOICE: &str = "ru_RU-dmitri-medium";
    /// Второй голос — для проверки смены ключа.
    const OTHER: &str = "en_GB-alba-medium";

    /// Временный каталог теста; удаляется вызывающим.
    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mptc-tts-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[cfg(unix)]
    fn write_executable(path: &Path, body: &str) {
        use std::os::unix::fs::PermissionsExt as _;

        fs::write(path, body).expect("write script");
        let mut permissions = fs::metadata(path).expect("script metadata").permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(path, permissions).expect("chmod script");
    }

    /// Фейковый python: журнал вызовов, сохранённый stdin, WAV-заглушки и готовый ответ.
    #[cfg(unix)]
    fn fake_python(
        dir: &Path,
        log: &Path,
        last_request: &Path,
        response: &Path,
        wav_count: usize,
        exit_code: i32,
        stderr: &str,
    ) -> PathBuf {
        let path = dir.join("fake-python.sh");
        let mut body = format!(
            "#!/bin/sh\n\
             printf 'run\\n' >> '{log}'\n\
             cat > '{last}'\n\
             out=\nprev=\n\
             for arg in \"$@\"; do\n\
             \x20 if [ \"$prev\" = \"--out-dir\" ]; then out=\"$arg\"; fi\n\
             \x20 prev=\"$arg\"\n\
             done\n",
            log = log.display(),
            last = last_request.display()
        );
        if exit_code != 0 {
            body.push_str(&format!(
                "printf '%s\\n' '{stderr}' >&2\nexit {exit_code}\n"
            ));
            write_executable(&path, &body);
            return path;
        }
        for index in 0..wav_count {
            body.push_str(&format!(
                "printf 'fake-wav-{index}' > \"$out/{index}.wav\"\n"
            ));
        }
        body.push_str(&format!(
            "cat '{response}'\n",
            response = response.display()
        ));
        write_executable(&path, &body);
        path
    }

    fn log_lines(path: &Path) -> Vec<String> {
        fs::read_to_string(path)
            .map(|text| text.lines().map(str::to_owned).collect())
            .unwrap_or_default()
    }

    fn sha_hex(bytes: &[u8]) -> String {
        hex(&Sha256::digest(bytes))
    }

    /// Файлы голоса-заглушки.
    fn write_voice(dir: &Path, voice: &str) -> (PathBuf, PathBuf) {
        fs::create_dir_all(dir).expect("create voices dir");
        let onnx = dir.join(format!("{voice}.onnx"));
        let config = dir.join(format!("{voice}.onnx.json"));
        fs::write(&onnx, b"onnx-bytes").expect("write onnx");
        fs::write(&config, b"config-bytes").expect("write config");
        (onnx, config)
    }

    fn write_voices(dir: &Path) -> (PathBuf, PathBuf) {
        write_voice(dir, VOICE)
    }

    /// Строка замка для голоса с указанными байтами файлов.
    fn lock_for(voice: &str, onnx: &[u8], config: &[u8]) -> String {
        format!(
            "{voice} {} {} https://example.test/\n",
            sha_hex(onnx),
            sha_hex(config)
        )
    }

    /// Замок по файлам-заглушкам в каталоге.
    fn lock_from_dir(voice: &str, dir: &Path) -> String {
        let onnx = fs::read(dir.join(format!("{voice}.onnx"))).expect("read onnx");
        let config = fs::read(dir.join(format!("{voice}.onnx.json"))).expect("read config");
        lock_for(voice, &onnx, &config)
    }

    fn env(python: PathBuf, voices_dir: PathBuf) -> TtsEnv {
        TtsEnv { python, voices_dir }
    }

    fn utterance(sentences: &[(&str, &[&str])]) -> Utterance {
        Utterance {
            sentences: sentences
                .iter()
                .map(|(text, words)| SentenceText {
                    text: (*text).to_owned(),
                    words: words.iter().map(|word| (*word).to_owned()).collect(),
                })
                .collect(),
        }
    }

    /// Предложение ответа: одна фонема `"a"` на все сэмплы.
    fn resp_sentence(start: u64, samples: u64, words: usize) -> Value {
        json!({
            "start": start,
            "samples": samples,
            "phonemes": [["a", samples]],
            "words": vec![vec!["a"]; words],
        })
    }

    fn response_with(protocol: u32, piper: &str, jobs: &[Vec<Value>]) -> String {
        let jobs: Vec<Value> = jobs
            .iter()
            .map(|sentences| {
                let samples: u64 = sentences
                    .iter()
                    .map(|sentence| sentence["samples"].as_u64().unwrap_or(0))
                    .sum();
                json!({ "samples": samples, "sentences": sentences })
            })
            .collect();
        json!({
            "protocol": protocol,
            "piper_version": piper,
            "onnxruntime_version": "1.32.0",
            "sample_rate": 22050,
            "jobs": jobs,
        })
        .to_string()
    }

    fn response(jobs: &[Vec<Value>]) -> String {
        response_with(PROTOCOL, PIPER_VERSION, jobs)
    }

    /// Готовый к промаху кэш: фейковый python, голос-заглушка, замок по его файлам.
    #[cfg(unix)]
    struct Fixture {
        dir: PathBuf,
        cache_dir: PathBuf,
        log: PathBuf,
        last_request: PathBuf,
        response_path: PathBuf,
        lock: String,
        python: PathBuf,
        voices: PathBuf,
    }

    #[cfg(unix)]
    fn fixture(name: &str, response_text: &str) -> Fixture {
        fixture_with_wavs(name, response_text, 1)
    }

    #[cfg(unix)]
    fn fixture_with_wavs(name: &str, response_text: &str, wav_count: usize) -> Fixture {
        let dir = temp_dir(name);
        let cache_dir = dir.join("cache");
        let log = dir.join("calls.log");
        let last_request = dir.join("last-request.json");
        let response_path = dir.join("response.json");
        let voices = dir.join("voices");
        fs::write(&response_path, response_text).expect("write response");
        let (onnx, config) = write_voices(&voices);
        let lock = lock_for(
            VOICE,
            &fs::read(&onnx).expect("read onnx"),
            &fs::read(&config).expect("read config"),
        );
        let python = fake_python(&dir, &log, &last_request, &response_path, wav_count, 0, "");
        Fixture {
            dir,
            cache_dir,
            log,
            last_request,
            response_path,
            lock,
            python,
            voices,
        }
    }

    #[cfg(unix)]
    impl Fixture {
        fn cache(&self) -> TtsCache {
            TtsCache::new(
                self.cache_dir.clone(),
                Some(env(self.python.clone(), self.voices.clone())),
            )
            .with_lock(&self.lock)
        }

        fn request(&self) -> Value {
            serde_json::from_slice(&fs::read(&self.last_request).expect("read request"))
                .expect("valid request json")
        }
    }

    #[cfg(unix)]
    #[test]
    fn miss_runs_helper_once_and_writes_cache() {
        let fixture = fixture("miss", &response(&[vec![resp_sentence(0, 100, 3)]]));
        let text = utterance(&[("Hello brave world", &["Hello", "brave", "world"])]);
        let out = fixture
            .cache()
            .synthesize(VOICE, 90, std::slice::from_ref(&text))
            .expect("synthesize");

        assert_eq!(out.len(), 1);
        assert!(!out[0].cached);
        assert_eq!(out[0].samples, 100);
        assert_eq!(out[0].sample_rate, 22050);
        assert_eq!(fs::read(&out[0].wav).expect("read wav"), b"fake-wav-0");
        let json = out[0].wav.with_extension("json");
        assert!(json.is_file(), "cache json: {}", json.display());
        assert_eq!(log_lines(&fixture.log), ["run"]);

        let request = fixture.request();
        assert_eq!(request["protocol"], 1);
        assert_eq!(
            request["length_scale"].as_f64(),
            Some(100.0 / f64::from(90u16))
        );
        assert_eq!(request["sentence_silence_ms"], 400);
        let sentences = request["jobs"][0]["sentences"]
            .as_array()
            .expect("sentences array");
        assert_eq!(sentences.len(), 1);
        assert_eq!(sentences[0]["text"], "Hello brave world");
        assert_eq!(sentences[0]["words"], json!(["Hello", "brave", "world"]));
        assert_eq!(request["jobs"].as_array().expect("jobs").len(), 1);

        let _ = fs::remove_dir_all(&fixture.dir);
    }

    #[cfg(unix)]
    #[test]
    fn cached_second_run_needs_neither_python_nor_voices() {
        let fixture = fixture("cached", &response(&[vec![resp_sentence(0, 100, 2)]]));
        let text = utterance(&[("Hello world", &["Hello", "world"])]);
        fixture
            .cache()
            .synthesize(VOICE, 100, std::slice::from_ref(&text))
            .expect("first synthesize");
        let log_before = log_lines(&fixture.log);

        // Полностью тёплый кэш: ни Python, ни голосов.
        fs::remove_dir_all(&fixture.voices).expect("remove voices");
        let mut cache = TtsCache::new(
            fixture.cache_dir.clone(),
            Some(env(fixture.dir.join("no-python"), fixture.voices.clone())),
        )
        .with_lock(&fixture.lock);
        let out = cache
            .synthesize(VOICE, 100, std::slice::from_ref(&text))
            .expect("second synthesize");

        assert!(out[0].cached);
        assert_eq!(log_lines(&fixture.log), log_before, "helper must not run");
        assert_eq!(log_lines(&fixture.log), ["run"]);

        let _ = fs::remove_dir_all(&fixture.dir);
    }

    #[cfg(unix)]
    #[test]
    fn cache_key_changes_with_text_voice_and_rate() {
        let fixture = fixture("changed", &response(&[vec![resp_sentence(0, 100, 2)]]));
        let first_text = utterance(&[("Hello world", &["Hello", "world"])]);
        let other_text = utterance(&[("Goodbye world", &["Goodbye", "world"])]);
        let mut cache = fixture.cache();

        let first = cache
            .synthesize(VOICE, 100, std::slice::from_ref(&first_text))
            .expect("first");
        let second = cache
            .synthesize(VOICE, 100, std::slice::from_ref(&first_text))
            .expect("same");
        let changed_text = cache
            .synthesize(VOICE, 100, std::slice::from_ref(&other_text))
            .expect("changed text");
        let changed_rate = cache
            .synthesize(VOICE, 90, std::slice::from_ref(&first_text))
            .expect("changed rate");

        // Второй голос: свои файлы-заглушки и строка замка.
        let other_dir = fixture.dir.join("other-voices");
        let (onnx, config) = write_voice(&other_dir, OTHER);
        let other_lock = lock_for(
            OTHER,
            &fs::read(&onnx).expect("read onnx"),
            &fs::read(&config).expect("read config"),
        );
        let mut other_cache = TtsCache::new(
            fixture.cache_dir.clone(),
            Some(env(fixture.python.clone(), other_dir)),
        )
        .with_lock(&other_lock);
        let changed_voice = other_cache
            .synthesize(OTHER, 100, std::slice::from_ref(&first_text))
            .expect("changed voice");

        assert!(!first[0].cached);
        assert!(second[0].cached);
        assert!(!changed_text[0].cached);
        assert!(!changed_rate[0].cached);
        assert!(!changed_voice[0].cached);
        assert_ne!(first[0].wav, changed_text[0].wav);
        assert_ne!(first[0].wav, changed_rate[0].wav);
        assert_ne!(first[0].wav, changed_voice[0].wav);
        assert_eq!(log_lines(&fixture.log).len(), 4);

        let _ = fs::remove_dir_all(&fixture.dir);
    }

    #[cfg(unix)]
    #[test]
    fn one_cached_utterance_sends_one_job_in_input_order() {
        let fixture = fixture("partial", &response(&[vec![resp_sentence(0, 100, 2)]]));
        let cached = utterance(&[("Hello world", &["Hello", "world"])]);
        let first = fixture
            .cache()
            .synthesize(VOICE, 100, std::slice::from_ref(&cached))
            .expect("warm one utterance");
        let log_before = log_lines(&fixture.log);

        fs::write(
            &fixture.response_path,
            response(&[vec![resp_sentence(0, 50, 3)]]),
        )
        .expect("rewrite response");
        let fresh = utterance(&[("Goodbye brave world", &["Goodbye", "brave", "world"])]);
        let out = fixture
            .cache()
            .synthesize(VOICE, 100, &[fresh.clone(), cached])
            .expect("partial synthesize");

        assert_eq!(out.len(), 2);
        assert!(!out[0].cached, "fresh stays first");
        assert!(out[1].cached, "cached stays second");
        assert_eq!(out[1].wav, first[0].wav);
        assert_eq!(
            log_lines(&fixture.log),
            [log_before, vec!["run".to_owned()]].concat()
        );

        let request = fixture.request();
        let jobs = request["jobs"].as_array().expect("jobs");
        assert_eq!(jobs.len(), 1, "only misses go to the helper");
        assert_eq!(jobs[0]["sentences"][0]["text"], "Goodbye brave world");

        let _ = fs::remove_dir_all(&fixture.dir);
    }

    #[cfg(unix)]
    #[test]
    fn helper_failure_reports_stderr_and_leaves_no_json() {
        let dir = temp_dir("helper-fail");
        let cache_dir = dir.join("cache");
        let log = dir.join("calls.log");
        let last_request = dir.join("last-request.json");
        let response_path = dir.join("response.json");
        fs::write(&response_path, "{}").expect("write response");
        let voices = dir.join("voices");
        let (onnx, config) = write_voices(&voices);
        let lock = lock_for(
            VOICE,
            &fs::read(&onnx).expect("read onnx"),
            &fs::read(&config).expect("read config"),
        );
        let python = fake_python(
            &dir,
            &log,
            &last_request,
            &response_path,
            0,
            3,
            "mptc-tts: piper-tts 1.9.0 installed, 1.8.0 required",
        );

        let mut cache =
            TtsCache::new(cache_dir.clone(), Some(env(python, voices))).with_lock(&lock);
        let text = utterance(&[("Hello world", &["Hello", "world"])]);
        let err = cache
            .synthesize(VOICE, 100, std::slice::from_ref(&text))
            .unwrap_err();
        let message = err.to_string();

        assert!(
            matches!(
                &err,
                TtsError::Helper {
                    status: Some(3),
                    ..
                }
            ),
            "{message}"
        );
        assert!(
            message.contains("piper-tts 1.9.0 installed, 1.8.0 required"),
            "{message}"
        );
        assert!(
            message.starts_with("piper helper failed (exit 3):\n"),
            "{message}"
        );

        for entry in fs::read_dir(&cache_dir).expect("read cache dir") {
            let name = entry.expect("entry").file_name();
            let name = name.to_string_lossy();
            assert!(!name.ends_with(".json"), "unexpected json: {name}");
            assert!(!name.starts_with("run-"), "out-dir not removed: {name}");
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn bad_helper_response_is_rejected() {
        // Пять случаев: протокол, версия, число предложений, сумма фонем, нет WAV.
        let cases: Vec<(&str, String, usize)> = vec![
            (
                "protocol",
                response_with(2, PIPER_VERSION, &[vec![resp_sentence(0, 100, 2)]]),
                1,
            ),
            (
                "piper-version",
                response_with(PROTOCOL, "1.9.0", &[vec![resp_sentence(0, 100, 2)]]),
                1,
            ),
            (
                "sentence-count",
                response(&[vec![resp_sentence(0, 100, 2), resp_sentence(100, 100, 2)]]),
                1,
            ),
            (
                "phoneme-sum",
                response(&[vec![json!({
                    "start": 0,
                    "samples": 10,
                    "phonemes": [["a", 5]],
                    "words": vec![vec!["a"]; 2],
                })]]),
                1,
            ),
            (
                "missing-wav",
                response(&[vec![resp_sentence(0, 100, 2)]]),
                0,
            ),
        ];

        for (name, response_text, wav_count) in cases {
            let fixture = fixture_with_wavs(name, &response_text, wav_count);
            let text = utterance(&[("Hello world", &["Hello", "world"])]);
            let err = fixture
                .cache()
                .synthesize(VOICE, 100, std::slice::from_ref(&text))
                .unwrap_err();
            assert!(
                matches!(&err, TtsError::BadResponse { .. }),
                "{name}: {err}"
            );
            assert!(
                err.to_string().starts_with("piper helper: bad response: "),
                "{name}: {err}"
            );
            for entry in fs::read_dir(&fixture.cache_dir).expect("read cache dir") {
                let entry_name = entry.expect("entry").file_name();
                let entry_name = entry_name.to_string_lossy();
                assert!(!entry_name.ends_with(".json"), "{name}: json left");
                assert!(
                    !entry_name.starts_with("run-"),
                    "{name}: out-dir not removed"
                );
            }
            let _ = fs::remove_dir_all(&fixture.dir);
        }
    }

    #[cfg(unix)]
    #[test]
    fn voice_errors_are_reported_before_the_helper_runs() {
        // Голос не в замке.
        let fixture = fixture("not-pinned", &response(&[vec![resp_sentence(0, 100, 2)]]));
        let text = utterance(&[("Hello world", &["Hello", "world"])]);
        let err = fixture
            .cache()
            .with_lock(&lock_for(OTHER, b"onnx", b"config"))
            .synthesize(VOICE, 100, std::slice::from_ref(&text))
            .unwrap_err();
        assert!(
            matches!(&err, TtsError::VoiceNotPinned { voice } if voice == VOICE),
            "{err}"
        );
        assert_eq!(
            err.to_string(),
            "voice 'ru_RU-dmitri-medium' is not in tools/mptc-tts/voices.lock"
        );
        assert!(log_lines(&fixture.log).is_empty());
        let _ = fs::remove_dir_all(&fixture.dir);

        // Нет файла `.onnx`.
        let dir = temp_dir("missing-voice");
        let voices = dir.join("voices");
        fs::create_dir_all(&voices).expect("create voices dir");
        fs::write(voices.join(format!("{VOICE}.onnx.json")), b"config").expect("write config");
        let mut cache = TtsCache::new(dir.join("cache"), Some(env(dir.join("python"), voices)))
            .with_lock(&lock_for(VOICE, b"onnx", b"config"));
        let err = cache
            .synthesize(VOICE, 100, std::slice::from_ref(&text))
            .unwrap_err();
        assert!(
            matches!(&err, TtsError::VoiceMissing { path } if path.ends_with(format!("{VOICE}.onnx"))),
            "{err}"
        );
        assert!(err.to_string().contains("voice file not found"));
        let _ = fs::remove_dir_all(&dir);

        // Файлы есть, но байты не совпали с замком.
        let dir = temp_dir("wrong-voice");
        let voices = dir.join("voices");
        let (onnx, config) = write_voices(&voices);
        let mut cache = TtsCache::new(dir.join("cache"), Some(env(dir.join("python"), voices)))
            .with_lock(&lock_for(VOICE, b"other-onnx", b"other-config"));
        let err = cache
            .synthesize(VOICE, 100, std::slice::from_ref(&text))
            .unwrap_err();
        assert!(
            matches!(&err, TtsError::VoiceHashMismatch { path } if *path == onnx || *path == config),
            "{err}"
        );
        assert!(
            err.to_string()
                .contains("SHA-256 does not match voices.lock")
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn voices_lock_matches_tts_voices_and_is_well_formed() {
        let mut ids = BTreeSet::new();
        for raw in VOICES_LOCK.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let fields: Vec<&str> = line.split_whitespace().collect();
            assert_eq!(fields.len(), 4, "line: {line}");
            for hash in &fields[1..3] {
                assert_eq!(hash.len(), 64, "hash: {hash}");
                assert!(
                    hash.bytes()
                        .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase()),
                    "hash: {hash}"
                );
            }
            assert!(fields[3].ends_with('/'), "base url: {}", fields[3]);
            ids.insert(fields[0]);
        }
        let expected: BTreeSet<&str> = TTS_VOICES.iter().map(|voice| voice.id).collect();
        assert_eq!(ids, expected);
    }

    #[test]
    fn pinned_versions_match_in_three_places() {
        assert!(HELPER_SOURCE.contains("PIPER_VERSION = \"1.8.0\""));
        assert_eq!(
            include_str!("../../../../tools/mptc-tts/requirements.txt"),
            "piper-tts[alignment]==1.8.0\n"
        );
    }

    #[test]
    fn documented_error_messages() {
        assert_eq!(
            TtsError::PythonNotFound.to_string(),
            "python not found: install Python 3 or set MPTC_PYTHON"
        );
        assert_eq!(
            TtsError::VoicesDirNotSet.to_string(),
            "MPTC_TTS_VOICES is not set: point it to the directory with Piper voices \
             (tools/mptc-tts/README.md)"
        );
    }

    /// Настоящий Piper; запуск вручную: `cargo test -p mptc --locked -- --ignored real_piper`.
    /// Пишет фикстуры для T-108.3.
    #[test]
    #[ignore = "requires Piper and voices (MPTC_PYTHON, MPTC_TTS_VOICES)"]
    fn real_piper_synthesizes_en_and_ru_and_writes_fixtures() {
        let env = match TtsEnv::locate() {
            Ok(env) => env,
            Err(err) => {
                println!("skipped: {err}");
                return;
            }
        };
        let dir = temp_dir("real-piper");
        let mut cache = TtsCache::new(dir.join("cache"), Some(env));

        let en = utterance(&[
            (
                "Mr. Smith didn't buy twenty-one well-known apples for 3.14 dollars.",
                &[
                    "Mr",
                    "Smith",
                    "didn't",
                    "buy",
                    "twenty-one",
                    "well-known",
                    "apples",
                    "for",
                    "3.14",
                    "dollars",
                ],
            ),
            (
                "The brave knight rode to the castle at 10:30!",
                &[
                    "The", "brave", "knight", "rode", "to", "the", "castle", "at", "10", "30",
                ],
            ),
        ]);
        let ru = utterance(&[
            (
                "Жил-был храбрый рыцарь, т.е. настоящий герой.",
                &["Жил-был", "храбрый", "рыцарь", "т.е", "настоящий", "герой"],
            ),
            ("Ему было 25 лет!", &["Ему", "было", "25", "лет"]),
        ]);

        let en_out = cache
            .synthesize("en_GB-alba-medium", 100, std::slice::from_ref(&en))
            .expect("synthesize en");
        let ru_out = cache
            .synthesize("ru_RU-dmitri-medium", 100, std::slice::from_ref(&ru))
            .expect("synthesize ru");

        for (name, voice, out, source) in [
            ("en-alba", "en_GB-alba-medium", &en_out[0], &en),
            ("ru-dmitri", "ru_RU-dmitri-medium", &ru_out[0], &ru),
        ] {
            assert!(!out.cached);
            assert_eq!(out.sentences.len(), 2);
            assert!(
                out.sentences[1].start > out.sentences[0].start + out.sentences[0].samples,
                "{name}: second sentence must start after the first"
            );
            let size = fs::metadata(&out.wav).expect("wav metadata").len();
            let expected = 44 + 2 * out.samples;
            assert!(
                size.abs_diff(expected) <= 44,
                "{name}: wav size {size}, expected ~{expected}"
            );

            let fixtures =
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../mpt-core/tests/fixtures/piper");
            fs::create_dir_all(&fixtures).expect("create fixtures dir");
            let sentences: Vec<Value> = out
                .sentences
                .iter()
                .zip(&source.sentences)
                .map(|(sentence, source)| {
                    json!({
                        "text": source.text,
                        "words_text": source.words,
                        "start": sentence.start,
                        "samples": sentence.samples,
                        "phonemes": sentence.phonemes,
                        "words": sentence.words,
                    })
                })
                .collect();
            let document = json!({
                "voice": voice,
                "sample_rate": out.sample_rate,
                "sentences": sentences,
            });
            let path = fixtures.join(format!("{name}.json"));
            fs::write(
                &path,
                serde_json::to_string_pretty(&document).expect("pretty json") + "\n",
            )
            .expect("write fixture");
            println!("wrote {}", path.display());
        }

        let _ = fs::remove_dir_all(&dir);
    }
}
