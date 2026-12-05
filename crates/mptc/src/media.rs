//! Медиа-конвейер `mptc media` (T-104): ffmpeg → контент-адресуемый кэш `.mptc-cache/media`
//! (`docs/02_COURSE_FORMAT.md` §2, ADR-12).
//!
//! Вход — исходный файл курса, выход — [`MediaOutput`] с именем `<sha16>.<ext>` для пакета.
//! Кэш инвариантен к путям: ключ — SHA-256 от id рецепта, байта `\0` и байтов источника.

use std::fmt;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use mpt_core::validate::{AUDIO_EXTENSIONS, IMAGE_EXTENSIONS};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// Размер порции чтения исходника при хешировании.
const HASH_CHUNK: usize = 64 * 1024;

/// Один аргумент ffmpeg: уменьшить до 1600 px по большей стороне, без апскейла.
const SCALE_FILTER: &str =
    "scale='min(1600,iw)':'min(1600,ih)':force_original_aspect_ratio=decrease";

/// Пути к ffmpeg/ffprobe.
pub(crate) struct Tools {
    pub(crate) ffmpeg: PathBuf,
    pub(crate) ffprobe: PathBuf,
}

impl Tools {
    /// `MPTC_FFMPEG` / `MPTC_FFPROBE` (если заданы и не пусты), иначе `ffmpeg` / `ffprobe` из
    /// `PATH` (на Windows ещё `<name>.exe`). Бинарь найден, если `<bin> -version` завершился с
    /// кодом 0. Не найден → [`MediaError::ToolNotFound`].
    pub(crate) fn locate() -> Result<Tools, MediaError> {
        let ffmpeg = locate_tool("ffmpeg", "MPTC_FFMPEG")?;
        let ffprobe = locate_tool("ffprobe", "MPTC_FFPROBE")?;
        Ok(Tools { ffmpeg, ffprobe })
    }
}

/// Ищет один инструмент: переменная окружения важнее `PATH`.
fn locate_tool(tool: &'static str, env: &str) -> Result<PathBuf, MediaError> {
    let candidates: Vec<PathBuf> = match std::env::var_os(env) {
        Some(value) if !value.is_empty() => vec![PathBuf::from(value)],
        _ if cfg!(windows) => vec![PathBuf::from(tool), PathBuf::from(format!("{tool}.exe"))],
        _ => vec![PathBuf::from(tool)],
    };
    for candidate in candidates {
        if tool_is_available(&candidate) {
            return Ok(candidate);
        }
    }
    Err(MediaError::ToolNotFound { tool })
}

/// Проверка `<bin> -version`: запускается и завершается с кодом 0.
fn tool_is_available(bin: &Path) -> bool {
    let mut command = Command::new(bin);
    command
        .arg("-version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    run_output(&mut command).is_ok_and(|output| output.status.success())
}

/// `Command::output` с повтором при `ETXTBSY`: исполняемый файл, только что записанный
/// (скрипт-заглушка в тестах, свежая установка), может быть ещё открыт на запись в дочернем
/// процессе, порождённом другим потоком между `write` и `close`.
fn run_output(command: &mut Command) -> std::io::Result<std::process::Output> {
    let mut attempt = 0;
    loop {
        match command.output() {
            Err(err) if err.kind() == std::io::ErrorKind::ExecutableFileBusy && attempt < 20 => {
                attempt += 1;
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            other => return other,
        }
    }
}

/// Рецепт перекодирования. Id — часть ключа кэша: изменил рецепт — измени id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Recipe {
    Audio,
    Webp,
    Png,
    Svg,
}

impl Recipe {
    fn id(self) -> &'static str {
        match self {
            Self::Audio => "aac64-mono-r128-v1",
            Self::Webp => "webp82-max1600-v1",
            Self::Png => "png-max1600-v1",
            Self::Svg => "svg-copy-v1",
        }
    }

    fn ext(self) -> &'static str {
        match self {
            Self::Audio => "m4a",
            Self::Webp => "webp",
            Self::Png => "png",
            Self::Svg => "svg",
        }
    }

    /// Копия SVG не требует внешних инструментов.
    fn needs_tools(self) -> bool {
        !matches!(self, Self::Svg)
    }
}

/// Рецепт по нижнему регистру расширения после последней точки в имени файла.
fn recipe_for(src: &Path) -> Option<Recipe> {
    let name = src.file_name()?.to_str()?;
    let (_, extension) = name.rsplit_once('.')?;
    if extension.is_empty() {
        return None;
    }
    let extension = extension.to_ascii_lowercase();
    if AUDIO_EXTENSIONS.contains(&extension.as_str()) {
        return Some(Recipe::Audio);
    }
    if !IMAGE_EXTENSIONS.contains(&extension.as_str()) {
        return None;
    }
    match extension.as_str() {
        "png" => Some(Recipe::Png),
        "svg" => Some(Recipe::Svg),
        // jpg, jpeg, webp
        _ => Some(Recipe::Webp),
    }
}

/// Результат обработки одного файла.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MediaOutput {
    /// Имя в пакете без каталога: `<первые 16 hex sha256 результата>.<ext>`.
    pub(crate) name: String,
    /// Файл результата в кэше.
    pub(crate) path: PathBuf,
    /// Длительность аудио в секундах (`None` для изображений).
    pub(crate) duration: Option<f64>,
    /// `true`, если взято из кэша без вызова ffmpeg/ffprobe.
    pub(crate) cached: bool,
}

/// Кэш результатов перекодирования в каталоге `dir`.
pub(crate) struct MediaCache {
    dir: PathBuf,
    tools: Option<Tools>,
    /// Инструмент, которого не оказалось при ленивом `Tools::locate()`; запоминается.
    tools_error: Option<&'static str>,
}

impl MediaCache {
    /// `dir` — каталог кэша (`<course>/.mptc-cache/media`), создаётся при первой записи.
    /// `tools` — `None`: найти через [`Tools::locate`] лениво, при первом промахе кэша
    /// (полностью закэшированная сборка работает без ffmpeg).
    pub(crate) fn new(dir: PathBuf, tools: Option<Tools>) -> Self {
        Self {
            dir,
            tools,
            tools_error: None,
        }
    }

    /// Обработать исходный файл `src` (абсолютный путь).
    pub(crate) fn process(&mut self, src: &Path) -> Result<MediaOutput, MediaError> {
        let recipe = recipe_for(src).ok_or_else(|| MediaError::Unsupported {
            path: src.to_path_buf(),
        })?;
        let key = cache_key(recipe, src)?;
        let ext = recipe.ext();
        let entry = self.dir.join(format!("{key}.{ext}"));
        let json_path = self.dir.join(format!("{key}.json"));

        if let Some((name, duration)) = read_hit(&entry, &json_path, ext) {
            return Ok(MediaOutput {
                name,
                path: entry,
                duration,
                cached: true,
            });
        }

        if recipe.needs_tools() {
            self.ensure_tools()?;
        }
        fs::create_dir_all(&self.dir).map_err(|source| MediaError::Io {
            path: self.dir.clone(),
            source,
        })?;
        // На промахе старый json может указывать на отсутствующий результат.
        let _ = fs::remove_file(&json_path);

        let tmp = self.dir.join(format!("{key}.tmp.{ext}"));
        let json_tmp = self.dir.join(format!("{key}.json.tmp"));
        let outcome: Result<MediaOutput, MediaError> = (|| {
            let duration = match recipe {
                Recipe::Svg => {
                    fs::copy(src, &tmp).map_err(|source| MediaError::Io {
                        path: src.to_path_buf(),
                        source,
                    })?;
                    None
                }
                _ => {
                    let tools = self.tools()?;
                    run_ffmpeg(tools, recipe, src, &tmp)?;
                    if recipe == Recipe::Audio {
                        Some(probe_duration(tools, &tmp)?)
                    } else {
                        None
                    }
                }
            };

            let output_hash = hash_file(b"", &tmp)?;
            let name = format!("{}.{ext}", &output_hash[..16]);
            replace_file(&tmp, &entry)?;

            let document = serde_json::json!({ "name": name, "duration": duration });
            let text = serde_json::to_string(&document).map_err(|err| MediaError::Io {
                path: json_tmp.clone(),
                source: io::Error::other(err.to_string()),
            })?;
            fs::write(&json_tmp, text).map_err(|source| MediaError::Io {
                path: json_tmp.clone(),
                source,
            })?;
            replace_file(&json_tmp, &json_path)?;

            Ok(MediaOutput {
                name,
                path: entry.clone(),
                duration,
                cached: false,
            })
        })();

        if outcome.is_err() {
            // Не оставляем недописанных файлов; ошибки удаления не важны.
            let _ = fs::remove_file(&tmp);
            let _ = fs::remove_file(&json_tmp);
        }
        outcome
    }

    /// Инструменты из `Tools::locate()`; повторно не ищет.
    fn ensure_tools(&mut self) -> Result<(), MediaError> {
        if self.tools.is_some() {
            return Ok(());
        }
        if let Some(tool) = self.tools_error {
            return Err(MediaError::ToolNotFound { tool });
        }
        match Tools::locate() {
            Ok(tools) => {
                self.tools = Some(tools);
                Ok(())
            }
            Err(MediaError::ToolNotFound { tool }) => {
                self.tools_error = Some(tool);
                Err(MediaError::ToolNotFound { tool })
            }
            Err(err) => Err(err),
        }
    }

    fn tools(&self) -> Result<&Tools, MediaError> {
        match &self.tools {
            Some(tools) => Ok(tools),
            None => Err(MediaError::ToolNotFound { tool: "ffmpeg" }),
        }
    }
}

/// Ошибка медиа-конвейера.
#[derive(Debug)]
pub(crate) enum MediaError {
    /// Инструмент не найден в `PATH`/переменных окружения.
    ToolNotFound { tool: &'static str },
    /// Расширение не из [`AUDIO_EXTENSIONS`]/[`IMAGE_EXTENSIONS`].
    Unsupported { path: PathBuf },
    /// Ошибка ввода-вывода.
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    /// Инструмент завершился с ненулевым кодом.
    Tool {
        path: PathBuf,
        tool: &'static str,
        status: Option<i32>,
        stderr: String,
    },
    /// ffprobe не отдал конечную длительность > 0.
    BadDuration { path: PathBuf, output: String },
}

impl fmt::Display for MediaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ToolNotFound { tool } => write!(
                f,
                "{tool} not found: install ffmpeg or set MPTC_{}",
                tool.to_ascii_uppercase()
            ),
            Self::Unsupported { path } => {
                write!(f, "{}: unsupported media format", path.display())
            }
            Self::Io { path, source } => write!(f, "{}: {source}", path.display()),
            Self::Tool {
                path,
                tool,
                status,
                stderr,
            } => {
                let code = match status {
                    Some(code) => code.to_string(),
                    None => "signal".to_owned(),
                };
                write!(
                    f,
                    "{}: {tool} failed (exit {code}):\n{stderr}",
                    path.display()
                )
            }
            Self::BadDuration { path, output } => write!(
                f,
                "{}: cannot read duration from ffprobe output '{}'",
                path.display(),
                short(output, 80)
            ),
        }
    }
}

impl std::error::Error for MediaError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// Запускает рецепт ffmpeg; результат пишется в `out`.
fn run_ffmpeg(tools: &Tools, recipe: Recipe, src: &Path, out: &Path) -> Result<(), MediaError> {
    let mut command = Command::new(&tools.ffmpeg);
    command
        .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-i"])
        .arg(src);
    match recipe {
        Recipe::Audio => {
            command.args([
                "-vn",
                "-sn",
                "-dn",
                "-map_metadata",
                "-1",
                "-ac",
                "1",
                "-ar",
                "48000",
                "-af",
                "loudnorm=I=-16:TP=-1.5:LRA=11",
                "-c:a",
                "aac",
                "-b:a",
                "64k",
                "-movflags",
                "+faststart",
                "-fflags",
                "+bitexact",
                "-flags:a",
                "+bitexact",
                "-f",
                "ipod",
            ]);
        }
        Recipe::Webp => {
            command.args([
                "-map_metadata",
                "-1",
                "-vf",
                SCALE_FILTER,
                "-frames:v",
                "1",
                "-c:v",
                "libwebp",
                "-quality",
                "82",
                "-compression_level",
                "6",
                "-f",
                "webp",
            ]);
        }
        Recipe::Png => {
            command.args([
                "-map_metadata",
                "-1",
                "-vf",
                SCALE_FILTER,
                "-frames:v",
                "1",
                "-c:v",
                "png",
                "-f",
                "image2",
            ]);
        }
        Recipe::Svg => {
            return Err(MediaError::Unsupported {
                path: src.to_path_buf(),
            });
        }
    }
    command.arg(out);

    let output = run_output(&mut command).map_err(|source| MediaError::Io {
        path: tools.ffmpeg.clone(),
        source,
    })?;
    if !output.status.success() {
        return Err(MediaError::Tool {
            path: tools.ffmpeg.clone(),
            tool: "ffmpeg",
            status: output.status.code(),
            stderr: stderr_tail(&output.stderr),
        });
    }
    Ok(())
}

/// Длительность аудио из `ffprobe`; должна быть конечной и > 0.
fn probe_duration(tools: &Tools, path: &Path) -> Result<f64, MediaError> {
    let mut command = Command::new(&tools.ffprobe);
    command
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
        ])
        .arg(path);
    let output = run_output(&mut command).map_err(|source| MediaError::Io {
        path: tools.ffprobe.clone(),
        source,
    })?;
    if !output.status.success() {
        return Err(MediaError::Tool {
            path: tools.ffprobe.clone(),
            tool: "ffprobe",
            status: output.status.code(),
            stderr: stderr_tail(&output.stderr),
        });
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let trimmed = stdout.trim();
    match trimmed.parse::<f64>() {
        Ok(value) if value.is_finite() && value > 0.0 => Ok(value),
        _ => Err(MediaError::BadDuration {
            path: path.to_path_buf(),
            output: trimmed.to_owned(),
        }),
    }
}

/// Последние 20 строк stderr инструмента, без хвостовых пробелов.
fn stderr_tail(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(20);
    lines[start..].join("\n").trim().to_owned()
}

/// Первые `max` символов строки.
fn short(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// Ключ кэша: SHA-256 от `recipe_id`, байта `\0` и содержимого источника.
fn cache_key(recipe: Recipe, src: &Path) -> Result<String, MediaError> {
    let mut prefix = recipe.id().as_bytes().to_vec();
    prefix.push(0);
    hash_file(&prefix, src)
}

/// Хеш файла: `prefix`, затем потоковое содержимое порциями по 64 KiB.
fn hash_file(prefix: &[u8], path: &Path) -> Result<String, MediaError> {
    let mut hasher = Sha256::new();
    hasher.update(prefix);
    let mut file = File::open(path).map_err(|source| MediaError::Io {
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
                return Err(MediaError::Io {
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

/// Попадание в кэш: оба файла есть, json разобран, `name` — 16 нижних hex + `.<ext>`.
fn read_hit(entry: &Path, json_path: &Path, ext: &str) -> Option<(String, Option<f64>)> {
    if !entry.is_file() || !json_path.is_file() {
        return None;
    }
    let bytes = fs::read(json_path).ok()?;
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    let name = value.get("name")?.as_str()?;
    let prefix = name.strip_suffix(&format!(".{ext}"))?;
    if prefix.len() != 16 || !prefix.bytes().all(is_lower_hex) {
        return None;
    }
    let duration = value.get("duration").and_then(Value::as_f64);
    Some((name.to_owned(), duration))
}

/// Символ нижнего hex: `0-9a-f`.
fn is_lower_hex(byte: u8) -> bool {
    byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)
}

/// Атомарная замена `to` файлом `from` (на Windows `rename` не перезаписывает цель).
fn replace_file(from: &Path, to: &Path) -> Result<(), MediaError> {
    match fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists || to.exists() => {
            fs::remove_file(to).map_err(|source| MediaError::Io {
                path: to.to_path_buf(),
                source,
            })?;
            fs::rename(from, to).map_err(|source| MediaError::Io {
                path: to.to_path_buf(),
                source,
            })
        }
        Err(source) => Err(MediaError::Io {
            path: to.to_path_buf(),
            source,
        }),
    }
}

/// `mptc media <dir>`: обработать все аудио/изображения курса.
pub(crate) fn run(root: &Path) -> ExitCode {
    let (sources, _) = match crate::check::load(root) {
        Ok(loaded) => loaded,
        Err(message) => {
            eprintln!("mptc: {message}");
            return ExitCode::FAILURE;
        }
    };
    let root = match std::path::absolute(root) {
        Ok(absolute) => absolute,
        Err(_) => root.to_path_buf(),
    };

    let media: Vec<&String> = sources
        .files
        .iter()
        .filter(|rel| recipe_for(Path::new(rel.as_str())).is_some())
        .collect();
    let mut cache = MediaCache::new(root.join(".mptc-cache/media"), None);
    let mut transcoded = 0usize;
    let mut cached = 0usize;
    let mut errors = 0usize;
    let mut stopped = false;

    for rel in &media {
        let src = root.join(rel);
        match cache.process(&src) {
            Ok(output) => {
                if output.cached {
                    cached += 1;
                } else {
                    transcoded += 1;
                }
                let mut line = format!("{rel} -> media/{}", output.name);
                if let Some(duration) = output.duration {
                    let _ = write!(line, " ({duration:.2} s)");
                }
                if output.cached {
                    line.push_str(" [cached]");
                }
                println!("{line}");
            }
            Err(err @ MediaError::ToolNotFound { .. }) => {
                // Инструмент ищется один раз: остальные файлы не ошибки.
                eprintln!("mptc: {err}");
                stopped = true;
                break;
            }
            Err(err) => {
                eprintln!("mptc: {err}");
                errors += 1;
            }
        }
    }

    eprintln!(
        "mptc: {} files, {transcoded} transcoded, {cached} cached, {errors} errors",
        media.len()
    );
    if errors > 0 || stopped {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    /// Временный каталог теста; удаляется вызывающим.
    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mptc-media-{}-{name}", std::process::id()));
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

    /// Фейковый ffmpeg: пишет вызовы в `log`, аргументы в `args_log`, результат — в последний
    /// аргумент; вход берёт после `-i`.
    #[cfg(unix)]
    fn fake_ffmpeg(dir: &Path, log: &Path, args_log: &Path) -> PathBuf {
        let path = dir.join("fake-ffmpeg.sh");
        let body = format!(
            "#!/bin/sh\n\
             printf 'ffmpeg\\n' >> '{log}'\n\
             printf '%s\\n' \"$@\" >> '{args}'\n\
             if [ \"$1\" = \"-version\" ]; then exit 0; fi\n\
             input=\nlast=\nprev=\n\
             for arg in \"$@\"; do\n\
             \x20 if [ \"$prev\" = \"-i\" ]; then input=\"$arg\"; fi\n\
             \x20 prev=\"$arg\"\n\
             \x20 last=\"$arg\"\n\
             done\n\
             printf 'fake:' > \"$last\"\n\
             cat \"$input\" >> \"$last\"\n",
            log = log.display(),
            args = args_log.display()
        );
        write_executable(&path, &body);
        path
    }

    /// Фейковый ffprobe: пишет вызов в `log` и печатает `output`.
    #[cfg(unix)]
    fn fake_ffprobe(dir: &Path, log: &Path, output: &str) -> PathBuf {
        let path = dir.join("fake-ffprobe.sh");
        let body = format!(
            "#!/bin/sh\n\
             printf 'ffprobe\\n' >> '{log}'\n\
             if [ \"$1\" = \"-version\" ]; then exit 0; fi\n\
             printf '{output}\\n'\n",
            log = log.display()
        );
        write_executable(&path, &body);
        path
    }

    #[cfg(unix)]
    fn tools(ffmpeg: PathBuf, ffprobe: PathBuf) -> Tools {
        Tools { ffmpeg, ffprobe }
    }

    #[cfg(unix)]
    fn log_lines(path: &Path) -> Vec<String> {
        fs::read_to_string(path)
            .map(|text| text.lines().map(str::to_owned).collect())
            .unwrap_or_default()
    }

    /// Первые 16 hex SHA-256 от байтов.
    #[cfg(unix)]
    fn sha16(bytes: &[u8]) -> String {
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        hex(&hasher.finalize())[..16].to_owned()
    }

    #[cfg(unix)]
    #[test]
    fn audio_miss_runs_ffmpeg_and_ffprobe_once() {
        let dir = temp_dir("audio-miss");
        let cache_dir = dir.join("cache");
        let log = dir.join("calls.log");
        let args_log = dir.join("args.log");
        let ffmpeg = fake_ffmpeg(&dir, &log, &args_log);
        let ffprobe = fake_ffprobe(&dir, &log, "12.5");
        let src = dir.join("story.wav");
        fs::write(&src, b"wav-bytes").expect("write source");

        let mut cache = MediaCache::new(cache_dir.clone(), Some(tools(ffmpeg, ffprobe)));
        let out = cache.process(&src).expect("process audio");

        assert!(!out.cached);
        assert_eq!(out.duration, Some(12.5));
        assert_eq!(out.name, format!("{}.m4a", sha16(b"fake:wav-bytes")));
        assert_eq!(fs::read(&out.path).expect("read output"), b"fake:wav-bytes");
        assert_eq!(log_lines(&log), ["ffmpeg", "ffprobe"]);

        // Ключ: id рецепта, `\0`, байты источника.
        let mut hasher = Sha256::new();
        hasher.update(Recipe::Audio.id().as_bytes());
        hasher.update([0u8]);
        hasher.update(b"wav-bytes");
        let key = hex(&hasher.finalize());
        assert!(cache_dir.join(format!("{key}.m4a")).is_file());
        assert!(cache_dir.join(format!("{key}.json")).is_file());

        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn cached_second_run_does_not_call_tools() {
        let dir = temp_dir("cached");
        let cache_dir = dir.join("cache");
        let log = dir.join("calls.log");
        let args_log = dir.join("args.log");
        let ffmpeg = fake_ffmpeg(&dir, &log, &args_log);
        let ffprobe = fake_ffprobe(&dir, &log, "12.5");
        let src = dir.join("story.wav");
        fs::write(&src, b"wav-bytes").expect("write source");

        let mut first = MediaCache::new(
            cache_dir.clone(),
            Some(tools(ffmpeg.clone(), ffprobe.clone())),
        );
        first.process(&src).expect("first process");
        let log_before = log_lines(&log);

        let mut second = MediaCache::new(cache_dir, Some(tools(ffmpeg, ffprobe)));
        let out = second.process(&src).expect("second process");

        assert!(out.cached);
        assert_eq!(out.duration, Some(12.5));
        assert_eq!(log_lines(&log), log_before, "tools must not run again");
        assert_eq!(log_lines(&log), ["ffmpeg", "ffprobe"]);

        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn changed_source_content_misses_the_cache() {
        let dir = temp_dir("changed");
        let cache_dir = dir.join("cache");
        let log = dir.join("calls.log");
        let args_log = dir.join("args.log");
        let ffmpeg = fake_ffmpeg(&dir, &log, &args_log);
        let ffprobe = fake_ffprobe(&dir, &log, "12.5");
        let src = dir.join("story.wav");
        fs::write(&src, b"first").expect("write source");

        let mut cache = MediaCache::new(cache_dir, Some(tools(ffmpeg, ffprobe)));
        let first = cache.process(&src).expect("first process");
        fs::write(&src, b"second").expect("rewrite source");
        let second = cache.process(&src).expect("second process");

        assert!(!first.cached);
        assert!(!second.cached);
        assert_ne!(first.name, second.name);
        assert_eq!(log_lines(&log), ["ffmpeg", "ffprobe", "ffmpeg", "ffprobe"]);

        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn svg_is_copied_without_tools() {
        let dir = temp_dir("svg");
        let svg = b"<svg xmlns='http://www.w3.org/2000/svg'/>";
        let src = dir.join("logo.svg");
        fs::write(&src, svg).expect("write svg");

        let missing = tools(dir.join("no-ffmpeg"), dir.join("no-ffprobe"));
        let mut cache = MediaCache::new(dir.join("cache"), Some(missing));
        let out = cache.process(&src).expect("process svg");

        assert!(!out.cached);
        assert_eq!(out.duration, None);
        assert_eq!(out.name, format!("{}.svg", sha16(svg)));
        assert_eq!(fs::read(&out.path).expect("read output"), svg);

        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn unsupported_extension_is_rejected() {
        let dir = temp_dir("gif");
        let src = dir.join("animation.gif");
        fs::write(&src, b"gif").expect("write gif");

        let mut cache = MediaCache::new(dir.join("cache"), None);
        let err = cache.process(&src).unwrap_err();

        assert!(
            matches!(&err, MediaError::Unsupported { path } if *path == src),
            "{err}"
        );
        assert_eq!(
            err.to_string(),
            format!("{}: unsupported media format", src.display())
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn missing_tool_binary_is_an_error_with_documented_message() {
        let dir = temp_dir("no-tools");
        let src = dir.join("story.wav");
        fs::write(&src, b"wav-bytes").expect("write source");

        let missing = tools(dir.join("no-ffmpeg"), dir.join("no-ffprobe"));
        let mut cache = MediaCache::new(dir.join("cache"), Some(missing));
        let err = cache.process(&src).unwrap_err();
        assert!(
            matches!(
                &err,
                MediaError::Io { .. } | MediaError::ToolNotFound { .. }
            ),
            "{err}"
        );

        assert_eq!(
            MediaError::ToolNotFound { tool: "ffmpeg" }.to_string(),
            "ffmpeg not found: install ffmpeg or set MPTC_FFMPEG"
        );
        assert_eq!(
            MediaError::ToolNotFound { tool: "ffprobe" }.to_string(),
            "ffprobe not found: install ffmpeg or set MPTC_FFPROBE"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn ffmpeg_failure_keeps_no_cache_entry() {
        let dir = temp_dir("ffmpeg-fail");
        let cache_dir = dir.join("cache");
        let ffmpeg = dir.join("fail-ffmpeg.sh");
        write_executable(
            &ffmpeg,
            "#!/bin/sh\nprintf 'boom: bad input\\n' >&2\nexit 1\n",
        );
        let log = dir.join("calls.log");
        let ffprobe = fake_ffprobe(&dir, &log, "12.5");
        let src = dir.join("story.wav");
        fs::write(&src, b"wav-bytes").expect("write source");

        let mut cache = MediaCache::new(cache_dir.clone(), Some(tools(ffmpeg, ffprobe)));
        let err = cache.process(&src).unwrap_err();
        let message = err.to_string();

        assert!(
            matches!(
                &err,
                MediaError::Tool {
                    tool: "ffmpeg",
                    status: Some(1),
                    ..
                }
            ),
            "{message}"
        );
        assert!(message.contains("boom: bad input"), "{message}");
        let entries: Vec<_> = fs::read_dir(&cache_dir).expect("read cache dir").collect();
        assert!(entries.is_empty(), "cache must stay clean: {entries:?}");

        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn corrupt_cache_json_is_a_miss_and_is_rewritten() {
        let dir = temp_dir("corrupt-json");
        let cache_dir = dir.join("cache");
        let log = dir.join("calls.log");
        let args_log = dir.join("args.log");
        let ffmpeg = fake_ffmpeg(&dir, &log, &args_log);
        let ffprobe = fake_ffprobe(&dir, &log, "12.5");
        let src = dir.join("story.wav");
        fs::write(&src, b"wav-bytes").expect("write source");

        let mut first = MediaCache::new(
            cache_dir.clone(),
            Some(tools(ffmpeg.clone(), ffprobe.clone())),
        );
        first.process(&src).expect("first process");
        let key = cache_key(Recipe::Audio, &src).expect("cache key");
        let json_path = cache_dir.join(format!("{key}.json"));
        fs::write(&json_path, "not json").expect("corrupt json");

        let mut second = MediaCache::new(cache_dir, Some(tools(ffmpeg, ffprobe)));
        let out = second.process(&src).expect("second process");

        assert!(!out.cached);
        let value: Value =
            serde_json::from_slice(&fs::read(&json_path).expect("read json")).expect("valid json");
        assert_eq!(value["name"], out.name);
        assert_eq!(log_lines(&log), ["ffmpeg", "ffprobe", "ffmpeg", "ffprobe"]);

        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn nan_duration_is_rejected() {
        let dir = temp_dir("nan");
        let cache_dir = dir.join("cache");
        let log = dir.join("calls.log");
        let args_log = dir.join("args.log");
        let ffmpeg = fake_ffmpeg(&dir, &log, &args_log);
        let ffprobe = fake_ffprobe(&dir, &log, "nan");
        let src = dir.join("story.wav");
        fs::write(&src, b"wav-bytes").expect("write source");

        let mut cache = MediaCache::new(cache_dir.clone(), Some(tools(ffmpeg, ffprobe)));
        let err = cache.process(&src).unwrap_err();

        assert!(
            matches!(&err, MediaError::BadDuration { output, .. } if output == "nan"),
            "{err}"
        );
        assert!(
            err.to_string()
                .contains("cannot read duration from ffprobe output 'nan'"),
            "{err}"
        );
        assert_eq!(fs::read_dir(&cache_dir).expect("read cache dir").count(), 0);

        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn jpg_uses_the_webp_recipe_arguments() {
        let dir = temp_dir("jpg");
        let log = dir.join("calls.log");
        let args_log = dir.join("args.log");
        let ffmpeg = fake_ffmpeg(&dir, &log, &args_log);
        let ffprobe = fake_ffprobe(&dir, &log, "12.5");
        let src = dir.join("castle.jpg");
        fs::write(&src, b"jpeg-bytes").expect("write source");

        let mut cache = MediaCache::new(dir.join("cache"), Some(tools(ffmpeg, ffprobe)));
        let out = cache.process(&src).expect("process jpg");

        assert!(!out.cached);
        assert_eq!(out.duration, None);
        assert_eq!(out.name.rsplit_once('.').expect("extension").1, "webp");
        assert!(out.path.is_file());
        let args = fs::read_to_string(&args_log).expect("read args log");
        assert!(args.lines().any(|arg| arg == "libwebp"), "args: {args}");
        assert!(args.lines().any(|arg| arg == SCALE_FILTER), "args: {args}");

        let _ = fs::remove_dir_all(&dir);
    }

    /// Прогон настоящего ffmpeg; без него тест печатает `skipped` и выходит.
    #[test]
    fn real_ffmpeg_transcodes_audio_and_png() {
        let tools = match Tools::locate() {
            Ok(tools) => tools,
            Err(_) => {
                println!("skipped: no ffmpeg");
                return;
            }
        };
        let dir = temp_dir("real-ffmpeg");
        let wav = dir.join("tone.wav");
        let status = Command::new(&tools.ffmpeg)
            .args([
                "-nostdin",
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=1",
                "-ac",
                "2",
                "-ar",
                "44100",
            ])
            .arg(&wav)
            .status()
            .expect("generate wav");
        assert!(status.success());

        let png = dir.join("wide.png");
        let status = Command::new(&tools.ffmpeg)
            .args([
                "-nostdin",
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "color=c=red:s=3000x1000",
                "-frames:v",
                "1",
            ])
            .arg(&png)
            .status()
            .expect("generate png");
        assert!(status.success());

        let mut cache = MediaCache::new(
            dir.join("cache"),
            Some(Tools {
                ffmpeg: tools.ffmpeg.clone(),
                ffprobe: tools.ffprobe.clone(),
            }),
        );
        let audio = cache.process(&wav).expect("process wav");
        let duration = audio.duration.expect("audio duration");
        assert!((0.9..=1.2).contains(&duration), "duration: {duration}");
        let info = ffprobe_output(
            &tools,
            &audio.path,
            &[
                "-select_streams",
                "a:0",
                "-show_entries",
                "stream=codec_name,channels",
                "-of",
                "default=noprint_wrappers=1",
            ],
        );
        assert!(info.contains("codec_name=aac"), "{info}");
        assert!(info.contains("channels=1"), "{info}");

        let image = cache.process(&png).expect("process png");
        assert_eq!(image.duration, None);
        let info = ffprobe_output(
            &tools,
            &image.path,
            &[
                "-select_streams",
                "v:0",
                "-show_entries",
                "stream=width,height",
                "-of",
                "default=noprint_wrappers=1",
            ],
        );
        assert_eq!(field(&info, "width"), 1600, "{info}");
        let height = field(&info, "height");
        assert!(height == 533 || height == 534, "height: {height}");

        let _ = fs::remove_dir_all(&dir);
    }

    fn ffprobe_output(tools: &Tools, path: &Path, args: &[&str]) -> String {
        let output = Command::new(&tools.ffprobe)
            .args(["-v", "error"])
            .args(args)
            .arg(path)
            .output()
            .expect("run ffprobe");
        assert!(
            output.status.success(),
            "ffprobe failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).expect("utf-8 ffprobe output")
    }

    fn field(output: &str, key: &str) -> u32 {
        output
            .lines()
            .find_map(|line| line.strip_prefix(&format!("{key}=")))
            .and_then(|value| value.parse().ok())
            .expect("ffprobe field")
    }
}
