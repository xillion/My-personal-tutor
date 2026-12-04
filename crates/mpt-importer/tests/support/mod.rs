#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Сборщик тестовых `.mpt` и временные каталоги для интеграционных тестов импортёра.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use mpt_core::model::{CompiledLexicon, CourseStatus, InstalledCourse, Manifest};
use mpt_core::package::{content_hash, sha256_tag};
use serde_json::{Value, json};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, System, ZipWriter};

use mpt_importer::CourseLayout;

/// Временный каталог под `temp_dir`, удаляемый на выходе (в том числе при панике).
#[derive(Debug)]
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new() -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "mpt-importer-test-{}-{nanos}-{counter}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create temp dir");
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn layout(&self) -> CourseLayout {
        CourseLayout::new(&self.0)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Путь к эталонному пакету из `tests/e2e/fixtures/courses`.
pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/e2e/fixtures/courses")
        .join(name)
}

/// Порядок записей архива.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum WriteOrder {
    #[default]
    ManifestFirst,
    ManifestLast,
    Reverse,
}

/// Дополнительная запись архива: обычный файл, каталог или симлинк.
#[derive(Debug, Clone)]
enum RawKind {
    File,
    Directory,
    Symlink(String),
}

#[derive(Debug, Clone)]
struct RawEntry {
    name: String,
    kind: RawKind,
    data: Vec<u8>,
    method: CompressionMethod,
}

/// Сборщик пакета: сам считает `files`/`content_hash`, позволяет портить результат.
#[derive(Debug, Clone)]
pub struct PackageBuilder {
    files: BTreeMap<String, Vec<u8>>,
    manifest: Value,
    include_manifest: bool,
    raw_manifest: Option<Vec<u8>>,
    raw_entries: Vec<RawEntry>,
    tampered: BTreeMap<String, Vec<u8>>,
    files_override: Option<BTreeMap<String, String>>,
    content_hash_override: Option<String>,
    methods: BTreeMap<String, CompressionMethod>,
    order: WriteOrder,
}

impl Default for PackageBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl PackageBuilder {
    pub fn new() -> Self {
        Self {
            files: default_files(),
            manifest: default_manifest(),
            include_manifest: true,
            raw_manifest: None,
            raw_entries: Vec::new(),
            tampered: BTreeMap::new(),
            files_override: None,
            content_hash_override: None,
            methods: BTreeMap::new(),
            order: WriteOrder::ManifestFirst,
        }
    }

    pub fn file(&mut self, path: &str, bytes: impl Into<Vec<u8>>) -> &mut Self {
        self.files.insert(path.to_owned(), bytes.into());
        self
    }

    pub fn json(&mut self, path: &str, value: &Value) -> &mut Self {
        self.file(
            path,
            serde_json::to_vec(value).expect("serialize test json"),
        )
    }

    pub fn remove_file(&mut self, path: &str) -> &mut Self {
        self.files.remove(path);
        self
    }

    /// Хэши файлов, которые попадут в манифест (до `tamper_file`).
    pub fn computed_files(&self) -> BTreeMap<String, String> {
        self.files
            .iter()
            .map(|(path, bytes)| (path.clone(), sha256_tag(bytes)))
            .collect()
    }

    pub fn manifest(&mut self) -> &mut Value {
        &mut self.manifest
    }

    pub fn without_manifest(&mut self) -> &mut Self {
        self.include_manifest = false;
        self
    }

    pub fn raw_manifest(&mut self, bytes: impl Into<Vec<u8>>) -> &mut Self {
        self.raw_manifest = Some(bytes.into());
        self
    }

    pub fn add_raw_file(&mut self, name: &str, bytes: impl Into<Vec<u8>>) -> &mut Self {
        self.raw_entries.push(RawEntry {
            name: name.to_owned(),
            kind: RawKind::File,
            data: bytes.into(),
            method: CompressionMethod::Stored,
        });
        self
    }

    pub fn add_directory(&mut self, name: &str) -> &mut Self {
        self.raw_entries.push(RawEntry {
            name: name.to_owned(),
            kind: RawKind::Directory,
            data: Vec::new(),
            method: CompressionMethod::Stored,
        });
        self
    }

    pub fn add_symlink(&mut self, name: &str, target: &str) -> &mut Self {
        self.raw_entries.push(RawEntry {
            name: name.to_owned(),
            kind: RawKind::Symlink(target.to_owned()),
            data: Vec::new(),
            method: CompressionMethod::Stored,
        });
        self
    }

    /// Байты пишутся вместо исходных, но хэш в манифесте считается по исходным.
    pub fn tamper_file(&mut self, path: &str, bytes: impl Into<Vec<u8>>) -> &mut Self {
        self.tampered.insert(path.to_owned(), bytes.into());
        self
    }

    pub fn files_override(&mut self, files: BTreeMap<String, String>) -> &mut Self {
        self.files_override = Some(files);
        self
    }

    pub fn content_hash_override(&mut self, hash: &str) -> &mut Self {
        self.content_hash_override = Some(hash.to_owned());
        self
    }

    pub fn method(&mut self, path: &str, method: CompressionMethod) -> &mut Self {
        self.methods.insert(path.to_owned(), method);
        self
    }

    pub fn order(&mut self, order: WriteOrder) -> &mut Self {
        self.order = order;
        self
    }

    /// Полный архив в памяти.
    pub fn build(&self) -> Vec<u8> {
        let mut files = self.files.clone();
        for (path, bytes) in &self.tampered {
            files.insert(path.clone(), bytes.clone());
        }

        let mut computed = BTreeMap::new();
        for (path, bytes) in &self.files {
            computed.insert(path.clone(), sha256_tag(bytes));
        }
        let files_map = self.files_override.clone().unwrap_or(computed);
        let content_hash = self
            .content_hash_override
            .clone()
            .unwrap_or_else(|| content_hash(&files_map));

        let manifest_bytes = match &self.raw_manifest {
            Some(bytes) => bytes.clone(),
            None => {
                let mut manifest = self.manifest.clone();
                manifest["files"] = json!(files_map);
                manifest["content_hash"] = json!(content_hash);
                serde_json::to_vec_pretty(&manifest).expect("serialize manifest")
            }
        };

        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let manifest = self.include_manifest.then_some(manifest_bytes);
        match self.order {
            WriteOrder::ManifestFirst | WriteOrder::Reverse => {
                if let Some(bytes) = &manifest {
                    write_entry(
                        &mut zip,
                        "manifest.json",
                        bytes,
                        CompressionMethod::Deflated,
                    );
                }
                write_files(&mut zip, &files, &self.methods, self.order);
            }
            WriteOrder::ManifestLast => {
                write_files(&mut zip, &files, &self.methods, self.order);
                if let Some(bytes) = &manifest {
                    write_entry(
                        &mut zip,
                        "manifest.json",
                        bytes,
                        CompressionMethod::Deflated,
                    );
                }
            }
        }
        for raw in &self.raw_entries {
            write_raw(&mut zip, raw);
        }
        zip.finish().expect("finish zip").into_inner()
    }

    pub fn write_to(&self, path: &Path) {
        fs::write(path, self.build()).expect("write test package");
    }
}

fn write_files<W: Write + std::io::Seek>(
    zip: &mut ZipWriter<W>,
    files: &BTreeMap<String, Vec<u8>>,
    methods: &BTreeMap<String, CompressionMethod>,
    order: WriteOrder,
) {
    let mut paths: Vec<&String> = files.keys().collect();
    if order == WriteOrder::Reverse {
        paths.reverse();
    }
    for path in paths {
        let method = methods.get(path).copied().unwrap_or_else(|| {
            if path.ends_with(".json") {
                CompressionMethod::Deflated
            } else {
                CompressionMethod::Stored
            }
        });
        write_entry(zip, path, &files[path], method);
    }
}

fn write_raw<W: Write + std::io::Seek>(zip: &mut ZipWriter<W>, raw: &RawEntry) {
    let options = options(raw.method);
    match &raw.kind {
        RawKind::File => write_entry(zip, &raw.name, &raw.data, raw.method),
        RawKind::Directory => zip
            .add_directory(raw.name.clone(), options)
            .expect("add directory"),
        RawKind::Symlink(target) => zip
            .add_symlink(raw.name.clone(), target.clone(), options)
            .expect("add symlink"),
    }
}

fn write_entry<W: Write + std::io::Seek>(
    zip: &mut ZipWriter<W>,
    name: &str,
    bytes: &[u8],
    method: CompressionMethod,
) {
    zip.start_file(name, options(method))
        .expect("start zip entry");
    zip.write_all(bytes).expect("write zip entry");
}

fn options(method: CompressionMethod) -> SimpleFileOptions {
    SimpleFileOptions::default()
        .compression_method(method)
        .last_modified_time(DateTime::default())
        .unix_permissions(0o644)
        .system(System::Unix)
        .large_file(false)
}

/// Минимальный валидный `CompiledLesson`.
pub fn lesson_json(id: &str, quiz_id: &str) -> Value {
    json!({
        "id": id,
        "title": { "ru": "Парк" },
        "blocks": [{
            "type": "paragraph",
            "inlines": [{ "type": "text", "text": "Hello" }]
        }],
        "quiz": [{
            "type": "single_choice",
            "id": quiz_id,
            "options": ["a", "b"],
            "answer": 0,
            "targets": []
        }]
    })
}

/// Минимальный валидный `CompiledExam` с одной ссылкой.
pub fn exam_json(id: &str, lesson: &str, item: &str) -> Value {
    json!({
        "id": id,
        "kind": "minor",
        "title": { "ru": "Тест" },
        "pools": [{
            "pick": 1,
            "items": [{ "lesson": lesson, "item": item }]
        }],
        "shuffle": true,
        "pass_ratio": 0.7
    })
}

fn default_files() -> BTreeMap<String, Vec<u8>> {
    let lexicon: CompiledLexicon = serde_json::from_value(json!({
        "entries": [{
            "kind": "word",
            "id": "park",
            "lang": "en",
            "headword": "park",
            "translations": { "ru": ["парк"] }
        }]
    }))
    .expect("default lexicon");
    let lesson = lesson_json("park", "q1");
    let exam = exam_json("unit-1", "park", "q1");

    BTreeMap::from([
        (
            "lexicon.json".to_owned(),
            serde_json::to_vec(&lexicon).expect("lexicon json"),
        ),
        (
            "lessons/park.json".to_owned(),
            serde_json::to_vec(&lesson).expect("lesson json"),
        ),
        (
            "exams/unit-1.json".to_owned(),
            serde_json::to_vec(&exam).expect("exam json"),
        ),
    ])
}

fn default_manifest() -> Value {
    json!({
        "format_version": 1,
        "id": "dev.rnd-center.test",
        "version": "1.0.0",
        "title": { "ru": "Тест" },
        "subject": "english",
        "content_lang": "en",
        "ui_lang": "ru",
        "age": [8, 11],
        "license": "CC-BY-4.0",
        "lessons": [{
            "id": "park",
            "title": { "ru": "Парк" },
            "file": "lessons/park.json"
        }],
        "exams": [{
            "id": "unit-1",
            "kind": "minor",
            "file": "exams/unit-1.json"
        }],
        "compiler": { "name": "mptc", "version": "0.1.0-alpha.1" },
        "min_app_version": "0.1.0",
        "built_at": "2026-12-04T00:00:00Z",
        "files": {},
        "content_hash": "sha256:0000000000000000000000000000000000000000000000000000000000000000",
        "signature": null
    })
}

/// Манифест для тестов версий.
pub fn manifest(version: &str, content_hash: &str) -> Manifest {
    serde_json::from_value(json!({
        "format_version": 1,
        "id": "dev.rnd-center.test",
        "version": version,
        "title": { "ru": "Тест" },
        "subject": "english",
        "content_lang": "en",
        "ui_lang": "ru",
        "age": [8, 11],
        "license": "CC-BY-4.0",
        "lessons": [{
            "id": "park",
            "title": { "ru": "Парк" },
            "file": "lessons/park.json"
        }],
        "compiler": { "name": "mptc", "version": "0.1.0-alpha.1" },
        "min_app_version": "0.1.0",
        "built_at": "2026-12-04T00:00:00Z",
        "files": {},
        "content_hash": content_hash,
        "signature": null
    }))
    .expect("manifest")
}

/// Строка курса в БД для тестов `check_upgrade`.
pub fn installed(version: &str, content_hash: &str, status: CourseStatus) -> InstalledCourse {
    InstalledCourse {
        manifest: manifest(version, content_hash),
        install_path: "/tmp/course".to_owned(),
        status,
        installed_at_ms: 0,
        updated_at_ms: 0,
    }
}

/// Ставит флаг шифрования всем записям (в локальном заголовке и центральном каталоге).
pub fn force_encryption_flag(bytes: &mut [u8]) {
    patch_headers(bytes, Some(1), None);
}

/// Подменяет метод сжатия во всех заголовках (например, на Bzip2 = 12).
pub fn force_compression_method(bytes: &mut [u8], method: u16) {
    patch_headers(bytes, None, Some(method));
}

fn patch_headers(bytes: &mut [u8], flag: Option<u16>, method: Option<u16>) {
    let Some(eocd) = find_eocd(bytes) else {
        panic!("EOCD not found");
    };
    let total = u16::from_le_bytes([bytes[eocd + 10], bytes[eocd + 11]]) as usize;
    let cd_offset =
        u32::from_le_bytes(bytes[eocd + 16..eocd + 20].try_into().expect("cd offset")) as usize;

    let mut offset = 0_usize;
    while offset + 4 <= cd_offset {
        if bytes[offset..offset + 4] != *b"PK\x03\x04" {
            break;
        }
        if let Some(flag) = flag {
            set_u16(bytes, offset + 6, flag);
        }
        if let Some(method) = method {
            set_u16(bytes, offset + 8, method);
        }
        let name = u16::from_le_bytes([bytes[offset + 26], bytes[offset + 27]]) as usize;
        let extra = u16::from_le_bytes([bytes[offset + 28], bytes[offset + 29]]) as usize;
        let compressed =
            u32::from_le_bytes(bytes[offset + 18..offset + 22].try_into().expect("size")) as usize;
        offset += 30 + name + extra + compressed;
    }

    let mut central = cd_offset;
    for _ in 0..total {
        if central + 46 > bytes.len() || bytes[central..central + 4] != *b"PK\x01\x02" {
            panic!("bad central directory");
        }
        if let Some(flag) = flag {
            set_u16(bytes, central + 8, flag);
        }
        if let Some(method) = method {
            set_u16(bytes, central + 10, method);
        }
        let name = u16::from_le_bytes([bytes[central + 28], bytes[central + 29]]) as usize;
        let extra = u16::from_le_bytes([bytes[central + 30], bytes[central + 31]]) as usize;
        let comment = u16::from_le_bytes([bytes[central + 32], bytes[central + 33]]) as usize;
        central += 46 + name + extra + comment;
    }
}

/// Дублирует первую запись центрального каталога, указывая её на те же данные.
/// Такой архив содержит перекрывающиеся записи.
pub fn duplicate_first_central_entry(mut bytes: Vec<u8>) -> Vec<u8> {
    let eocd = find_eocd(&bytes).expect("EOCD");
    let total = u16::from_le_bytes([bytes[eocd + 10], bytes[eocd + 11]]);
    let cd_size =
        u32::from_le_bytes(bytes[eocd + 12..eocd + 16].try_into().expect("cd size")) as usize;
    let cd_offset =
        u32::from_le_bytes(bytes[eocd + 16..eocd + 20].try_into().expect("cd offset")) as usize;
    assert_eq!(&bytes[cd_offset..cd_offset + 4], b"PK\x01\x02");
    let name = u16::from_le_bytes([bytes[cd_offset + 28], bytes[cd_offset + 29]]) as usize;
    let extra = u16::from_le_bytes([bytes[cd_offset + 30], bytes[cd_offset + 31]]) as usize;
    let comment = u16::from_le_bytes([bytes[cd_offset + 32], bytes[cd_offset + 33]]) as usize;
    let record_len = 46 + name + extra + comment;
    let mut record = bytes[cd_offset..cd_offset + record_len].to_vec();
    record[46] ^= 0x01;
    let insert_at = cd_offset + cd_size;
    bytes.splice(insert_at..insert_at, record.iter().copied());
    let new_eocd = eocd + record_len;
    set_u16(&mut bytes, new_eocd + 8, total + 1);
    set_u16(&mut bytes, new_eocd + 10, total + 1);
    let new_size = (cd_size + record_len) as u32;
    bytes[new_eocd + 12..new_eocd + 16].copy_from_slice(&new_size.to_le_bytes());
    bytes
}

fn find_eocd(bytes: &[u8]) -> Option<usize> {
    bytes.windows(4).rposition(|window| window == b"PK\x05\x06")
}

fn set_u16(bytes: &mut [u8], offset: usize, value: u16) {
    bytes[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}
