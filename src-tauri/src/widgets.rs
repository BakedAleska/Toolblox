//! Permissioned widget manifests, signed catalogue data, and safe package installation.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Cursor, Write};
use std::path::{Component, Path};

use base64::Engine;
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use url::Url;
use uuid::Uuid;
use zip::ZipArchive;

/// Largest widget package download, in bytes.
const MAX_ARCHIVE_BYTES: usize = 20 * 1024 * 1024;
/// Largest total size of a package's extracted files, in bytes.
const MAX_EXPANDED_BYTES: u64 = 80 * 1024 * 1024;
/// Most entries a package may contain.
const MAX_FILES: usize = 2_000;

/// A widget's `widget.json`.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetManifest {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    /// Sandboxed iframe page. Optional when the widget provides `module`.
    #[serde(default)]
    pub entry: Option<String>,
    /// ES module loaded into the app window with full access to the host API.
    #[serde(default)]
    pub module: Option<String>,
    /// Sandboxed settings page, which must be `settings.html`.
    #[serde(default)]
    pub settings_entry: Option<String>,
    /// Sandboxed dashboard tile page, which must be `dashboard.html`.
    #[serde(default)]
    pub dashboard_entry: Option<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub icon: Option<String>,
    /// Image in the package shown across the top of the widget's card.
    #[serde(default)]
    pub banner: Option<String>,
    #[serde(default)]
    pub permissions: Vec<WidgetPermission>,
    /// Bare HTTPS origins the widget may fetch. Requires `network.fetch`.
    #[serde(default)]
    pub network_origins: Vec<String>,
    /// Executables under `optional-bin/` the widget may start. Requires `process.spawn`.
    #[serde(default)]
    pub processes: Vec<WidgetProcess>,
    /// Shape of the widget's own window.
    #[serde(default)]
    pub popout: PopoutShape,
    /// Keeps the widget's own window above other windows.
    #[serde(default)]
    pub popout_on_top: bool,
    /// Oldest Toolblox version the widget runs on, as SemVer.
    #[serde(default)]
    pub min_app_version: Option<String>,
}

/// Shape of a module widget's own window.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PopoutShape {
    #[default]
    Portrait,
    Landscape,
}

/// An action a widget may be granted, named as in manifests.
#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub enum WidgetPermission {
    #[serde(rename = "accounts.read.basic")]
    AccountsReadBasic,
    #[serde(rename = "widgetData.read")]
    WidgetDataRead,
    #[serde(rename = "widgetData.write")]
    WidgetDataWrite,
    #[serde(rename = "roblox.status")]
    RobloxStatus,
    #[serde(rename = "roblox.join")]
    RobloxJoin,
    #[serde(rename = "network.fetch")]
    NetworkFetch,
    #[serde(rename = "process.spawn")]
    ProcessSpawn,
}

impl WidgetPermission {
    /// Every permission. Module widgets run in the app window and receive all of them.
    pub const ALL: [WidgetPermission; 7] = [
        WidgetPermission::AccountsReadBasic,
        WidgetPermission::WidgetDataRead,
        WidgetPermission::WidgetDataWrite,
        WidgetPermission::RobloxStatus,
        WidgetPermission::RobloxJoin,
        WidgetPermission::NetworkFetch,
        WidgetPermission::ProcessSpawn,
    ];
}

/// A process a widget declares.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetProcess {
    pub id: String,
    /// Path under `optional-bin/` in the package.
    pub executable: String,
    /// The only arguments the process may be started with.
    #[serde(default)]
    pub allowed_arguments: Vec<String>,
}

/// The signed list of reviewed widgets.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalogue {
    pub schema_version: u32,
    /// Unix time the catalogue was generated.
    pub generated_at: i64,
    pub entries: Vec<CatalogueEntry>,
}

/// A widget listed in the catalogue.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueEntry {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    /// HTTPS URL of the package ZIP.
    pub archive_url: String,
    /// Hex SHA-256 the downloaded package must match.
    pub sha256: String,
    /// Permissions the package's manifest must declare exactly.
    #[serde(default)]
    pub permissions: Vec<WidgetPermission>,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub banner_url: Option<String>,
    /// Oldest Toolblox version the widget runs on, copied from its manifest.
    #[serde(default)]
    pub min_app_version: Option<String>,
}

/// This build's version.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Whether `app` is at least `minimum`. Pre-release labels are ignored, so `0.5.0` accepts
/// `0.5.0-beta`. A missing minimum accepts every version, and an invalid one accepts none.
fn meets_minimum(minimum: Option<&str>, app: &str) -> bool {
    let Some(minimum) = minimum else {
        return true;
    };
    let release = |version: &str| {
        Version::parse(version)
            .ok()
            .map(|v| (v.major, v.minor, v.patch))
    };
    matches!((release(minimum), release(app)), (Some(minimum), Some(app)) if app >= minimum)
}

/// Whether this build runs a widget that needs `minimum`. Debug builds run unreleased code, so
/// they accept every minimum.
pub fn app_supports(minimum: Option<&str>) -> bool {
    cfg!(debug_assertions) || meets_minimum(minimum, APP_VERSION)
}

/// The error for a widget that needs a newer Toolblox.
pub fn needs_newer_app(name: &str, minimum: &str) -> String {
    format!(
        "{name} needs {app} {minimum} or later. Can you update {app} first?",
        app = crate::edition::NAME
    )
}

/// A widget installed on this device.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledWidget {
    pub id: String,
    pub version: String,
    /// SHA-256 of the package it was installed from.
    pub sha256: String,
    pub manifest: WidgetManifest,
}

/// Install record written to `.installed.json` beside the manifest.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct InstalledMetadata {
    schema_version: u32,
    id: String,
    version: String,
    sha256: String,
    /// SHA-256 of `widget.json` at install time, to detect later edits.
    manifest_sha256: String,
}

impl WidgetManifest {
    /// Checks the schema version, ID, name, SemVer version, fixed entry file names, permissions,
    /// network origins, and processes.
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != 1 {
            return Err("This widget uses an unsupported manifest version.".into());
        }
        validate_widget_id(&self.id)?;
        if self.name.trim().is_empty() || self.name.chars().count() > 80 {
            return Err("The widget name must contain between 1 and 80 characters.".into());
        }
        Version::parse(&self.version).map_err(|_| "The widget version isn't valid SemVer.")?;
        if let Some(minimum) = &self.min_app_version {
            Version::parse(minimum)
                .map_err(|_| "The widget's minimum Toolblox version isn't valid SemVer.")?;
        }
        if self.entry.is_none() && self.module.is_none() {
            return Err("The widget must declare an entry page or a module.".into());
        }
        if self
            .entry
            .as_deref()
            .is_some_and(|entry| entry != "index.html")
        {
            return Err("The widget entry must be index.html.".into());
        }
        if self
            .module
            .as_deref()
            .is_some_and(|module| module != "main.js")
        {
            return Err("The widget module must be main.js.".into());
        }
        if self
            .settings_entry
            .as_deref()
            .is_some_and(|entry| entry != "settings.html")
        {
            return Err("The widget settings entry must be settings.html.".into());
        }
        if self
            .dashboard_entry
            .as_deref()
            .is_some_and(|entry| entry != "dashboard.html")
        {
            return Err("The widget dashboard entry must be dashboard.html.".into());
        }
        let permissions: HashSet<_> = self.permissions.iter().collect();
        if permissions.len() != self.permissions.len() {
            return Err("The widget manifest contains duplicate permissions.".into());
        }
        for origin in &self.network_origins {
            validate_https_origin(origin)?;
        }
        if !self.network_origins.is_empty()
            && !permissions.contains(&WidgetPermission::NetworkFetch)
        {
            return Err(
                "The widget declares network origins without network.fetch permission.".into(),
            );
        }
        let mut process_ids = HashSet::new();
        for process in &self.processes {
            validate_process_id(&process.id)?;
            validate_relative_file(&process.executable, "process executable")?;
            if !process.executable.starts_with("optional-bin/") {
                return Err("Widget processes must be located in optional-bin/.".into());
            }
            if !process_ids.insert(&process.id) {
                return Err("The widget manifest contains duplicate process IDs.".into());
            }
        }
        if !self.processes.is_empty() && !permissions.contains(&WidgetPermission::ProcessSpawn) {
            return Err("The widget declares processes without process.spawn permission.".into());
        }
        Ok(())
    }
}

impl Catalogue {
    /// Verifies the catalogue signature, then parses it and validates each entry's ID, version,
    /// checksum, permissions, and HTTPS archive URL.
    pub fn parse_verified(
        bytes: &[u8],
        signature_base64: &str,
        public_key_base64: &str,
    ) -> Result<Self, String> {
        verify_signature(bytes, signature_base64, public_key_base64)?;
        let catalogue: Self = serde_json::from_slice(bytes)
            .map_err(|_| "The widget catalogue isn't valid JSON.".to_string())?;
        if catalogue.schema_version != 1 {
            return Err("The widget catalogue version isn't supported.".into());
        }
        let mut ids = HashSet::new();
        for entry in &catalogue.entries {
            validate_widget_id(&entry.id)?;
            Version::parse(&entry.version)
                .map_err(|_| format!("Widget {} has an invalid version.", entry.id))?;
            if let Some(minimum) = &entry.min_app_version {
                Version::parse(minimum).map_err(|_| {
                    format!(
                        "Widget {} has an invalid minimum Toolblox version.",
                        entry.id
                    )
                })?;
            }
            validate_sha256(&entry.sha256)?;
            let permissions: HashSet<_> = entry.permissions.iter().collect();
            if permissions.len() != entry.permissions.len() {
                return Err(format!(
                    "Widget {} has duplicate catalogue permissions.",
                    entry.id
                ));
            }
            let url = Url::parse(&entry.archive_url)
                .map_err(|_| format!("Widget {} has an invalid archive URL.", entry.id))?;
            if url.scheme() != "https" || url.host_str().is_none() {
                return Err(format!(
                    "Widget {} must use an HTTPS archive URL.",
                    entry.id
                ));
            }
            if !ids.insert(&entry.id) {
                return Err(format!(
                    "The catalogue contains widget {} more than once.",
                    entry.id
                ));
            }
        }
        Ok(catalogue)
    }
}

/// Checks a package's size and SHA-256 against the catalogue. Returns its SHA-256.
pub fn verify_archive(archive: &[u8], expected_sha256: &str) -> Result<String, String> {
    validate_sha256(expected_sha256)?;
    if archive.len() > MAX_ARCHIVE_BYTES {
        return Err("The widget package is larger than 20 MB.".into());
    }
    let actual_sha256 = hex::encode(Sha256::digest(archive));
    if !actual_sha256.eq_ignore_ascii_case(expected_sha256) {
        return Err("The widget package checksum doesn't match the catalogue.".into());
    }
    Ok(actual_sha256)
}

/// Installs a widget package, replacing any installed version only after every check passes.
///
/// Checks the size and SHA-256, extracts into a staging folder with path, count, size, and
/// symlink limits, requires the manifest's ID, version, and permissions to match the catalogue,
/// and requires every declared file to exist. The previous version is restored if the swap fails.
pub fn install_archive(
    archive: &[u8],
    expected_id: &str,
    expected_version: &str,
    expected_sha256: &str,
    expected_permissions: &[WidgetPermission],
    widgets_root: &Path,
) -> Result<InstalledWidget, String> {
    validate_widget_id(expected_id)?;
    let actual_sha256 = verify_archive(archive, expected_sha256)?;

    fs::create_dir_all(widgets_root)
        .map_err(|_| "Couldn't create the widget directory. Is it writable?".to_string())?;
    let nonce = Uuid::new_v4();
    let staging = widgets_root.join(format!(".{expected_id}-install-{nonce}"));
    let backup = widgets_root.join(format!(".{expected_id}-backup-{nonce}"));
    let destination = widgets_root.join(expected_id);
    fs::create_dir(&staging)
        .map_err(|_| "Couldn't create the widget staging directory. Is it writable?".to_string())?;

    let result = extract_archive(archive, &staging).and_then(|_| {
        let manifest = read_manifest(&staging)?;
        if manifest.id != expected_id {
            return Err("The widget package ID doesn't match the catalogue.".into());
        }
        if manifest.version != expected_version {
            return Err("The widget package version doesn't match the catalogue.".into());
        }
        if let Some(minimum) = manifest
            .min_app_version
            .as_deref()
            .filter(|minimum| !app_supports(Some(minimum)))
        {
            return Err(needs_newer_app(&manifest.name, minimum));
        }
        if manifest.permissions.iter().collect::<HashSet<_>>()
            != expected_permissions.iter().collect::<HashSet<_>>()
        {
            return Err("The widget permissions don't match the catalogue.".into());
        }
        for entry in [
            manifest.entry.as_deref(),
            manifest.module.as_deref(),
            manifest.settings_entry.as_deref(),
            manifest.dashboard_entry.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            if !staging.join(entry).is_file() {
                return Err(format!("The widget package doesn't contain {entry}."));
            }
        }
        for process in &manifest.processes {
            if !staging.join(&process.executable).is_file() {
                return Err(format!("Widget process {} is missing.", process.id));
            }
        }
        write_installed_metadata(&staging, &manifest, &actual_sha256)?;
        replace_atomically(&staging, &destination, &backup)?;
        Ok(InstalledWidget {
            id: manifest.id.clone(),
            version: manifest.version.clone(),
            sha256: actual_sha256,
            manifest,
        })
    });

    if staging.exists() {
        let _ = fs::remove_dir_all(&staging);
    }
    if result.is_ok() && backup.exists() {
        let _ = fs::remove_dir_all(&backup);
    }
    result
}

/// Reads every installed widget, sorted by ID. Hidden folders, such as staging folders, are
/// skipped, and each unreadable widget yields an error.
pub fn discover_installed(widgets_root: &Path) -> Vec<Result<InstalledWidget, String>> {
    let Ok(entries) = fs::read_dir(widgets_root) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || !entry.path().is_dir() {
            continue;
        }
        found.push(
            read_installed(&entry.path())
                .map_err(|error| format!("Widget {name} couldn't load: {error}")),
        );
    }
    found.sort_by(|left, right| {
        let left_id = left.as_ref().map(|widget| widget.id.as_str()).unwrap_or("");
        let right_id = right
            .as_ref()
            .map(|widget| widget.id.as_str())
            .unwrap_or("");
        left_id.cmp(right_id)
    });
    found
}

/// The Hello, world! example widget, compiled into development builds only.
#[cfg(debug_assertions)]
const EXAMPLE_WIDGET: [(&str, &[u8]); 4] = [
    (
        "widget.json",
        include_bytes!("../../examples/hello_world/widget.json"),
    ),
    (
        "main.js",
        include_bytes!("../../examples/hello_world/main.js"),
    ),
    (
        "banner.gif",
        include_bytes!("../../examples/hello_world/banner.gif"),
    ),
    (
        "LICENSE",
        include_bytes!("../../examples/hello_world/LICENSE"),
    ),
];

/// Adds the example widget to the widgets folder once. A hidden marker file records that it was
/// added, so an uninstalled example stays uninstalled and an edited copy is never replaced.
/// Development builds only.
#[cfg(debug_assertions)]
pub fn add_example_widget(widgets_root: &Path) -> Result<(), String> {
    let marker = widgets_root.join(".example-added");
    let target = widgets_root.join("hello_world");
    if marker.exists() {
        return Ok(());
    }
    if !target.exists() {
        fs::create_dir_all(&target)
            .map_err(|_| "Couldn't create the example widget folder.".to_string())?;
        for (name, contents) in EXAMPLE_WIDGET {
            fs::write(target.join(name), contents)
                .map_err(|_| format!("Couldn't write the example widget's {name}."))?;
        }
    }
    fs::write(marker, "").map_err(|_| "Couldn't record the example widget.".to_string())
}

/// The working tree's `widgets/` and `examples/` folders, which development builds list as
/// their catalogue.
#[cfg(debug_assertions)]
pub const LOCAL_CATALOGUE: [&str; 2] = [
    concat!(env!("CARGO_MANIFEST_DIR"), "/../widgets"),
    concat!(env!("CARGO_MANIFEST_DIR"), "/../examples"),
];

/// Builds an unsigned catalogue from the widget folders in `roots`, packaging each one in memory
/// so installs run the same checks as catalogue packages. Missing folders list no widgets.
/// Development builds only.
#[cfg(debug_assertions)]
pub fn local_catalogue(roots: &[&Path]) -> Result<Catalogue, String> {
    let mut folders: Vec<_> = roots
        .iter()
        .filter_map(|root| fs::read_dir(root).ok())
        .flat_map(|entries| entries.flatten())
        .filter(|entry| {
            entry.path().is_dir() && !entry.file_name().to_string_lossy().starts_with('.')
        })
        .map(|entry| entry.path())
        .collect();
    folders.sort();
    let mut entries: Vec<CatalogueEntry> = Vec::new();
    for folder in folders {
        let name = folder
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let manifest = read_manifest(&folder).map_err(|error| format!("Widget {name}: {error}"))?;
        if manifest.id != name {
            return Err(format!(
                "Widget {name}: the manifest ID must match its folder name."
            ));
        }
        if entries.iter().any(|entry| entry.id == name) {
            return Err(format!(
                "The catalogue contains widget {name} more than once."
            ));
        }
        let archive = package_folder(&folder)?;
        let icon_url = local_image_url(&folder, manifest.icon.as_deref());
        let banner_url = local_image_url(&folder, manifest.banner.as_deref());
        entries.push(CatalogueEntry {
            id: manifest.id,
            name: manifest.name,
            version: manifest.version,
            description: manifest.description,
            archive_url: Url::from_directory_path(&folder)
                .map_err(|_| format!("Widget {name}: the folder path isn't absolute."))?
                .to_string(),
            sha256: hex::encode(Sha256::digest(&archive)),
            permissions: manifest.permissions,
            icon_url,
            banner_url,
            min_app_version: manifest.min_app_version,
        });
    }
    Ok(Catalogue {
        schema_version: 1,
        generated_at: 0,
        entries,
    })
}

/// Builds the local catalogue, or returns `None` when no widget folder changed since the last
/// successful build. `last` keeps that build's fingerprint between calls. Packaging every widget
/// takes over a second in an unoptimized build. Development builds only.
#[cfg(debug_assertions)]
pub fn changed_local_catalogue(
    roots: &[&Path],
    last: &mut Option<Vec<u64>>,
) -> Result<Option<Catalogue>, String> {
    let current: Vec<_> = roots.iter().map(|root| folder_fingerprint(root)).collect();
    if last.as_ref() == Some(&current) {
        return Ok(None);
    }
    *last = None;
    let catalogue = local_catalogue(roots)?;
    *last = Some(current);
    Ok(Some(catalogue))
}

/// A `data:` URL for an image inside a widget folder, or `None` when the path leaves the folder,
/// isn't a supported image type, or can't be read. Development builds only.
#[cfg(debug_assertions)]
fn local_image_url(folder: &Path, path: Option<&str>) -> Option<String> {
    let path = path?;
    validate_relative_file(path, "image").ok()?;
    let file = folder.join(path).canonicalize().ok()?;
    if !file.starts_with(folder.canonicalize().ok()?) {
        return None;
    }
    let content_type = match file.extension()?.to_str()? {
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => return None,
    };
    let bytes = fs::read(&file).ok()?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    Some(format!("data:{content_type};base64,{encoded}"))
}

/// Packages a widget folder as a ZIP, skipping hidden files and rejecting symbolic links.
/// Development builds only.
#[cfg(debug_assertions)]
pub fn package_folder(folder: &Path) -> Result<Vec<u8>, String> {
    fn collect(folder: &Path, files: &mut Vec<std::path::PathBuf>) -> Result<(), String> {
        let entries =
            fs::read_dir(folder).map_err(|_| "Couldn't read a widget folder.".to_string())?;
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            let kind = entry
                .file_type()
                .map_err(|_| "Couldn't read a widget file.".to_string())?;
            if kind.is_symlink() {
                return Err("The widget folder contains a symbolic link.".into());
            }
            if kind.is_dir() {
                collect(&entry.path(), files)?;
            } else {
                files.push(entry.path());
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    collect(folder, &mut files)?;
    files.sort();
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for file in files {
        let name = file
            .strip_prefix(folder)
            .map_err(|_| "Couldn't read a widget file.".to_string())?
            .to_string_lossy()
            .replace('\\', "/");
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        #[cfg(unix)]
        let options = {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&file)
                .map_err(|_| "Couldn't read a widget file.".to_string())?
                .permissions()
                .mode();
            options.unix_permissions(mode & 0o777)
        };
        zip.start_file(name, options)
            .and_then(|()| {
                fs::read(&file)
                    .and_then(|bytes| zip.write_all(&bytes))
                    .map_err(Into::into)
            })
            .map_err(|_| "Couldn't package a widget file.".to_string())?;
    }
    zip.finish()
        .map(Cursor::into_inner)
        .map_err(|_| "Couldn't package the widget.".to_string())
}

/// A cheap fingerprint of a folder's files: their paths, sizes, and modification times, skipping
/// hidden ones. Development builds only.
#[cfg(debug_assertions)]
pub fn folder_fingerprint(folder: &Path) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    fn visit(folder: &Path, hasher: &mut DefaultHasher) {
        let Ok(entries) = fs::read_dir(folder) else {
            return;
        };
        let mut entries: Vec<_> = entries
            .flatten()
            .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
            .collect();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            entry.file_name().hash(hasher);
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            if metadata.is_dir() {
                visit(&entry.path(), hasher);
            } else {
                metadata.len().hash(hasher);
                metadata.modified().ok().hash(hasher);
            }
        }
    }
    let mut hasher = DefaultHasher::new();
    visit(folder, &mut hasher);
    hasher.finish()
}

/// Packages a working-tree widget folder and installs it, with the same checks as a catalogue
/// package, when the package differs from `installed_sha256`. Calls `before_install` first.
/// Returns whether it installed. Development builds only.
#[cfg(debug_assertions)]
pub fn reinstall_from_folder(
    folder: &Path,
    installed_sha256: &str,
    widgets_root: &Path,
    before_install: impl FnOnce(),
) -> Result<bool, String> {
    let manifest = read_manifest(folder)?;
    let archive = package_folder(folder)?;
    let sha256 = hex::encode(Sha256::digest(&archive));
    if sha256 == installed_sha256 {
        return Ok(false);
    }
    before_install();
    install_archive(
        &archive,
        &manifest.id,
        &manifest.version,
        &sha256,
        &manifest.permissions,
        widgets_root,
    )?;
    Ok(true)
}

/// Removes an installed widget's folder. A missing widget succeeds.
pub fn uninstall_widget(widget_id: &str, widgets_root: &Path) -> Result<(), String> {
    validate_widget_id(widget_id)?;
    let target = widgets_root.join(widget_id);
    if !target.exists() {
        return Ok(());
    }
    fs::remove_dir_all(target)
        .map_err(|_| "Couldn't remove the widget. Is a widget process still running?".to_string())
}

/// Extracts a ZIP into `staging`, rejecting unsafe or duplicate paths, symlinks, too many
/// entries, and oversized content.
fn extract_archive(archive: &[u8], staging: &Path) -> Result<(), String> {
    let mut zip = ZipArchive::new(Cursor::new(archive))
        .map_err(|_| "The widget package isn't a valid ZIP archive.".to_string())?;
    if zip.len() > MAX_FILES {
        return Err("The widget package contains too many files.".into());
    }
    let mut names = HashSet::new();
    let mut expanded = 0_u64;
    for index in 0..zip.len() {
        let mut item = zip
            .by_index(index)
            .map_err(|_| "Couldn't read the widget package.".to_string())?;
        let enclosed = item
            .enclosed_name()
            .ok_or_else(|| "The widget package contains an unsafe path.".to_string())?
            .to_path_buf();
        validate_archive_path(&enclosed)?;
        let normalized = enclosed.to_string_lossy().replace('\\', "/");
        if !names.insert(normalized) {
            return Err("The widget package contains duplicate paths.".into());
        }
        if item
            .unix_mode()
            .is_some_and(|mode| mode & 0o170000 == 0o120000)
        {
            return Err("The widget package contains a symbolic link.".into());
        }
        expanded = expanded
            .checked_add(item.size())
            .ok_or_else(|| "The widget package is too large when extracted.".to_string())?;
        if expanded > MAX_EXPANDED_BYTES {
            return Err("The widget package is too large when extracted.".into());
        }
        let output = staging.join(&enclosed);
        if item.is_dir() {
            fs::create_dir_all(&output)
                .map_err(|_| "Couldn't create a widget package directory.".to_string())?;
            continue;
        }
        if let Some(parent) = output.parent() {
            fs::create_dir_all(parent)
                .map_err(|_| "Couldn't create a widget package directory.".to_string())?;
        }
        let mut file = File::create(&output)
            .map_err(|_| "Couldn't create a widget package file.".to_string())?;
        std::io::copy(&mut item, &mut file)
            .map_err(|_| "Couldn't extract the widget package.".to_string())?;
        file.sync_all()
            .map_err(|_| "Couldn't save the widget package.".to_string())?;
        #[cfg(unix)]
        if let Some(mode) = item.unix_mode() {
            use std::os::unix::fs::PermissionsExt;

            fs::set_permissions(&output, fs::Permissions::from_mode(mode & 0o777))
                .map_err(|_| "Couldn't set widget package permissions.".to_string())?;
        }
    }
    Ok(())
}

/// Reads and validates `widget.json`, which may be at most 128 KB.
fn read_manifest(root: &Path) -> Result<WidgetManifest, String> {
    let bytes = fs::read(root.join("widget.json"))
        .map_err(|_| "The widget package doesn't contain widget.json.".to_string())?;
    if bytes.len() > 128 * 1024 {
        return Err("The widget manifest is too large.".into());
    }
    let manifest: WidgetManifest = serde_json::from_slice(&bytes)
        .map_err(|_| "The widget manifest isn't valid JSON.".to_string())?;
    manifest.validate()?;
    Ok(manifest)
}

/// Reads an installed widget and checks its install record, including that `widget.json`
/// hasn't changed since install. Debug builds accept widgets without a record.
fn read_installed(root: &Path) -> Result<InstalledWidget, String> {
    let manifest = read_manifest(root)?;
    let metadata_bytes = match fs::read(root.join(".installed.json")) {
        Ok(bytes) => bytes,
        Err(_) if cfg!(debug_assertions) => {
            return Ok(InstalledWidget {
                id: manifest.id.clone(),
                version: manifest.version.clone(),
                sha256: "0".repeat(64),
                manifest,
            });
        }
        Err(_) => {
            return Err(format!(
                "Widget {} is missing install metadata.",
                manifest.id
            ));
        }
    };
    let metadata: InstalledMetadata = serde_json::from_slice(&metadata_bytes)
        .map_err(|_| format!("Widget {} has invalid install metadata.", manifest.id))?;
    if metadata.schema_version != 1
        || metadata.id != manifest.id
        || metadata.version != manifest.version
    {
        return Err(format!(
            "Widget {} has inconsistent install metadata.",
            manifest.id
        ));
    }
    validate_sha256(&metadata.sha256)?;
    validate_sha256(&metadata.manifest_sha256)?;
    let manifest_bytes = fs::read(root.join("widget.json"))
        .map_err(|_| format!("Widget {} is missing widget.json.", manifest.id))?;
    if hex::encode(Sha256::digest(&manifest_bytes)) != metadata.manifest_sha256 {
        return Err(format!(
            "Widget {} has a modified manifest. Can you reinstall it from the catalogue?",
            manifest.id
        ));
    }
    Ok(InstalledWidget {
        id: manifest.id.clone(),
        version: manifest.version.clone(),
        sha256: metadata.sha256,
        manifest,
    })
}

/// Writes `.installed.json` for a staged widget.
fn write_installed_metadata(
    root: &Path,
    manifest: &WidgetManifest,
    sha256: &str,
) -> Result<(), String> {
    let metadata = InstalledMetadata {
        schema_version: 1,
        id: manifest.id.clone(),
        version: manifest.version.clone(),
        sha256: sha256.to_owned(),
        manifest_sha256: hex::encode(Sha256::digest(
            fs::read(root.join("widget.json"))
                .map_err(|_| "Couldn't read widget.json after installation.".to_string())?,
        )),
    };
    let bytes = serde_json::to_vec_pretty(&metadata)
        .map_err(|_| "Couldn't encode widget install metadata.".to_string())?;
    let path = root.join(".installed.json");
    let mut file =
        File::create(path).map_err(|_| "Couldn't create widget install metadata.".to_string())?;
    file.write_all(&bytes)
        .and_then(|_| file.sync_all())
        .map_err(|_| "Couldn't save widget install metadata.".to_string())
}

/// Moves `staging` to `destination`, keeping the old folder in `backup` and restoring it if
/// the move fails.
fn replace_atomically(staging: &Path, destination: &Path, backup: &Path) -> Result<(), String> {
    if destination.exists() {
        fs::rename(destination, backup)
            .map_err(|_| "Couldn't prepare the installed widget for replacement.".to_string())?;
    }
    if let Err(error) = fs::rename(staging, destination) {
        if backup.exists() {
            let _ = fs::rename(backup, destination);
        }
        return Err(format!("Couldn't activate the widget package: {error}"));
    }
    Ok(())
}

/// Verifies a base64 Ed25519 signature with a base64 raw 32-byte public key.
fn verify_signature(
    bytes: &[u8],
    signature_base64: &str,
    public_key_base64: &str,
) -> Result<(), String> {
    let decoder = base64::engine::general_purpose::STANDARD;
    let key_bytes = decoder
        .decode(public_key_base64)
        .map_err(|_| "The catalogue public key isn't valid.".to_string())?;
    let signature_bytes = decoder
        .decode(signature_base64)
        .map_err(|_| "The catalogue signature isn't valid.".to_string())?;
    let key_array: [u8; 32] = key_bytes
        .try_into()
        .map_err(|_| "The catalogue public key has the wrong length.".to_string())?;
    let signature = Signature::from_slice(&signature_bytes)
        .map_err(|_| "The catalogue signature has the wrong length.".to_string())?;
    let key = VerifyingKey::from_bytes(&key_array)
        .map_err(|_| "The catalogue public key isn't valid.".to_string())?;
    key.verify(bytes, &signature)
        .map_err(|_| "The widget catalogue signature couldn't be verified.".to_string())
}

/// Accepts IDs of 1 to 64 lowercase letters, digits, and underscores.
pub(crate) fn validate_widget_id(value: &str) -> Result<(), String> {
    if value.is_empty()
        || value.len() > 64
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    {
        return Err(
            "Widget IDs may contain only lowercase letters, numbers, and underscores.".into(),
        );
    }
    Ok(())
}

/// Accepts IDs of 1 to 64 ASCII letters, digits, `_`, and `-`.
fn validate_process_id(value: &str) -> Result<(), String> {
    if value.is_empty()
        || value.len() > 64
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    {
        return Err("Widget process IDs contain unsupported characters.".into());
    }
    Ok(())
}

/// Requires a non-empty relative path that doesn't leave the package.
fn validate_relative_file(value: &str, label: &str) -> Result<(), String> {
    let path = Path::new(value);
    if value.is_empty()
        || path.is_absolute()
        || path.components().any(|part| {
            matches!(
                part,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err(format!("The widget {label} path isn't safe."));
    }
    Ok(())
}

/// Rejects archive paths with parent, root, or drive components.
fn validate_archive_path(path: &Path) -> Result<(), String> {
    if path.components().any(|part| {
        matches!(
            part,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    }) {
        return Err("The widget package contains an unsafe path.".into());
    }
    Ok(())
}

/// Accepts bare HTTPS origins, such as `https://example.com`, without a path, query, or
/// credentials.
fn validate_https_origin(value: &str) -> Result<(), String> {
    let url = Url::parse(value).map_err(|_| "A widget network origin isn't valid.".to_string())?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("Widget network origins must be bare HTTPS origins.".into());
    }
    Ok(())
}

/// Requires 64 hex characters.
fn validate_sha256(value: &str) -> Result<(), String> {
    if value.len() != 64 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("A widget checksum isn't a valid SHA-256 value.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use std::io::Write;
    use tempfile::tempdir;
    use zip::write::SimpleFileOptions;

    fn manifest() -> WidgetManifest {
        WidgetManifest {
            schema_version: 1,
            id: "example_widget".into(),
            name: "Example Widget".into(),
            version: "1.0.0".into(),
            entry: Some("index.html".into()),
            module: None,
            settings_entry: None,
            dashboard_entry: None,
            description: String::new(),
            icon: None,
            banner: None,
            permissions: vec![WidgetPermission::WidgetDataRead],
            network_origins: Vec::new(),
            processes: Vec::new(),
            popout: PopoutShape::Portrait,
            popout_on_top: false,
            min_app_version: None,
        }
    }

    #[test]
    fn minimum_app_version_ignores_pre_release_labels() {
        assert!(meets_minimum(None, "0.4.5-beta"));
        assert!(meets_minimum(Some("0.4.5"), "0.4.5-beta"));
        assert!(meets_minimum(Some("0.4.5-beta"), "0.4.6-beta"));
        assert!(meets_minimum(Some("0.4.6"), "1.0.0"));
        assert!(!meets_minimum(Some("0.4.6"), "0.4.5-beta"));
        assert!(!meets_minimum(Some("0.5.0"), "0.4.9"));
        assert!(!meets_minimum(Some("not a version"), "0.4.5"));
    }

    #[test]
    fn manifest_rejects_an_invalid_minimum_app_version() {
        let mut value = manifest();
        value.min_app_version = Some("0.4.6".into());
        assert!(value.validate().is_ok());
        value.min_app_version = Some("next".into());
        assert!(value.validate().is_err());
    }

    #[test]
    fn manifest_popout_defaults_to_portrait_and_rejects_unknown_shapes() {
        let mut value = serde_json::to_value(manifest()).unwrap();
        value.as_object_mut().unwrap().remove("popout");
        let parsed: WidgetManifest = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(parsed.popout, PopoutShape::Portrait);
        value["popout"] = "landscape".into();
        let parsed: WidgetManifest = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(parsed.popout, PopoutShape::Landscape);
        value["popout"] = "square".into();
        assert!(serde_json::from_value::<WidgetManifest>(value).is_err());
    }

    #[test]
    fn manifest_needs_a_page_or_a_module_with_fixed_names() {
        let mut module_only = manifest();
        module_only.entry = None;
        module_only.module = Some("main.js".into());
        assert!(module_only.validate().is_ok());
        let mut neither = module_only.clone();
        neither.module = None;
        assert!(neither.validate().is_err());
        let mut renamed = module_only.clone();
        renamed.module = Some("../main.js".into());
        assert!(renamed.validate().is_err());
    }

    fn archive(files: &[(&str, &[u8])]) -> Vec<u8> {
        let cursor = Cursor::new(Vec::new());
        let mut writer = zip::ZipWriter::new(cursor);
        for (name, contents) in files {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(contents).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    #[test]
    fn manifest_rejects_undeclared_network_access() {
        let mut value = manifest();
        value.network_origins = vec!["https://example.com".into()];
        assert!(value.validate().is_err());
    }

    #[test]
    fn signed_catalogue_requires_exact_bytes() {
        let signing_key = SigningKey::from_bytes(&[7_u8; 32]);
        let bytes = br#"{"schemaVersion":1,"generatedAt":1,"entries":[]}"#;
        let signature = signing_key.sign(bytes);
        let encoder = base64::engine::general_purpose::STANDARD;
        let parsed = Catalogue::parse_verified(
            bytes,
            &encoder.encode(signature.to_bytes()),
            &encoder.encode(signing_key.verifying_key().to_bytes()),
        );
        assert!(parsed.is_ok());
        assert!(
            Catalogue::parse_verified(
                b"{}",
                &encoder.encode(signature.to_bytes()),
                &encoder.encode(signing_key.verifying_key().to_bytes()),
            )
            .is_err()
        );
    }

    #[test]
    fn install_verifies_then_replaces() {
        let root = tempdir().unwrap();
        let manifest_bytes = serde_json::to_vec(&manifest()).unwrap();
        let bytes = archive(&[
            ("widget.json", &manifest_bytes),
            ("index.html", b"<main>Example</main>"),
        ]);
        let checksum = hex::encode(Sha256::digest(&bytes));
        let installed = install_archive(
            &bytes,
            "example_widget",
            "1.0.0",
            &checksum,
            &[WidgetPermission::WidgetDataRead],
            root.path(),
        )
        .unwrap();
        assert_eq!(installed.version, "1.0.0");
        assert!(root.path().join("example_widget/index.html").is_file());
    }

    #[test]
    fn install_rejects_checksum_mismatch_before_extraction() {
        let root = tempdir().unwrap();
        let error = install_archive(
            &[],
            "example_widget",
            "1.0.0",
            &"0".repeat(64),
            &[],
            root.path(),
        )
        .unwrap_err();
        assert!(error.contains("checksum"));
        assert!(!root.path().join("example_widget").exists());
    }

    #[test]
    fn install_rejects_manifest_version_mismatch() {
        let root = tempdir().unwrap();
        let manifest_bytes = serde_json::to_vec(&manifest()).unwrap();
        let bytes = archive(&[
            ("widget.json", &manifest_bytes),
            ("index.html", b"<main>Example</main>"),
        ]);
        let checksum = hex::encode(Sha256::digest(&bytes));
        let error = install_archive(
            &bytes,
            "example_widget",
            "2.0.0",
            &checksum,
            &[WidgetPermission::WidgetDataRead],
            root.path(),
        )
        .unwrap_err();
        assert!(error.contains("version"));
        assert!(!root.path().join("example_widget").exists());
    }

    #[cfg(debug_assertions)]
    #[test]
    fn local_image_url_stays_inside_the_widget_folder() {
        let root = tempdir().unwrap();
        let folder = root.path().join("widget");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("banner.png"), b"png").unwrap();
        fs::write(folder.join("notes.txt"), b"text").unwrap();
        fs::write(root.path().join("outside.png"), b"png").unwrap();
        assert_eq!(
            local_image_url(&folder, Some("banner.png")).as_deref(),
            Some("data:image/png;base64,cG5n")
        );
        assert_eq!(local_image_url(&folder, Some("../outside.png")), None);
        assert_eq!(local_image_url(&folder, Some("notes.txt")), None);
        assert_eq!(local_image_url(&folder, Some("missing.png")), None);
        assert_eq!(local_image_url(&folder, None), None);
    }

    #[cfg(debug_assertions)]
    #[test]
    fn local_catalogue_packages_install_with_catalogue_checks() {
        let root = tempdir().unwrap();
        add_example_widget(root.path()).unwrap();
        let catalogue = local_catalogue(&[root.path()]).unwrap();
        let entry = &catalogue.entries[0];
        assert_eq!(entry.id, "hello_world");
        assert!(
            entry
                .banner_url
                .as_deref()
                .is_some_and(|url| url.starts_with("data:image/gif;base64,"))
        );
        let folder = Url::parse(&entry.archive_url)
            .unwrap()
            .to_file_path()
            .unwrap();
        let archive = package_folder(&folder).unwrap();
        let installed = tempdir().unwrap();
        install_archive(
            &archive,
            &entry.id,
            &entry.version,
            &entry.sha256,
            &entry.permissions,
            installed.path(),
        )
        .unwrap();
        assert!(discover_installed(installed.path())[0].is_ok());

        fs::rename(root.path().join("hello_world"), root.path().join("renamed")).unwrap();
        assert!(
            local_catalogue(&[root.path()])
                .unwrap_err()
                .contains("folder name")
        );
        assert!(
            local_catalogue(&[&root.path().join("missing")])
                .unwrap()
                .entries
                .is_empty()
        );
    }

    #[cfg(debug_assertions)]
    #[test]
    fn local_catalogue_rebuilds_for_new_edited_and_invalid_widgets() {
        let root = tempdir().unwrap();
        let roots = [root.path()];
        let mut last = None;
        let empty = changed_local_catalogue(&roots, &mut last).unwrap();
        assert!(empty.unwrap().entries.is_empty());

        add_example_widget(root.path()).unwrap();
        let added = changed_local_catalogue(&roots, &mut last).unwrap().unwrap();
        assert_eq!(added.entries.len(), 1);
        assert!(
            changed_local_catalogue(&roots, &mut last)
                .unwrap()
                .is_none()
        );

        fs::write(root.path().join("hello_world/main.js"), "edited").unwrap();
        let edited = changed_local_catalogue(&roots, &mut last).unwrap().unwrap();
        assert_ne!(edited.entries[0].sha256, added.entries[0].sha256);

        fs::write(root.path().join("hello_world/widget.json"), "{").unwrap();
        assert!(changed_local_catalogue(&roots, &mut last).is_err());
        assert!(changed_local_catalogue(&roots, &mut last).is_err());
    }

    #[cfg(debug_assertions)]
    #[test]
    fn example_widget_is_added_once_and_never_replaces_an_edited_copy() {
        let root = tempdir().unwrap();
        add_example_widget(root.path()).unwrap();
        let installed = discover_installed(root.path());
        assert_eq!(
            installed.len(),
            1,
            "the marker file is hidden from discovery"
        );
        assert_eq!(installed[0].as_ref().unwrap().id, "hello_world");

        let module = root.path().join("hello_world/main.js");
        fs::write(&module, "export function activate() {}").unwrap();
        fs::remove_file(root.path().join(".example-added")).unwrap();
        add_example_widget(root.path()).unwrap();
        assert_eq!(
            fs::read_to_string(module).unwrap(),
            "export function activate() {}"
        );

        uninstall_widget("hello_world", root.path()).unwrap();
        add_example_widget(root.path()).unwrap();
        assert!(!root.path().join("hello_world").exists());
    }

    #[test]
    fn discovery_rejects_a_modified_installed_manifest() {
        let root = tempdir().unwrap();
        let manifest_bytes = serde_json::to_vec(&manifest()).unwrap();
        let bytes = archive(&[
            ("widget.json", &manifest_bytes),
            ("index.html", b"<main>Example</main>"),
        ]);
        let checksum = hex::encode(Sha256::digest(&bytes));
        install_archive(
            &bytes,
            "example_widget",
            "1.0.0",
            &checksum,
            &[WidgetPermission::WidgetDataRead],
            root.path(),
        )
        .unwrap();
        let mut changed = manifest();
        changed.name = "Changed".into();
        fs::write(
            root.path().join("example_widget/widget.json"),
            serde_json::to_vec(&changed).unwrap(),
        )
        .unwrap();
        let error = discover_installed(root.path()).remove(0).unwrap_err();
        assert!(error.contains("modified manifest"));
    }

    #[cfg(debug_assertions)]
    #[test]
    fn working_tree_changes_reinstall_only_when_the_package_differs() {
        let source = tempfile::tempdir().unwrap();
        let installed = tempfile::tempdir().unwrap();
        let folder = source.path().join("sample");
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("widget.json"),
            r#"{"schemaVersion":1,"id":"sample","name":"Sample","version":"1.0.0","module":"main.js"}"#,
        )
        .unwrap();
        fs::write(folder.join("main.js"), "export function activate() {}").unwrap();
        let before = folder_fingerprint(&folder);
        assert!(reinstall_from_folder(&folder, "", installed.path(), || {}).unwrap());
        let sha256 = discover_installed(installed.path())[0]
            .as_ref()
            .unwrap()
            .sha256
            .clone();
        assert!(!reinstall_from_folder(&folder, &sha256, installed.path(), || panic!()).unwrap());

        fs::write(
            folder.join("main.js"),
            "export function activate() { return 1; }",
        )
        .unwrap();
        assert_ne!(folder_fingerprint(&folder), before);
        let mut stopped = false;
        assert!(
            reinstall_from_folder(&folder, &sha256, installed.path(), || stopped = true).unwrap()
        );
        assert!(stopped);
        assert!(
            fs::read_to_string(installed.path().join("sample/main.js"))
                .unwrap()
                .contains("return 1")
        );
    }
}
