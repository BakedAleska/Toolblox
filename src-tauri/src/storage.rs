//! Validated, atomic JSON persistence serialized by one application state.

use std::collections::HashSet;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::models::{Settings, StoredAccount};

/// Distinguishes temporary files written concurrently by this process.
static TEMP_SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Why local data couldn't be read or written.
#[derive(Debug)]
pub enum StorageError {
    Io(io::Error),
    /// The data failed validation. Holds a user-facing message.
    Invalid(String),
    Json(serde_json::Error),
    /// The storage lock was poisoned by a panic.
    Locked,
}

impl fmt::Display for StorageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(_) => write!(
                formatter,
                concat!(
                    app_name!(),
                    " couldn't access its local data. Is the data folder available?"
                )
            ),
            Self::Invalid(message) => formatter.write_str(message),
            Self::Json(_) => write!(
                formatter,
                concat!(
                    app_name!(),
                    " couldn't read its local data. Is the file intact?"
                )
            ),
            Self::Locked => write!(
                formatter,
                concat!(
                    app_name!(),
                    " couldn't lock its local data. Can you restart the app?"
                )
            ),
        }
    }
}

impl std::error::Error for StorageError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Json(error) => Some(error),
            Self::Invalid(_) | Self::Locked => None,
        }
    }
}

impl From<io::Error> for StorageError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<serde_json::Error> for StorageError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

/// Reads and writes `settings.json`, `accounts.json`, and `theme.css` in the data folder.
///
/// One lock serializes every read and write, so read-modify-write updates can't lose changes. It
/// covers other processes too, because Toolblox and Canary use the same folder.
pub struct Storage {
    root: PathBuf,
    gate: Mutex<()>,
}

impl Storage {
    /// Creates storage rooted at `root`. Files are created on first write.
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            gate: Mutex::new(()),
        }
    }

    /// Waits for every other read and write in this process and others. The lock ends when the
    /// result is dropped, or when the process exits.
    fn lock(&self) -> Result<(File, MutexGuard<'_, ()>), StorageError> {
        let guard = self.gate.lock().map_err(|_| StorageError::Locked)?;
        let file = self.lock_file("storage.lock")?;
        file.lock()?;
        Ok((file, guard))
    }

    /// Opens a file that's only used for locking.
    fn lock_file(&self, name: &str) -> io::Result<File> {
        fs::create_dir_all(&self.root)?;
        OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.root.join(name))
    }

    /// Makes this process the one that watches the accounts for auto-rejoin, while the result is
    /// kept. Returns `None` when another process already does.
    #[cfg(not(feature = "sparrow"))]
    pub fn claim_monitor(&self) -> Option<File> {
        let file = self.lock_file("auto-rejoin.lock").ok()?;
        file.try_lock().ok().map(|()| file)
    }

    /// Loads settings, or the defaults when none are saved.
    pub fn load_settings(&self) -> Result<Settings, StorageError> {
        let _guard = self.lock()?;
        self.load_settings_unlocked()
    }

    /// Validates and atomically replaces the saved settings.
    #[cfg(test)]
    pub fn save_settings(&self, settings: &Settings) -> Result<(), StorageError> {
        let _guard = self.lock()?;
        settings.validate().map_err(StorageError::Invalid)?;
        write_json_atomic(&self.root.join("settings.json"), settings)
    }

    /// Loads, changes, validates, and saves settings under one lock. Nothing is written when
    /// `update` fails.
    pub fn update_settings<T>(
        &self,
        update: impl FnOnce(&mut Settings) -> Result<T, StorageError>,
    ) -> Result<T, StorageError> {
        let _guard = self.lock()?;
        let mut settings = self.load_settings_unlocked()?;
        let result = update(&mut settings)?;
        settings.validate().map_err(StorageError::Invalid)?;
        write_json_atomic(&self.root.join("settings.json"), &settings)?;
        Ok(result)
    }

    /// Saves `current` as the last version that opened and returns whether it's newer than the
    /// version that opened before. The first run on this device isn't an update. Data saved before
    /// 0.4.8 has no version, so it counts as an update.
    pub fn record_version(&self, current: &semver::Version) -> Result<bool, StorageError> {
        let _guard = self.lock()?;
        let path = self.root.join("settings.json");
        let used_before = path.exists() || self.root.join("accounts.json").exists();
        let mut settings = self.load_settings_unlocked()?;
        let updated = used_before
            && settings
                .last_seen_version
                .as_deref()
                .is_none_or(|seen| semver::Version::parse(seen).is_ok_and(|seen| *current > seen));
        let current = current.to_string();
        if settings.last_seen_version.as_deref() != Some(current.as_str()) {
            settings.last_seen_version = Some(current);
            write_json_atomic(&path, &settings)?;
        }
        Ok(updated)
    }

    /// Loads the saved accounts, or none when the file doesn't exist.
    pub fn load_accounts(&self) -> Result<Vec<StoredAccount>, StorageError> {
        let _guard = self.lock()?;
        self.load_accounts_unlocked()
    }

    /// Validates and atomically replaces the saved accounts.
    #[cfg(test)]
    pub fn save_accounts(&self, accounts: &[StoredAccount]) -> Result<(), StorageError> {
        let _guard = self.lock()?;
        validate_accounts(accounts)?;
        write_json_atomic(&self.root.join("accounts.json"), accounts)
    }

    /// Loads, changes, validates, and saves accounts under one lock. Nothing is written when
    /// `update` fails.
    pub fn update_accounts<T>(
        &self,
        update: impl FnOnce(&mut Vec<StoredAccount>) -> Result<T, StorageError>,
    ) -> Result<T, StorageError> {
        let _guard = self.lock()?;
        let mut accounts = self.load_accounts_unlocked()?;
        let result = update(&mut accounts)?;
        validate_accounts(&accounts)?;
        write_json_atomic(&self.root.join("accounts.json"), &accounts)?;
        Ok(result)
    }

    /// Loads the custom theme CSS, or none when it isn't saved.
    pub fn load_theme(&self) -> Result<String, StorageError> {
        let _guard = self.lock()?;
        let path = self.root.join("theme.css");
        if !path.exists() {
            return Ok(String::new());
        }
        let css = fs::read_to_string(path)?;
        crate::theme::validate(&css).map_err(StorageError::Invalid)?;
        Ok(css)
    }

    /// Validates and atomically replaces the custom theme CSS.
    pub fn save_theme(&self, css: &str) -> Result<(), StorageError> {
        let _guard = self.lock()?;
        crate::theme::validate(css).map_err(StorageError::Invalid)?;
        write_atomic(&self.root.join("theme.css"), css.as_bytes())
    }

    /// Gives pins, account destinations, and groups saved before they were per game to the current
    /// game, once. Without a current game, they stay where they show when no game is set. Accounts
    /// keep their general values too.
    pub fn move_to_games(&self) -> Result<(), StorageError> {
        let _guard = self.lock()?;
        let mut settings = self.load_settings_unlocked()?;
        if settings.per_game {
            return Ok(());
        }
        if let Some(game) = settings.current_game().map(str::to_owned) {
            let mut accounts = self.load_accounts_unlocked()?;
            for account in &mut accounts {
                if account.pinned {
                    account.pinned_games.insert(game.clone());
                }
                if let Some(target) = account.place_id.clone() {
                    account.game_places.entry(game.clone()).or_insert(target);
                }
            }
            if !accounts.is_empty() {
                write_json_atomic(&self.root.join("accounts.json"), &accounts)?;
            }
            for group in &mut settings.groups {
                group.game.get_or_insert_with(|| game.clone());
            }
        }
        settings.per_game = true;
        write_json_atomic(&self.root.join("settings.json"), &settings)
    }

    /// Loads settings without taking the lock. Callers must hold it.
    fn load_settings_unlocked(&self) -> Result<Settings, StorageError> {
        let path = self.root.join("settings.json");
        if !path.exists() {
            return Ok(Settings::default());
        }
        let settings: Settings = read_json(&path)?;
        settings.validate().map_err(StorageError::Invalid)?;
        Ok(settings)
    }

    /// Loads accounts without taking the lock. Callers must hold it. Secret-like fields saved by
    /// older versions are removed and the file is rewritten without them.
    fn load_accounts_unlocked(&self) -> Result<Vec<StoredAccount>, StorageError> {
        let path = self.root.join("accounts.json");
        if !path.exists() {
            return Ok(Vec::new());
        }
        let mut accounts: Vec<StoredAccount> = read_json(&path)?;
        let mut scrubbed = false;
        for account in &mut accounts {
            scrubbed |= account.remove_secrets();
        }
        validate_accounts(&accounts)?;
        if scrubbed {
            write_json_atomic(&path, &accounts)?;
        }
        Ok(accounts)
    }
}

/// Validates each account and rejects duplicate IDs.
fn validate_accounts(accounts: &[StoredAccount]) -> Result<(), StorageError> {
    let mut ids = HashSet::with_capacity(accounts.len());
    for account in accounts {
        account.validate().map_err(StorageError::Invalid)?;
        if !ids.insert(account.id) {
            return Err(StorageError::Invalid(
                "The account list contains a duplicate. Can you remove and add it again?".into(),
            ));
        }
    }
    Ok(())
}

/// Parses a JSON file.
fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T, StorageError> {
    Ok(serde_json::from_reader(File::open(path)?)?)
}

/// Writes pretty-printed JSON with `write_atomic`.
fn write_json_atomic(path: &Path, value: &(impl Serialize + ?Sized)) -> Result<(), StorageError> {
    let mut contents = serde_json::to_vec_pretty(value)?;
    contents.push(b'\n');
    write_atomic(path, &contents)
}

/// Writes to a temporary file, flushes it, and moves it over `path`, so a crash leaves either
/// the old or the new file. On Unix the file is readable only by its owner.
fn write_atomic(path: &Path, contents: &[u8]) -> Result<(), StorageError> {
    let parent = path.parent().ok_or_else(|| {
        StorageError::Invalid("The local data path isn't valid. Can you restart the app?".into())
    })?;
    fs::create_dir_all(parent)?;
    let sequence = TEMP_SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let temp = parent.join(format!(
        ".{}.{}.{}.tmp",
        path.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("data"),
        std::process::id(),
        sequence
    ));

    let result = (|| {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;

            options.mode(0o600);
        }
        let mut file = options.open(&temp)?;
        file.write_all(contents)?;
        file.sync_all()?;
        replace_file(&temp, path)?;
        sync_directory(parent)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

/// Replaces `to` with `from` in one step, flushing the move to disk.
#[cfg(windows)]
pub(crate) fn replace_file(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
    };

    let from: Vec<u16> = from.as_os_str().encode_wide().chain(Some(0)).collect();
    let to: Vec<u16> = to.as_os_str().encode_wide().chain(Some(0)).collect();
    let moved = unsafe {
        MoveFileExW(
            from.as_ptr(),
            to.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if moved == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// Replaces `to` with `from` in one step.
#[cfg(not(windows))]
pub(crate) fn replace_file(from: &Path, to: &Path) -> io::Result<()> {
    fs::rename(from, to)
}

/// Flushes a directory entry change to disk.
#[cfg(unix)]
fn sync_directory(path: &Path) -> io::Result<()> {
    File::open(path)?.sync_all()
}

/// Does nothing; this platform doesn't need directory flushes.
#[cfg(not(unix))]
fn sync_directory(_path: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::thread;

    use serde_json::Map;

    use super::*;

    fn test_root(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "toolblox-{name}-{}-{}",
            std::process::id(),
            TEMP_SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ))
    }

    fn account() -> StoredAccount {
        StoredAccount {
            id: 1,
            name: "builderman".into(),
            display_name: "Builderman".into(),
            avatar_url: None,
            notes: String::new(),
            game_notes: Default::default(),
            game_places: Default::default(),
            added_at: 1.0,
            last_played_at: None,
            play_count: 0,
            widget_data: Default::default(),
            place_id: None,
            last_place_id: None,
            pinned: false,
            pinned_games: Default::default(),
            extra: Map::new(),
        }
    }

    #[test]
    fn settings_round_trip_preserves_unknown_fields() {
        let root = test_root("settings");
        let store = Storage::new(root.clone());
        let mut settings = Settings::default();
        settings.extra.insert("future_setting".into(), true.into());
        store.save_settings(&settings).unwrap();
        assert_eq!(store.load_settings().unwrap(), settings);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn record_version_reports_only_the_first_launch_after_an_update() {
        let version = |text: &str| semver::Version::parse(text).unwrap();
        let root = test_root("version");
        let store = Storage::new(root.clone());
        assert!(!store.record_version(&version("0.4.8-beta")).unwrap());
        assert!(!store.record_version(&version("0.4.8-beta")).unwrap());
        assert!(store.record_version(&version("0.4.9-beta")).unwrap());
        assert!(!store.record_version(&version("0.4.9-beta")).unwrap());
        assert!(!store.record_version(&version("0.4.8-beta")).unwrap());
        assert_eq!(
            store.load_settings().unwrap().last_seen_version.as_deref(),
            Some("0.4.8-beta")
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn record_version_treats_data_without_a_version_as_an_update() {
        let version = semver::Version::parse("0.4.8-beta").unwrap();
        let root = test_root("version-legacy");
        let store = Storage::new(root.clone());
        store.save_settings(&Settings::default()).unwrap();
        assert!(store.record_version(&version).unwrap());
        assert!(!store.record_version(&version).unwrap());
        fs::remove_dir_all(&root).unwrap();

        let store = Storage::new(root.clone());
        store.save_accounts(&[account()]).unwrap();
        assert!(store.record_version(&version).unwrap());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn updates_are_serialized_without_lost_writes() {
        let root = test_root("serialized");
        let store = Arc::new(Storage::new(root.clone()));
        store.save_accounts(&[account()]).unwrap();
        let threads: Vec<_> = (0..8)
            .map(|_| {
                let store = Arc::clone(&store);
                thread::spawn(move || {
                    store
                        .update_accounts(|accounts| {
                            accounts[0].play_count += 1;
                            Ok(())
                        })
                        .unwrap();
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        assert_eq!(store.load_accounts().unwrap()[0].play_count, 8);
        fs::remove_dir_all(root).unwrap();
    }

    /// Separate `Storage` values share only the lock file, like two editions open at once.
    #[test]
    fn editions_sharing_a_folder_lose_no_writes_and_watch_once() {
        let root = test_root("shared");
        Storage::new(root.clone())
            .save_accounts(&[account()])
            .unwrap();
        let threads: Vec<_> = (0..4)
            .map(|_| {
                let store = Storage::new(root.clone());
                thread::spawn(move || {
                    for _ in 0..5 {
                        store
                            .update_accounts(|accounts| {
                                accounts[0].play_count += 1;
                                Ok(())
                            })
                            .unwrap();
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        let store = Storage::new(root.clone());
        assert_eq!(store.load_accounts().unwrap()[0].play_count, 20);

        #[cfg(not(feature = "sparrow"))]
        {
            let first = store.claim_monitor();
            assert!(first.is_some());
            assert!(Storage::new(root.clone()).claim_monitor().is_none());
            drop(first);
            assert!(store.claim_monitor().is_some());
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn concurrent_settings_updates_keep_widget_data() {
        let root = test_root("settings-serialized");
        let store = Arc::new(Storage::new(root.clone()));
        let threads: Vec<_> = (0..8)
            .map(|index| {
                let store = Arc::clone(&store);
                thread::spawn(move || {
                    store
                        .update_settings(|settings| {
                            if index % 2 == 0 {
                                let id = format!("widget_{index}");
                                settings.widget_settings.insert(id, index.into());
                            } else {
                                settings.disabled_widgets.push(format!("widget_{index}"));
                            }
                            Ok(())
                        })
                        .unwrap();
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        let settings = store.load_settings().unwrap();
        assert_eq!(settings.widget_settings.len(), 4);
        assert_eq!(settings.disabled_widgets.len(), 4);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn existing_pins_destinations_and_groups_move_to_the_current_game_once() {
        let root = test_root("per-game");
        let store = Storage::new(root.clone());
        let mut pinned = account();
        pinned.pinned = true;
        pinned.place_id = Some("@156".into());
        let other = StoredAccount {
            id: pinned.id + 1,
            ..account()
        };
        store.save_accounts(&[pinned, other]).unwrap();
        let group = |id: &str| -> crate::models::AccountGroup {
            serde_json::from_value(serde_json::json!({ "id": id, "name": id })).unwrap()
        };
        store
            .update_settings(|settings| {
                settings.place_id = "1818".into();
                settings.groups = vec![group("old")];
                Ok(())
            })
            .unwrap();
        store.move_to_games().unwrap();
        let accounts = store.load_accounts().unwrap();
        assert!(accounts[0].pinned_games.contains("1818"));
        assert_eq!(accounts[0].destination(Some("1818")), Some("@156"));
        assert_eq!(accounts[0].destination(Some("606849621")), None);
        assert_eq!(accounts[0].destination(None), Some("@156"));
        assert!(accounts[1].pinned_games.is_empty());

        store
            .update_settings(|settings| {
                assert_eq!(settings.groups[0].game.as_deref(), Some("1818"));
                settings.place_id = "606849621".into();
                settings.groups.push(group("general"));
                Ok(())
            })
            .unwrap();
        store.move_to_games().unwrap();
        let settings = store.load_settings().unwrap();
        assert_eq!(settings.groups[1].game, None);
        assert!(
            !store.load_accounts().unwrap()[0]
                .pinned_games
                .contains("606849621")
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn theme_round_trips_and_rejects_remote_css() {
        let root = test_root("theme");
        let store = Storage::new(root.clone());
        assert_eq!(store.load_theme().unwrap(), "");
        let css = ":root.dark { --primary: #336699; }";
        store.save_theme(css).unwrap();
        assert!(
            store
                .save_theme("@import 'https://example.com/a.css';")
                .is_err()
        );
        assert_eq!(store.load_theme().unwrap(), css);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn legacy_session_fields_are_removed_on_load() {
        let root = test_root("legacy");
        fs::create_dir_all(&root).unwrap();
        let path = root.join("accounts.json");
        fs::write(
            &path,
            r#"[{"id":1,"name":"builderman","display_name":"Builderman","avatar_url":null,"added_at":1.0,"cookie":"_|WARNING:-DO-NOT-SHARE","ROBLOSECURITY":"x","note":"kept"}]"#,
        )
        .unwrap();
        let store = Storage::new(root.clone());
        let accounts = store.load_accounts().unwrap();
        assert_eq!(accounts[0].name, "builderman");
        assert_eq!(accounts[0].extra.keys().collect::<Vec<_>>(), ["note"]);
        let saved = fs::read_to_string(&path).unwrap();
        assert!(!saved.contains("WARNING") && !saved.to_lowercase().contains("security"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn invalid_data_is_rejected_before_replacing_the_file() {
        let root = test_root("validation");
        let store = Storage::new(root.clone());
        store.save_accounts(&[account()]).unwrap();
        let mut invalid = account();
        invalid.name.clear();
        assert!(store.save_accounts(&[invalid]).is_err());
        assert_eq!(store.load_accounts().unwrap()[0].name, "builderman");
        fs::remove_dir_all(root).unwrap();
    }
}
