#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Интеграционные тесты хранилища: файловая и in-memory БД, профили, настройки.

use std::path::PathBuf;

use mpt_core::clock::FixedClock;
use mpt_core::model::profile::{NewProfile, ProfilePatch, UiLevel};
use mpt_storage::{
    Db, SCHEMA_VERSION, SETTINGS_KEY_MAX_LEN, SETTINGS_VALUE_MAX_BYTES, SettingsScope, StorageError,
};
use rusqlite::Connection;
use serde_json::json;
use uuid::Uuid;

/// Временный каталог под `temp_dir`, удаляемый на выходе (в том числе при панике).
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("mpt-storage-test-{}", Uuid::now_v7()));
        std::fs::create_dir_all(&path).expect("create temp dir");
        Self(path)
    }

    fn db_path(&self) -> PathBuf {
        self.0.join("app.sqlite3")
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn new_profile(name: &str) -> NewProfile {
    NewProfile {
        display_name: name.to_owned(),
        avatar: "fox".to_owned(),
        ui_level: UiLevel::Middle,
    }
}

fn create_profile(db: &Db, clock: &FixedClock, name: &str) -> String {
    db.profiles()
        .create(&new_profile(name), clock)
        .expect("create profile")
        .id
}

// --- Db: миграции, файл, версия схемы -------------------------------------------------------

#[test]
fn file_db_migrates_empty_database_to_latest() {
    let dir = TempDir::new();
    let db = Db::open(&dir.db_path()).expect("open file db");

    assert_eq!(db.schema_version().expect("schema version"), SCHEMA_VERSION);
    assert!(db.profiles().list().expect("list profiles").is_empty());
    assert_eq!(
        db.settings()
            .get(&SettingsScope::Global, "ui.theme")
            .expect("get setting"),
        None
    );
}

#[test]
fn reopening_file_db_is_idempotent_and_keeps_data() {
    let dir = TempDir::new();
    let clock = FixedClock::new(1_700_000_000_000);

    let db = Db::open(&dir.db_path()).expect("open file db");
    let id = create_profile(&db, &clock, "Аня");
    drop(db);

    let db = Db::open(&dir.db_path()).expect("reopen file db");
    assert_eq!(db.schema_version().expect("schema version"), SCHEMA_VERSION);
    let profiles = db.profiles().list().expect("list profiles");
    assert_eq!(profiles.len(), 1);
    assert_eq!(profiles[0].id, id);
}

#[test]
fn newer_schema_is_rejected_without_modifying_file() {
    let dir = TempDir::new();
    let path = dir.db_path();

    let newer = SCHEMA_VERSION + 1;
    let raw = Connection::open(&path).expect("open raw connection");
    raw.execute_batch(&format!("PRAGMA user_version = {newer}"))
        .expect("set user_version");
    drop(raw);

    let err = Db::open(&path).expect_err("newer schema must be rejected");
    assert!(matches!(
        err,
        StorageError::SchemaTooNew {
            found,
            supported: SCHEMA_VERSION
        } if found == newer
    ));

    let raw = Connection::open(&path).expect("reopen raw connection");
    let version: i64 = raw
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .expect("read user_version");
    assert_eq!(version, newer);
    let migrated: i64 = raw
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'profiles'",
            [],
            |row| row.get(0),
        )
        .expect("count profiles table");
    assert_eq!(migrated, 0, "migrations must not run on a newer file");
}

#[test]
fn missing_parent_directory_is_sqlite_error() {
    let dir = TempDir::new();
    let path = dir.0.join("absent").join("app.sqlite3");

    let err = Db::open(&path).expect_err("missing parent dir must fail");
    assert!(matches!(err, StorageError::Sqlite(_)));
    assert!(
        !dir.0.join("absent").exists(),
        "parent dir must not be created"
    );
}

// --- Профили -------------------------------------------------------------------------------

#[test]
fn create_normalizes_name_and_builds_v7_id() {
    let db = Db::open_in_memory().expect("open in-memory db");
    let clock = FixedClock::new(1_700_000_000_000);

    let created = db
        .profiles()
        .create(&new_profile("  Аня  "), &clock)
        .expect("create profile");

    assert_eq!(created.display_name, "Аня");
    assert_eq!(created.avatar, "fox");
    assert_eq!(created.ui_level, UiLevel::Middle);
    assert_eq!(created.created_at_ms, 1_700_000_000_000);
    assert_eq!(created.archived_at_ms, None);

    let uuid = Uuid::parse_str(&created.id).expect("id is uuid");
    assert_eq!(uuid.to_string(), created.id, "canonical uuid text");
    assert_eq!(uuid.get_version_num(), 7);

    assert_eq!(db.profiles().get(&created.id).expect("get"), created);
}

#[test]
fn create_rejects_invalid_names_and_writes_nothing() {
    let db = Db::open_in_memory().expect("open in-memory db");
    let clock = FixedClock::new(1);
    let invalid = ["   ", &"a".repeat(41), "bad\u{7}name"];

    for name in invalid {
        let err = db
            .profiles()
            .create(&new_profile(name), &clock)
            .expect_err("invalid name must be rejected");
        assert!(
            matches!(err, StorageError::InvalidName(_)),
            "unexpected error for {name:?}: {err:?}"
        );
    }

    assert!(db.profiles().list().expect("list").is_empty());
}

#[test]
fn create_rejects_noncanonical_avatar() {
    let db = Db::open_in_memory().expect("open in-memory db");
    let clock = FixedClock::new(1);

    for avatar in ["Fox", "", &"a".repeat(33), "form_1"] {
        let mut new = new_profile("Аня");
        new.avatar = avatar.to_owned();
        let err = db
            .profiles()
            .create(&new, &clock)
            .expect_err("invalid avatar must be rejected");
        match err {
            StorageError::InvalidAvatar { avatar: rejected } => assert_eq!(rejected, avatar),
            other => panic!("unexpected error for {avatar:?}: {other:?}"),
        }
    }

    assert!(db.profiles().list().expect("list").is_empty());
}

#[test]
fn get_returns_archived_profile_but_list_hides_it() {
    let db = Db::open_in_memory().expect("open in-memory db");
    let clock = FixedClock::new(1_000);
    let archived = create_profile(&db, &clock, "Аня");
    let active = create_profile(&db, &clock, "Боря");

    db.profiles().archive(&archived, &clock).expect("archive");

    let list = db.profiles().list().expect("list");
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, active);

    let stored = db.profiles().get(&archived).expect("get archived");
    assert_eq!(stored.archived_at_ms, Some(1_000));
    let missing = db.profiles().get("missing").expect_err("missing");
    assert!(matches!(
        missing,
        StorageError::NotFound { entity: "profile", id } if id == "missing"
    ));
}

#[test]
fn list_orders_by_created_at_then_id() {
    let db = Db::open_in_memory().expect("open in-memory db");
    let clock = FixedClock::new(200);
    let mut created = vec![
        create_profile(&db, &clock, "at-200"),
        {
            clock.set(100);
            create_profile(&db, &clock, "at-100")
        },
        {
            clock.set(300);
            create_profile(&db, &clock, "at-300")
        },
    ];
    clock.set(50);
    created.push(create_profile(&db, &clock, "at-50-a"));
    created.push(create_profile(&db, &clock, "at-50-b"));

    let expected = db
        .profiles()
        .list()
        .expect("list")
        .into_iter()
        .map(|profile| (profile.created_at_ms, profile.id))
        .collect::<Vec<_>>();
    let mut sorted = expected.clone();
    sorted.sort();

    assert_eq!(expected, sorted, "list must be ordered by (created_at, id)");
    assert_eq!(created.len(), expected.len());
}

#[test]
fn update_validates_fields_before_lookup() {
    let db = Db::open_in_memory().expect("open in-memory db");
    let profiles = db.profiles();

    let invalid_name = ProfilePatch {
        display_name: Some("   ".to_owned()),
        ..ProfilePatch::default()
    };
    assert!(matches!(
        profiles.update("missing", &invalid_name).expect_err(""),
        StorageError::InvalidName(_)
    ));

    let invalid_avatar = ProfilePatch {
        display_name: Some("Боря".to_owned()),
        avatar: Some("Fox".to_owned()),
        ..ProfilePatch::default()
    };
    assert!(matches!(
        profiles.update("missing", &invalid_avatar).expect_err(""),
        StorageError::InvalidAvatar { .. }
    ));

    let both_invalid = ProfilePatch {
        display_name: Some("".to_owned()),
        avatar: Some("Fox".to_owned()),
        ..ProfilePatch::default()
    };
    assert!(
        matches!(
            profiles.update("missing", &both_invalid).expect_err(""),
            StorageError::InvalidName(_)
        ),
        "name must be validated before avatar"
    );

    let missing = profiles
        .update("missing", &ProfilePatch::default())
        .expect_err("empty patch on missing");
    assert!(matches!(
        missing,
        StorageError::NotFound { entity: "profile", id } if id == "missing"
    ));
}

#[test]
fn update_applies_patch_and_normalizes_name() {
    let db = Db::open_in_memory().expect("open in-memory db");
    let clock = FixedClock::new(1_000);
    let id = create_profile(&db, &clock, "  Аня  ");

    let updated = db
        .profiles()
        .update(
            &id,
            &ProfilePatch {
                display_name: Some("  Боря ".to_owned()),
                avatar: Some("owl".to_owned()),
                ui_level: Some(UiLevel::Senior),
            },
        )
        .expect("update profile");

    assert_eq!(updated.display_name, "Боря");
    assert_eq!(updated.avatar, "owl");
    assert_eq!(updated.ui_level, UiLevel::Senior);
    assert_eq!(updated.created_at_ms, 1_000);
    assert_eq!(db.profiles().get(&id).expect("get"), updated);
}

#[test]
fn update_of_archived_or_missing_profile_is_not_found() {
    let db = Db::open_in_memory().expect("open in-memory db");
    let clock = FixedClock::new(1_000);
    let id = create_profile(&db, &clock, "Аня");
    db.profiles().archive(&id, &clock).expect("archive");

    let patch = ProfilePatch {
        display_name: Some("Боря".to_owned()),
        ..ProfilePatch::default()
    };
    for target in [id.as_str(), "missing"] {
        let err = db
            .profiles()
            .update(target, &patch)
            .expect_err("update must fail");
        assert!(
            matches!(err, StorageError::NotFound { entity: "profile", id } if id == target),
            "unexpected error for {target:?}"
        );
    }

    let stored = db.profiles().get(&id).expect("get");
    assert_eq!(
        stored.display_name, "Аня",
        "archived profile must not change"
    );
}

#[test]
fn archive_is_idempotent_and_keeps_first_timestamp() {
    let db = Db::open_in_memory().expect("open in-memory db");
    let clock = FixedClock::new(2_000);
    let id = create_profile(&db, &clock, "Аня");

    db.profiles().archive(&id, &clock).expect("first archive");
    clock.set(3_000);
    db.profiles().archive(&id, &clock).expect("second archive");

    let stored = db.profiles().get(&id).expect("get");
    assert_eq!(stored.archived_at_ms, Some(2_000));
    let missing = db
        .profiles()
        .archive("missing", &clock)
        .expect_err("archive missing");
    assert!(matches!(
        missing,
        StorageError::NotFound { entity: "profile", id } if id == "missing"
    ));
}

#[test]
fn create_clamps_negative_clock_for_uuid_but_keeps_created_at() {
    let db = Db::open_in_memory().expect("open in-memory db");
    let clock = FixedClock::new(-1_000);

    let created = db
        .profiles()
        .create(&new_profile("Аня"), &clock)
        .expect("create profile");

    assert_eq!(created.created_at_ms, -1_000);
    let uuid = Uuid::parse_str(&created.id).expect("id is uuid");
    assert_eq!(uuid.get_version_num(), 7);
    let (secs, nanos) = uuid.get_timestamp().expect("v7 timestamp").to_unix();
    assert_eq!((secs, nanos), (0, 0), "negative time clamps to epoch");
}

// --- Настройки -----------------------------------------------------------------------------

#[test]
fn settings_roundtrip_and_delete() {
    let db = Db::open_in_memory().expect("open in-memory db");
    let settings = db.settings();

    settings
        .set(&SettingsScope::Global, "ui.theme", &json!("dark"))
        .expect("set");
    assert_eq!(
        settings
            .get(&SettingsScope::Global, "ui.theme")
            .expect("get"),
        Some(json!("dark"))
    );

    settings
        .set(&SettingsScope::Global, "ui.theme", &json!("light"))
        .expect("overwrite");
    assert_eq!(
        settings
            .get(&SettingsScope::Global, "ui.theme")
            .expect("get"),
        Some(json!("light"))
    );

    assert!(
        settings
            .delete(&SettingsScope::Global, "ui.theme")
            .expect("delete")
    );
    assert!(
        !settings
            .delete(&SettingsScope::Global, "ui.theme")
            .expect("second delete")
    );
    assert_eq!(
        settings
            .get(&SettingsScope::Global, "ui.theme")
            .expect("get missing"),
        None
    );
}

#[test]
fn profile_scopes_are_isolated() {
    let db = Db::open_in_memory().expect("open in-memory db");
    let clock = FixedClock::new(1);
    let first = create_profile(&db, &clock, "Аня");
    let second = create_profile(&db, &clock, "Боря");

    db.settings()
        .set(
            &SettingsScope::Profile(first.clone()),
            "ui.theme",
            &json!("red"),
        )
        .expect("set first");
    db.settings()
        .set(
            &SettingsScope::Profile(second.clone()),
            "ui.theme",
            &json!("blue"),
        )
        .expect("set second");
    db.settings()
        .set(&SettingsScope::Global, "ui.theme", &json!("green"))
        .expect("set global");

    assert_eq!(
        db.settings()
            .get(&SettingsScope::Profile(first), "ui.theme")
            .expect("first"),
        Some(json!("red"))
    );
    assert_eq!(
        db.settings()
            .get(&SettingsScope::Profile(second), "ui.theme")
            .expect("second"),
        Some(json!("blue"))
    );
    assert_eq!(
        db.settings()
            .get(&SettingsScope::Global, "ui.theme")
            .expect("global"),
        Some(json!("green"))
    );
}

#[test]
fn rejects_invalid_settings_keys() {
    let db = Db::open_in_memory().expect("open in-memory db");
    let settings = db.settings();
    let scope = SettingsScope::Global;

    for key in ["", ".a", "a.", "a..b", "A", "-a", "a b", "é"] {
        assert!(
            matches!(
                settings.set(&scope, key, &json!(1)),
                Err(StorageError::InvalidSettingsKey { .. })
            ),
            "set must reject {key:?}"
        );
        assert!(
            matches!(
                settings.get(&scope, key),
                Err(StorageError::InvalidSettingsKey { .. })
            ),
            "get must reject {key:?}"
        );
        assert!(
            matches!(
                settings.delete(&scope, key),
                Err(StorageError::InvalidSettingsKey { .. })
            ),
            "delete must reject {key:?}"
        );
    }

    settings
        .set(&scope, "session.last_profile_id", &json!("ok"))
        .expect("dotted key");
    let longest = "a".repeat(SETTINGS_KEY_MAX_LEN);
    settings
        .set(&scope, &longest, &json!(1))
        .expect("64-byte key");
    let too_long = "a".repeat(SETTINGS_KEY_MAX_LEN + 1);
    assert!(matches!(
        settings.set(&scope, &too_long, &json!(1)),
        Err(StorageError::InvalidSettingsKey { .. })
    ));
}

#[test]
fn enforces_value_size_limit() {
    let db = Db::open_in_memory().expect("open in-memory db");
    let settings = db.settings();
    let scope = SettingsScope::Global;

    // JSON-строка добавляет кавычки: 65_534 символа → ровно 65_536 байт.
    let max_value = json!("x".repeat(SETTINGS_VALUE_MAX_BYTES - 2));
    assert_eq!(max_value.to_string().len(), SETTINGS_VALUE_MAX_BYTES);
    settings
        .set(&scope, "blob.max", &max_value)
        .expect("max size is allowed");

    let too_large = json!("x".repeat(SETTINGS_VALUE_MAX_BYTES - 1));
    let len = too_large.to_string().len();
    assert_eq!(len, SETTINGS_VALUE_MAX_BYTES + 1);
    assert!(matches!(
        settings.set(&scope, "blob.too_large", &too_large),
        Err(StorageError::SettingsValueTooLarge {
            len: actual,
            max: SETTINGS_VALUE_MAX_BYTES
        }) if actual == len
    ));
    assert_eq!(
        settings.get(&scope, "blob.too_large").expect("get"),
        None,
        "rejected value must not be written"
    );
}

#[test]
fn set_requires_existing_profile_but_archived_is_allowed() {
    let db = Db::open_in_memory().expect("open in-memory db");
    let clock = FixedClock::new(1);
    let missing = Uuid::now_v7().to_string();

    let err = db
        .settings()
        .set(
            &SettingsScope::Profile(missing.clone()),
            "ui.theme",
            &json!("x"),
        )
        .expect_err("missing profile");
    assert!(matches!(
        err,
        StorageError::NotFound { entity: "profile", id } if id == missing
    ));

    let id = create_profile(&db, &clock, "Аня");
    db.profiles().archive(&id, &clock).expect("archive");
    db.settings()
        .set(&SettingsScope::Profile(id), "ui.theme", &json!("x"))
        .expect("archived profile is allowed");
}

#[test]
fn get_and_delete_do_not_require_profile() {
    let db = Db::open_in_memory().expect("open in-memory db");
    let missing = Uuid::now_v7().to_string();
    let scope = SettingsScope::Profile(missing);

    assert_eq!(db.settings().get(&scope, "ui.theme").expect("get"), None);
    assert!(!db.settings().delete(&scope, "ui.theme").expect("delete"));
}

#[test]
fn parses_global_and_canonical_uuid_scopes() {
    assert_eq!(
        SettingsScope::parse("global").expect("global"),
        SettingsScope::Global
    );

    let uuid = Uuid::now_v7().to_string();
    assert_eq!(
        SettingsScope::parse(&uuid).expect("profile"),
        SettingsScope::Profile(uuid.clone())
    );

    let upper = "550E8400-E29B-41D4-A716-446655440000";
    let simple = uuid.replace('-', "");
    let braced = format!("{{{uuid}}}");
    let urn = format!("urn:uuid:{uuid}");
    for invalid in [
        "GLOBAL",
        upper,
        simple.as_str(),
        braced.as_str(),
        urn.as_str(),
        "",
        "not-a-uuid",
    ] {
        assert!(
            matches!(
                SettingsScope::parse(invalid),
                Err(StorageError::InvalidSettingsScope { .. })
            ),
            "scope {invalid:?} must be rejected"
        );
    }
}

// --- Дополнительные проверки контракта (qa) ------------------------------------------------

#[test]
fn newer_schema_file_is_byte_identical_after_rejected_open() {
    let dir = TempDir::new();
    let path = dir.db_path();

    let newer = SCHEMA_VERSION + 1;
    let raw = Connection::open(&path).expect("open raw connection");
    raw.execute_batch(&format!(
        "CREATE TABLE future_table (x); PRAGMA user_version = {newer}"
    ))
    .expect("prepare newer file");
    drop(raw);
    let before = std::fs::read(&path).expect("read file before");

    let err = Db::open(&path).expect_err("newer schema must be rejected");
    assert!(matches!(err, StorageError::SchemaTooNew { found, .. } if found == newer));

    let after = std::fs::read(&path).expect("read file after");
    assert!(
        before == after,
        "SchemaTooNew must leave the file untouched"
    );
}

#[test]
fn update_with_partly_invalid_patch_changes_nothing() {
    let db = Db::open_in_memory().expect("open in-memory db");
    let clock = FixedClock::new(1_000);
    let id = create_profile(&db, &clock, "Аня");
    let before = db.profiles().get(&id).expect("get before");

    let patch = ProfilePatch {
        display_name: Some("Боря".to_owned()),
        avatar: Some("Not Valid".to_owned()),
        ui_level: Some(UiLevel::Senior),
    };
    let err = db
        .profiles()
        .update(&id, &patch)
        .expect_err("invalid avatar must be rejected");
    assert!(matches!(err, StorageError::InvalidAvatar { .. }));

    assert_eq!(db.profiles().get(&id).expect("get after"), before);
}

#[test]
fn empty_patch_returns_active_profile_but_not_archived() {
    let db = Db::open_in_memory().expect("open in-memory db");
    let clock = FixedClock::new(1_000);
    let active = create_profile(&db, &clock, "Аня");
    let archived = create_profile(&db, &clock, "Боря");
    db.profiles().archive(&archived, &clock).expect("archive");

    let same = db
        .profiles()
        .update(&active, &ProfilePatch::default())
        .expect("empty patch on active profile");
    assert_eq!(same, db.profiles().get(&active).expect("get active"));

    let err = db
        .profiles()
        .update(&archived, &ProfilePatch::default())
        .expect_err("empty patch on archived profile");
    assert!(matches!(
        err,
        StorageError::NotFound { entity: "profile", id } if id == archived
    ));
}

#[test]
fn settings_set_validates_key_and_size_before_profile_lookup() {
    let db = Db::open_in_memory().expect("open in-memory db");
    let missing = SettingsScope::Profile(Uuid::now_v7().to_string());
    let too_large = json!("x".repeat(SETTINGS_VALUE_MAX_BYTES));

    assert!(matches!(
        db.settings().set(&missing, "Bad Key", &too_large),
        Err(StorageError::InvalidSettingsKey { .. })
    ));
    assert!(matches!(
        db.settings().set(&missing, "ui.theme", &too_large),
        Err(StorageError::SettingsValueTooLarge { .. })
    ));
    assert!(matches!(
        db.settings().set(&missing, "ui.theme", &json!("x")),
        Err(StorageError::NotFound {
            entity: "profile",
            ..
        })
    ));
}
