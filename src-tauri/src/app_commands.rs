//! Tauri command boundary and frontend-safe application state.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::models::Settings;
use crate::storage::{Storage, StorageError};
use crate::widget_process::WidgetProcessManager;
use crate::widgets::{Catalogue, CatalogueEntry, InstalledWidget};

/// Shared state for commands, managed by Tauri.
pub struct Runtime {
    pub storage: Arc<Storage>,
    #[cfg(not(feature = "sparrow"))]
    pub credentials: Arc<crate::credentials::OsCredentialStore>,
    pub client: reqwest::Client,
    /// The edition's own folder. Accounts, settings, and the theme are in `storage`, which Canary
    /// shares with Toolblox.
    pub data_root: PathBuf,
    pub widgets_root: PathBuf,
    /// The verified widget catalogue, once loaded.
    pub catalogue: Mutex<Option<Catalogue>>,
    /// Why the catalogue couldn't be loaded, shown on the Widgets screen.
    pub catalogue_error: Mutex<Option<String>>,
    /// When the catalogue was last requested, successfully or not.
    pub catalogue_checked: Mutex<Option<std::time::Instant>>,
    pub processes: Arc<Mutex<WidgetProcessManager>>,
    /// Active widget frame sessions.
    pub widget_sessions: Mutex<crate::widget_ipc::WidgetSessions>,
    /// Bundled helper that closes Roblox's singleton handles, when installed.
    pub multi_instance_helper: Option<PathBuf>,
    /// Roblox processes the helper already handled.
    pub cleared_roblox_pids: Mutex<std::collections::HashSet<u32>>,
    /// Accounts whose session Roblox no longer accepts, or that have no stored session.
    #[cfg(not(feature = "sparrow"))]
    pub expired_sessions: Mutex<std::collections::HashSet<u64>>,
    /// Bumped to stop joins in progress. Each join stops once it differs from the value it
    /// started with.
    #[cfg(not(feature = "sparrow"))]
    pub join_generation: std::sync::atomic::AtomicU64,
    /// Accounts whose join in progress is skipped. A join clears its own accounts when it starts.
    #[cfg(not(feature = "sparrow"))]
    pub cancelled_joins: Mutex<std::collections::HashSet<u64>>,
    /// Widget modules and frames stay unloaded for this session.
    pub safe_mode: bool,
    /// Set when this launch is the first since an update, until the interface takes it.
    pub updated: std::sync::atomic::AtomicBool,
}

/// The settings the interface reads and edits.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsDto {
    sidebar_position: crate::models::SidebarPosition,
    theme_mode: crate::models::ThemeMode,
    show_avatars: bool,
    compact_mode: bool,
    sort_order: crate::models::SortOrder,
    place_id: String,
    multi_instance: bool,
    auto_rejoin: bool,
    open_on_launch: bool,
    run_in_background: bool,
    #[serde(default)]
    ask_destination: bool,
    minimize_on_join: bool,
    notify_on_drop: bool,
    always_on_top: bool,
    show_animations: bool,
    ignore_reduced_motion: bool,
    #[serde(default)]
    reduce_toasts: bool,
    #[serde(default)]
    friends_source: crate::models::FriendsSource,
    #[serde(default)]
    widgets_open_installed: bool,
    #[serde(default)]
    groups: Vec<crate::models::AccountGroup>,
    #[serde(default)]
    tags: Vec<crate::models::AccountTag>,
    #[serde(default)]
    notes: Vec<crate::models::Note>,
    #[serde(default)]
    account_orders: BTreeMap<String, Vec<i64>>,
}

impl From<&Settings> for SettingsDto {
    fn from(settings: &Settings) -> Self {
        Self {
            sidebar_position: settings.sidebar_pos.clone(),
            theme_mode: settings.theme_mode.clone(),
            show_avatars: settings.show_avatars,
            compact_mode: settings.compact_mode,
            sort_order: settings.sort_order.clone(),
            place_id: settings.place_id.clone(),
            multi_instance: settings.multi_instance,
            auto_rejoin: settings.auto_rejoin,
            open_on_launch: settings.open_on_launch,
            run_in_background: settings.run_in_background,
            ask_destination: settings.ask_destination,
            minimize_on_join: settings.minimize_on_join,
            notify_on_drop: settings.notify_on_drop,
            always_on_top: settings.always_on_top,
            show_animations: settings.show_animations,
            ignore_reduced_motion: settings.ignore_reduced_motion,
            reduce_toasts: settings.reduce_toasts,
            friends_source: settings.friends_source,
            widgets_open_installed: settings.widgets_open_installed,
            groups: settings.groups.clone(),
            tags: settings.tags.clone(),
            notes: settings.notes.clone(),
            account_orders: settings.account_orders.clone(),
        }
    }
}

impl SettingsDto {
    /// Writes these settings over `stored` and returns the values they replaced. Widget data,
    /// disabled widgets, and the places in the recent list aren't replaced.
    fn apply(self, stored: &mut Settings) -> Self {
        let previous = Self::from(&*stored);
        stored.sidebar_pos = self.sidebar_position;
        stored.theme_mode = self.theme_mode;
        stored.show_avatars = self.show_avatars;
        stored.compact_mode = self.compact_mode;
        stored.sort_order = self.sort_order;
        stored.place_id = self.place_id;
        stored.multi_instance = self.multi_instance;
        stored.auto_rejoin = self.auto_rejoin;
        stored.open_on_launch = self.open_on_launch;
        stored.run_in_background = self.run_in_background;
        stored.ask_destination = self.ask_destination;
        stored.minimize_on_join = self.minimize_on_join;
        stored.notify_on_drop = self.notify_on_drop;
        stored.always_on_top = self.always_on_top;
        stored.show_animations = self.show_animations;
        stored.ignore_reduced_motion = self.ignore_reduced_motion;
        stored.reduce_toasts = self.reduce_toasts;
        stored.friends_source = self.friends_source;
        stored.widgets_open_installed = self.widgets_open_installed;
        stored.groups = self.groups;
        stored.tags = self.tags;
        stored.notes = self.notes;
        stored.account_orders = self.account_orders;
        stored
            .recent_places
            .truncate(crate::models::RECENT_PLACES_LIMIT);
        previous
    }
}

/// An installed widget, as shown in the interface.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetSummary {
    id: String,
    name: String,
    description: String,
    icon: Option<String>,
    logo_url: Option<String>,
    banner_url: Option<String>,
    enabled: bool,
    version: String,
    available_version: Option<String>,
    permissions: Vec<crate::widgets::WidgetPermission>,
    /// Permissions of the newer catalogue version, when one is available.
    available_permissions: Option<Vec<crate::widgets::WidgetPermission>>,
    /// Toolblox version the newer catalogue version needs, when this build is older.
    available_needs_app: Option<String>,
    has_settings: bool,
    has_dashboard_tile: bool,
    has_page_frame: bool,
    module_url: Option<String>,
    host_url: String,
}

/// A catalogue widget that isn't installed.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueSummary {
    id: String,
    name: String,
    description: String,
    version: String,
    logo_url: Option<String>,
    banner_url: Option<String>,
    permissions: Vec<crate::widgets::WidgetPermission>,
    /// Oldest Toolblox version the widget runs on.
    min_app_version: Option<String>,
    /// Whether this build meets `min_app_version`.
    supported: bool,
}

/// Everything the interface needs to render, without secrets.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStateDto {
    version: &'static str,
    /// `toolblox`, `sparrow`, or `canary`.
    edition: &'static str,
    /// `canary` in the Canary edition, otherwise `stable`.
    channel: &'static str,
    platform: &'static str,
    widgets_path: String,
    /// Folder holding the log files, or empty when logging didn't start.
    logs_path: String,
    #[cfg(not(feature = "sparrow"))]
    accounts: Vec<crate::account_commands::AccountView>,
    /// Always empty: this edition has no account manager.
    #[cfg(feature = "sparrow")]
    accounts: [(); 0],
    installed_widgets: Vec<WidgetSummary>,
    widget_errors: Vec<String>,
    catalogue: Vec<CatalogueSummary>,
    catalogue_error: Option<String>,
    settings: SettingsDto,
    recent_places: Vec<crate::models::RecentPlace>,
    safe_mode: bool,
    /// IDs of widgets open in their own window.
    popouts: Vec<String>,
}

/// Converts an error to the message returned to the interface.
pub(crate) fn command_error(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// Reads a response body, failing with `too_large` once it exceeds `maximum` bytes.
pub(crate) async fn read_response_limited(
    mut response: reqwest::Response,
    maximum: usize,
    too_large: &'static str,
    read_error: &'static str,
) -> Result<Vec<u8>, String> {
    if response
        .content_length()
        .is_some_and(|length| length > maximum as u64)
    {
        return Err(too_large.into());
    }
    let mut bytes = Vec::with_capacity(
        response
            .content_length()
            .unwrap_or_default()
            .min(maximum as u64) as usize,
    );
    while let Some(chunk) = response.chunk().await.map_err(|_| read_error.to_string())? {
        if bytes.len().saturating_add(chunk.len()) > maximum {
            return Err(too_large.into());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

/// Summarizes installed widgets, noting newer catalogue versions.
fn installed_widgets(runtime: &Runtime, settings: &Settings) -> Vec<WidgetSummary> {
    let catalogue_entries: HashMap<_, _> = runtime
        .catalogue
        .lock()
        .ok()
        .and_then(|value| value.clone())
        .map(|catalogue| {
            catalogue
                .entries
                .into_iter()
                .map(|entry| (entry.id.clone(), entry))
                .collect()
        })
        .unwrap_or_default();
    crate::widgets::discover_installed(&runtime.widgets_root)
        .into_iter()
        .filter_map(Result::ok)
        .map(|widget| widget_summary(widget, settings, &catalogue_entries))
        .collect()
}

/// Summarizes one installed widget.
fn widget_summary(
    widget: InstalledWidget,
    settings: &Settings,
    catalogue_entries: &HashMap<String, crate::widgets::CatalogueEntry>,
) -> WidgetSummary {
    let id = widget.id;
    let available = catalogue_entries.get(&id).filter(|entry| {
        semver::Version::parse(&entry.version)
            .ok()
            .zip(semver::Version::parse(&widget.version).ok())
            .is_some_and(|(available, installed)| available > installed)
    });
    WidgetSummary {
        name: widget.manifest.name,
        description: widget.manifest.description,
        logo_url: widget
            .manifest
            .icon
            .as_deref()
            .map(|icon| widget_asset_url(&id, icon)),
        banner_url: widget
            .manifest
            .banner
            .as_deref()
            .map(|banner| widget_asset_url(&id, banner)),
        icon: widget.manifest.icon,
        enabled: !settings.disabled_widgets.contains(&id),
        available_version: available.map(|entry| entry.version.clone()),
        permissions: widget.manifest.permissions.clone(),
        available_permissions: available.map(|entry| entry.permissions.clone()),
        available_needs_app: available
            .and_then(|entry| entry.min_app_version.clone())
            .filter(|minimum| !crate::widgets::app_supports(Some(minimum))),
        has_settings: widget.manifest.settings_entry.is_some(),
        has_dashboard_tile: widget.manifest.dashboard_entry.is_some(),
        has_page_frame: widget.manifest.entry.is_some(),
        module_url: widget
            .manifest
            .module
            .as_deref()
            .map(|module| module_url(&id, module, &widget.sha256, &widget.version)),
        host_url: widget_asset_url(&id, "index.html"),
        version: widget.version,
        id,
    }
}

/// Returns whether this launch is the first since an update. Only the first call returns true.
#[tauri::command]
pub fn take_updated(runtime: State<'_, Runtime>) -> bool {
    runtime
        .updated
        .swap(false, std::sync::atomic::Ordering::Relaxed)
}

/// How long a loaded catalogue is used before the next state request checks for newer widgets.
const CATALOGUE_FRESH: std::time::Duration = std::time::Duration::from_secs(10 * 60);
/// How soon a failed catalogue download is retried, such as when Toolblox starts before the
/// network is up.
const CATALOGUE_RETRY: std::time::Duration = std::time::Duration::from_secs(30);

/// Whether the catalogue should be requested again.
fn catalogue_due(
    checked: Option<std::time::Instant>,
    failed: bool,
    now: std::time::Instant,
) -> bool {
    let wait = if failed {
        CATALOGUE_RETRY
    } else {
        CATALOGUE_FRESH
    };
    checked.is_none_or(|at| now.saturating_duration_since(at) >= wait)
}

/// Records a catalogue check when one is due. Returns whether this is the first check.
fn claim_catalogue_check(runtime: &Runtime) -> Option<bool> {
    let failed = runtime
        .catalogue_error
        .lock()
        .is_ok_and(|error| error.is_some());
    let mut checked = runtime.catalogue_checked.lock().ok()?;
    let now = std::time::Instant::now();
    if !catalogue_due(*checked, failed, now) {
        return None;
    }
    let first = checked.is_none();
    *checked = Some(now);
    Some(first)
}

/// Returns the full interface state. The first call waits for the catalogue; later calls recheck
/// it in the background when it's stale and announce `WIDGETS_CHANGED` once it loads.
/// Development builds without a catalogue URL rebuild it when the working tree changed.
#[tauri::command]
pub async fn get_app_state(
    app: AppHandle,
    runtime: State<'_, Runtime>,
) -> Result<AppStateDto, String> {
    if cfg!(debug_assertions) && option_env!("TOOLBLOX_CATALOGUE_URL").is_none() {
        let _ = refresh_catalogue_data(&runtime).await;
    } else if let Some(first) = claim_catalogue_check(&runtime) {
        if first {
            let _ = refresh_catalogue_data(&runtime).await;
        } else {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                if refresh_catalogue_data(&app.state::<Runtime>())
                    .await
                    .is_ok()
                {
                    let _ = app.emit(WIDGETS_CHANGED, ());
                }
            });
        }
    }
    let settings = runtime.storage.load_settings().map_err(command_error)?;
    #[cfg(not(feature = "sparrow"))]
    let settings = crate::account_commands::name_recent_places(&runtime, settings).await;
    #[cfg(not(feature = "sparrow"))]
    let accounts = runtime.storage.load_accounts().map_err(command_error)?;
    let catalogue = runtime
        .catalogue
        .lock()
        .map_err(|_| "The widget catalogue is busy. Can you try again?".to_string())?
        .clone()
        .map(|catalogue| {
            catalogue
                .entries
                .into_iter()
                .filter(|entry| !runtime.widgets_root.join(&entry.id).exists())
                .map(|entry| CatalogueSummary {
                    id: entry.id,
                    name: entry.name,
                    description: entry.description,
                    version: entry.version,
                    logo_url: entry.icon_url,
                    banner_url: entry.banner_url,
                    permissions: entry.permissions,
                    supported: crate::widgets::app_supports(entry.min_app_version.as_deref()),
                    min_app_version: entry.min_app_version,
                })
                .collect()
        })
        .unwrap_or_default();
    let catalogue_error = runtime
        .catalogue_error
        .lock()
        .ok()
        .and_then(|value| value.clone());
    let widget_errors = crate::widgets::discover_installed(&runtime.widgets_root)
        .into_iter()
        .filter_map(Result::err)
        .collect();
    Ok(AppStateDto {
        version: env!("CARGO_PKG_VERSION"),
        edition: crate::edition::ID,
        channel: if cfg!(feature = "canary") {
            "canary"
        } else {
            "stable"
        },
        platform: if cfg!(target_os = "macos") {
            "macos"
        } else {
            "windows"
        },
        widgets_path: runtime.widgets_root.display().to_string(),
        logs_path: crate::logs::directory()
            .map(|path| path.display().to_string())
            .unwrap_or_default(),
        #[cfg(not(feature = "sparrow"))]
        accounts: crate::account_commands::account_views(&runtime, &accounts).await,
        #[cfg(feature = "sparrow")]
        accounts: [],
        installed_widgets: installed_widgets(&runtime, &settings),
        widget_errors,
        catalogue,
        catalogue_error,
        recent_places: settings
            .recent_places
            .iter()
            .take(crate::models::RECENT_PLACES_LIMIT)
            .cloned()
            .collect(),
        safe_mode: runtime.safe_mode,
        popouts: open_popouts(&app, None),
        settings: SettingsDto::from(&settings),
    })
}

/// Validates and saves settings, applies always on top, and changes launch at login. The submitted
/// settings are restored if launch at login can't be changed. A new default place joins the recent
/// list when Roblox confirms it within `RECENT_PLACE_TIMEOUT`; the save succeeds either way.
#[tauri::command]
pub async fn save_settings(
    app: AppHandle,
    mut settings: SettingsDto,
    runtime: State<'_, Runtime>,
) -> Result<(), String> {
    #[cfg(not(feature = "sparrow"))]
    if !settings.place_id.trim().is_empty() {
        settings.place_id = crate::roblox::parse_join_target(&settings.place_id)
            .map_err(command_error)?
            .to_string();
    } else {
        settings.place_id.clear();
    }
    #[cfg(feature = "sparrow")]
    settings.place_id.clear();
    let saved = settings.clone();
    let previous = runtime
        .storage
        .update_settings(|stored| Ok(settings.apply(stored)))
        .map_err(command_error)?;
    if saved.always_on_top != previous.always_on_top
        && let Some(window) = app.get_webview_window(crate::lifecycle::MAIN_WINDOW_LABEL)
    {
        let _ = window.set_always_on_top(saved.always_on_top);
    }
    let result = if saved.open_on_launch == previous.open_on_launch {
        Ok(())
    } else {
        crate::lifecycle::set_autostart(&app, saved.open_on_launch)
    };
    if let Err(error) = result {
        log::warn!("Launch at startup couldn't be changed: {error}");
        let _ = runtime.storage.update_settings(|stored| {
            previous.apply(stored);
            Ok(())
        });
        return Err(
            "The startup setting couldn't be changed. Does the operating system allow startup apps?".into(),
        );
    }
    #[cfg(all(windows, feature = "sparrow"))]
    if saved.multi_instance != previous.multi_instance {
        crate::multi_instance::wake_keeper();
    }
    #[cfg(not(feature = "sparrow"))]
    if saved.place_id != previous.place_id {
        crate::account_commands::remember_default_place(&runtime, &saved.place_id).await;
    }
    Ok(())
}

/// Returns a widget's entry in the verified catalogue.
fn catalogue_entry(runtime: &Runtime, widget_id: &str) -> Result<CatalogueEntry, String> {
    runtime
        .catalogue
        .lock()
        .map_err(|_| "The widget catalogue is busy. Can you try again?".to_string())?
        .as_ref()
        .and_then(|catalogue| catalogue.entries.iter().find(|entry| entry.id == widget_id))
        .cloned()
        .ok_or_else(|| "The widget isn't in the verified catalogue. Can you refresh it?".into())
}

/// Downloads a catalogue entry's package. Development builds package local catalogue folders
/// instead.
async fn download_package(entry: &CatalogueEntry, runtime: &Runtime) -> Result<Vec<u8>, String> {
    #[cfg(debug_assertions)]
    if let Ok(folder) = url::Url::parse(&entry.archive_url)
        .map_err(|_| ())
        .and_then(|url| url.to_file_path())
    {
        return crate::widgets::package_folder(&folder);
    }
    let response = runtime
        .client
        .get(&entry.archive_url)
        .send()
        .await
        .map_err(|_| {
            "The widget package couldn't be downloaded. Is the connection working?".to_string()
        })?;
    if !response.status().is_success() {
        return Err(format!(
            "The widget package download returned status {}. Can you try again?",
            response.status().as_u16()
        ));
    }
    read_response_limited(
        response,
        20 * 1024 * 1024,
        "The widget package is larger than 20 MB. Can you report this widget?",
        "The widget package couldn't be read. Can you try again?",
    )
    .await
}

/// Downloads a widget from the verified catalogue and checks its size and checksum, without
/// changing the installed version.
async fn download_catalogue_widget(
    widget_id: &str,
    runtime: &Runtime,
) -> Result<(CatalogueEntry, Vec<u8>), String> {
    let entry = catalogue_entry(runtime, widget_id)?;
    if let Some(minimum) = entry
        .min_app_version
        .as_deref()
        .filter(|minimum| !crate::widgets::app_supports(Some(minimum)))
    {
        return Err(crate::widgets::needs_newer_app(&entry.name, minimum));
    }
    let bytes = download_package(&entry, runtime).await?;
    crate::widgets::verify_archive(&bytes, &entry.sha256)
        .inspect_err(|error| log_install_failure(&entry, error))?;
    Ok((entry, bytes))
}

/// Logs why a catalogue widget wasn't installed.
fn log_install_failure(entry: &CatalogueEntry, error: &str) {
    log::warn!(
        "Widget {} {} wasn't installed: {error}",
        entry.id,
        entry.version
    );
}

/// Installs a package returned by `download_catalogue_widget`.
fn install_package(entry: &CatalogueEntry, bytes: &[u8], runtime: &Runtime) -> Result<(), String> {
    crate::widgets::install_archive(
        bytes,
        &entry.id,
        &entry.version,
        &entry.sha256,
        &entry.permissions,
        &runtime.widgets_root,
    )
    .inspect_err(|error| log_install_failure(entry, error))?;
    log::info!("Installed widget {} {}", entry.id, entry.version);
    Ok(())
}

/// Installs a catalogue widget that isn't installed yet.
#[tauri::command]
pub async fn install_widget(widget_id: String, runtime: State<'_, Runtime>) -> Result<(), String> {
    if find_installed_widget(&runtime, &widget_id).is_ok() {
        return Err("The widget is already installed. Can you update it instead?".into());
    }
    let (entry, bytes) = download_catalogue_widget(&widget_id, &runtime).await?;
    install_package(&entry, &bytes, &runtime)
}

/// Downloads a widget's newer catalogue version, then closes its window, stops its processes, and
/// installs it. A failed download leaves the widget running.
#[tauri::command]
pub async fn update_widget(
    app: AppHandle,
    widget_id: String,
    runtime: State<'_, Runtime>,
) -> Result<(), String> {
    let installed = find_installed_widget(&runtime, &widget_id)?;
    let entry = catalogue_entry(&runtime, &widget_id)?;
    let installed_version = semver::Version::parse(&installed.version).map_err(|_| {
        "The installed widget version isn't valid. Can you reinstall it?".to_string()
    })?;
    let available_version = semver::Version::parse(&entry.version)
        .map_err(|_| "The catalogue widget version isn't valid. Can you refresh it?".to_string())?;
    if available_version <= installed_version {
        return Err(
            "The catalogue doesn't contain a newer widget version. Can you refresh it?".into(),
        );
    }
    let (entry, bytes) = download_catalogue_widget(&widget_id, &runtime).await?;
    close_popout(&app, &widget_id);
    runtime
        .processes
        .lock()
        .map_err(|_| "The widget process manager is busy. Can you try again?".to_string())?
        .stop_widget(&widget_id);
    install_package(&entry, &bytes, &runtime)
}

/// Stops a widget's processes, removes it, and clears its settings. Runs off the main thread,
/// because stopping a process can take seconds.
#[tauri::command(async)]
pub fn uninstall_widget(
    app: AppHandle,
    widget_id: String,
    runtime: State<'_, Runtime>,
) -> Result<(), String> {
    close_popout(&app, &widget_id);
    runtime
        .processes
        .lock()
        .map_err(|_| "The widget process manager is busy. Can you try again?".to_string())?
        .stop_widget(&widget_id);
    crate::widgets::uninstall_widget(&widget_id, &runtime.widgets_root)?;
    log::info!("Uninstalled widget {widget_id}");
    runtime
        .storage
        .update_settings(|settings| {
            settings.disabled_widgets.retain(|id| id != &widget_id);
            settings.widget_settings.remove(&widget_id);
            Ok(())
        })
        .map_err(command_error)
}

/// Turns an installed widget on or off, stopping its processes when turned off. Runs off the main
/// thread, because stopping a process can take seconds. The process manager stays locked until the
/// setting is saved, so overlapping calls finish one at a time.
#[tauri::command(async)]
pub fn set_widget_enabled(
    app: AppHandle,
    widget_id: String,
    enabled: bool,
    runtime: State<'_, Runtime>,
) -> Result<(), String> {
    if !runtime.widgets_root.join(&widget_id).is_dir() {
        return Err("The widget isn't installed. Can you refresh the list?".into());
    }
    log::info!(
        "{} widget {widget_id}",
        if enabled { "Enabled" } else { "Disabled" }
    );
    if !enabled {
        close_popout(&app, &widget_id);
    }
    let mut processes = runtime
        .processes
        .lock()
        .map_err(|_| "The widget process manager is busy. Can you try again?".to_string())?;
    if !enabled {
        processes.stop_widget(&widget_id);
    }
    runtime
        .storage
        .update_settings(|settings| {
            settings.disabled_widgets.retain(|id| id != &widget_id);
            if !enabled {
                settings.disabled_widgets.push(widget_id);
            }
            Ok(())
        })
        .map_err(command_error)
}

/// Loads the widget catalogue again.
#[tauri::command]
pub async fn retry_catalogue(runtime: State<'_, Runtime>) -> Result<(), String> {
    refresh_catalogue_data(&runtime).await
}

/// Base URL for installed widget assets. Windows WebView2 serves custom schemes over HTTP.
#[cfg(windows)]
const WIDGET_ORIGIN: &str = "http://widget.localhost";
/// Base URL for installed widget assets.
#[cfg(not(windows))]
const WIDGET_ORIGIN: &str = "widget://localhost";

/// Returns the URL of a file in an installed widget.
fn widget_asset_url(widget_id: &str, path: &str) -> String {
    format!("{WIDGET_ORIGIN}/{widget_id}/{path}")
}

/// A module's URL, tagged with the installed package's hash, or its version when no install record
/// exists. The page keeps each imported module by URL until it reloads, so a reinstall or update
/// needs a new URL to load the new code.
fn module_url(widget_id: &str, module: &str, sha256: &str, version: &str) -> String {
    let tag = sha256.get(..16).unwrap_or(version);
    format!("{}?v={tag}", widget_asset_url(widget_id, module))
}

/// Downloads and verifies the signed widget catalogue, recording any error for the interface.
/// Debug builds without a catalogue URL list the widgets in the working tree.
async fn refresh_catalogue_data(runtime: &Runtime) -> Result<(), String> {
    let Some(url) = option_env!("TOOLBLOX_CATALOGUE_URL") else {
        #[cfg(debug_assertions)]
        {
            /// Fingerprint of the last local build, locked until its catalogue is stored.
            static LAST_BUILD: Mutex<Option<Vec<u64>>> = Mutex::new(None);
            let mut last = LAST_BUILD
                .lock()
                .map_err(|_| "The widget catalogue is busy. Can you try again?".to_string())?;
            let catalogue = match crate::widgets::changed_local_catalogue(
                &crate::widgets::LOCAL_CATALOGUE.map(std::path::Path::new),
                &mut last,
            ) {
                Ok(Some(catalogue)) => catalogue,
                Ok(None) => return Ok(()),
                Err(error) => return set_catalogue_error(runtime, &error),
            };
            *runtime
                .catalogue
                .lock()
                .map_err(|_| "The widget catalogue is busy. Can you try again?".to_string())? =
                Some(catalogue);
            *runtime
                .catalogue_error
                .lock()
                .map_err(|_| "The widget catalogue is busy. Can you try again?".to_string())? =
                None;
            return Ok(());
        }
        #[cfg(not(debug_assertions))]
        return set_catalogue_error(
            runtime,
            concat!(
                "This build doesn't have a widget catalogue endpoint. Can you reinstall ",
                app_name!(),
                "?"
            ),
        );
    };
    let Some(public_key) = option_env!("TOOLBLOX_CATALOGUE_PUBLIC_KEY") else {
        return set_catalogue_error(
            runtime,
            concat!(
                "This build doesn't have a widget catalogue key. Can you reinstall ",
                app_name!(),
                "?"
            ),
        );
    };
    if !url.starts_with("https://") {
        return set_catalogue_error(
            runtime,
            concat!(
                "The widget catalogue endpoint isn't secure. Can you reinstall ",
                app_name!(),
                "?"
            ),
        );
    }
    let result = async {
        let response = runtime.client.get(url).send().await.map_err(|_| {
            "The widget catalogue couldn't be downloaded. Is the connection working?".to_string()
        })?;
        if !response.status().is_success() {
            return Err(format!(
                "The widget catalogue returned status {}. Can you try again?",
                response.status().as_u16()
            ));
        }
        let bytes = read_response_limited(
            response,
            1024 * 1024,
            "The widget catalogue is larger than 1 MB. Can you try again later?",
            "The widget catalogue couldn't be read. Can you try again?",
        )
        .await?;
        let signature = runtime
            .client
            .get(format!("{url}.sig"))
            .send()
            .await
            .map_err(|_| {
                "The widget catalogue signature couldn't be downloaded. Is the connection working?"
                    .to_string()
            })?;
        if !signature.status().is_success() {
            return Err(
                "The widget catalogue signature isn't available. Can you try again later?".into(),
            );
        }
        let signature = read_response_limited(
            signature,
            8 * 1024,
            "The widget catalogue signature is larger than expected. Can you try again later?",
            "The widget catalogue signature couldn't be read. Can you try again?",
        )
        .await?;
        let signature = String::from_utf8(signature).map_err(|_| {
            "The widget catalogue signature isn't valid text. Can you try again later?".to_string()
        })?;
        Catalogue::parse_verified(&bytes, &signature, public_key)
    }
    .await;
    match result {
        Ok(catalogue) => {
            *runtime
                .catalogue
                .lock()
                .map_err(|_| "The widget catalogue is busy. Can you try again?".to_string())? =
                Some(catalogue);
            *runtime
                .catalogue_error
                .lock()
                .map_err(|_| "The widget catalogue is busy. Can you try again?".to_string())? =
                None;
            Ok(())
        }
        Err(error) => set_catalogue_error(runtime, &error),
    }
}

/// Records a catalogue error and returns it. A catalogue that already loaded stays in use, so a
/// failed recheck doesn't hide it.
fn set_catalogue_error(runtime: &Runtime, error: &str) -> Result<(), String> {
    log::warn!("Widget catalogue unavailable: {error}");
    if runtime
        .catalogue
        .lock()
        .is_ok_and(|catalogue| catalogue.is_some())
    {
        return Err(error.to_owned());
    }
    *runtime
        .catalogue_error
        .lock()
        .map_err(|_| "The widget catalogue is busy. Can you try again?".to_string())? =
        Some(error.to_owned());
    Err(error.to_owned())
}

/// A widget surface to load and the session ID its requests must carry.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetHostSession {
    session_id: String,
    url: String,
}

/// Returns an installed widget by ID.
fn find_installed_widget(runtime: &Runtime, widget_id: &str) -> Result<InstalledWidget, String> {
    crate::widgets::discover_installed(&runtime.widgets_root)
        .into_iter()
        .filter_map(Result::ok)
        .find(|widget| widget.id == widget_id)
        .ok_or_else(|| "The widget isn't installed. Can you refresh the list?".into())
}

/// Starts a session for a widget surface: `main`, `settings`, `dashboard`, or `module`.
///
/// Frame surfaces get the manifest's permissions. Module sessions get every permission because
/// modules run in the app window. Fails in safe mode and for disabled widgets.
#[tauri::command]
pub fn open_widget(
    widget_id: String,
    surface: Option<String>,
    runtime: State<'_, Runtime>,
) -> Result<WidgetHostSession, String> {
    let settings = runtime.storage.load_settings().map_err(command_error)?;
    if runtime.safe_mode {
        return Err(concat!(
            "Widgets are off in safe mode. Can you restart ",
            app_name!(),
            " normally?"
        )
        .into());
    }
    if settings.disabled_widgets.contains(&widget_id) {
        return Err("The widget is disabled. Can you enable it first?".into());
    }
    let widget = find_installed_widget(&runtime, &widget_id)?;
    let permissions = widget.manifest.permissions.clone();
    let entry = match surface.as_deref().unwrap_or("main") {
        "main" => widget
            .manifest
            .entry
            .as_deref()
            .ok_or_else(|| "The widget doesn't provide a page.".to_string())?,
        "module" => {
            let module = widget
                .manifest
                .module
                .as_deref()
                .ok_or_else(|| "The widget doesn't provide a module.".to_string())?;
            return Ok(WidgetHostSession {
                session_id: insert_widget_session(
                    &runtime,
                    &widget_id,
                    crate::widgets::WidgetPermission::ALL.to_vec(),
                )?,
                url: widget_asset_url(&widget_id, module),
            });
        }
        "settings" => widget
            .manifest
            .settings_entry
            .as_deref()
            .ok_or_else(|| "The widget doesn't provide a settings view.".to_string())?,
        "dashboard" => widget
            .manifest
            .dashboard_entry
            .as_deref()
            .ok_or_else(|| "The widget doesn't provide a dashboard view.".to_string())?,
        _ => return Err("The widget surface isn't supported.".into()),
    };
    Ok(WidgetHostSession {
        session_id: insert_widget_session(&runtime, &widget_id, permissions)?,
        url: widget_asset_url(&widget_id, entry),
    })
}

/// Registers a widget session with a random ID.
fn insert_widget_session(
    runtime: &Runtime,
    widget_id: &str,
    permissions: Vec<crate::widgets::WidgetPermission>,
) -> Result<String, String> {
    let session_id = uuid::Uuid::new_v4().to_string();
    runtime
        .widget_sessions
        .lock()
        .map_err(|_| "The widget session manager is busy. Can you try again?".to_string())?
        .insert(
            session_id.clone(),
            crate::widget_ipc::WidgetSession::new(widget_id.to_string(), permissions),
        );
    Ok(session_id)
}

/// Largest value a widget can keep in its own store.
const MAX_WIDGET_STORE_BYTES: usize = 1024 * 1024;

/// Reads the free-form JSON value a widget keeps for itself.
#[tauri::command]
pub fn get_widget_store(widget_id: String, runtime: State<'_, Runtime>) -> Result<Value, String> {
    find_installed_widget(&runtime, &widget_id)?;
    let settings = runtime.storage.load_settings().map_err(command_error)?;
    Ok(settings
        .widget_settings
        .get(&widget_id)
        .cloned()
        .unwrap_or(Value::Null))
}

/// Replaces the free-form JSON value a widget keeps for itself.
#[tauri::command]
pub fn set_widget_store(
    widget_id: String,
    value: Value,
    runtime: State<'_, Runtime>,
) -> Result<(), String> {
    find_installed_widget(&runtime, &widget_id)?;
    let size = serde_json::to_vec(&value)
        .map_err(|_| "The widget data isn't valid JSON.".to_string())?
        .len();
    if size > MAX_WIDGET_STORE_BYTES {
        return Err("The widget data is larger than 1 MB. Can the widget store less?".into());
    }
    runtime
        .storage
        .update_settings(|settings| {
            if value.is_null() {
                settings.widget_settings.remove(&widget_id);
            } else {
                settings.widget_settings.insert(widget_id.clone(), value);
            }
            Ok(())
        })
        .map_err(command_error)
}

/// Restarts Toolblox after the usual exit cleanup, optionally without loading any widgets for the
/// next session.
#[tauri::command]
pub fn restart_app(app: AppHandle, safe_mode: bool, runtime: State<'_, Runtime>) {
    crate::set_safe_mode_marker(&runtime.data_root, safe_mode);
    app.request_restart();
}

/// The default window size in logical pixels, from `tauri.conf.json`. Snapping keeps its shape.
const DEFAULT_WINDOW: (f64, f64) = (900.0, 500.0);
/// The minimum window size in logical pixels, from `tauri.conf.json`.
const MIN_WINDOW: (f64, f64) = (720.0, 480.0);
const MIN_WINDOW_HEIGHT: f64 = MIN_WINDOW.1;
/// The mini window's width, and the range of heights it can grow to, in logical pixels.
const MINI_WINDOW_WIDTH: f64 = 280.0;
const MINI_WINDOW_HEIGHTS: (f64, f64) = (40.0, 420.0);

/// The mini window's size for a requested `height`, kept within its range.
pub(crate) fn mini_window_size(height: f64) -> (f64, f64) {
    let height = if height.is_finite() {
        height
    } else {
        MINI_WINDOW_HEIGHTS.0
    };
    (
        MINI_WINDOW_WIDTH,
        height
            .clamp(MINI_WINDOW_HEIGHTS.0, MINI_WINDOW_HEIGHTS.1)
            .round(),
    )
}

/// The size with the default aspect ratio for a window `width` wide, at least the minimum height,
/// and shrunk to fit `available`.
pub(crate) fn snapped_window_size(width: f64, available: (f64, f64)) -> (f64, f64) {
    let ratio = DEFAULT_WINDOW.0 / DEFAULT_WINDOW.1;
    let height = (width / ratio).max(MIN_WINDOW_HEIGHT);
    let width = height * ratio;
    let fit = (available.0 / width).min(available.1 / height).min(1.0);
    ((width * fit).round(), (height * fit).round())
}

/// Leaves fullscreen or maximized and resizes the main window to the default aspect ratio,
/// keeping its width where it fits on the screen.
#[tauri::command]
pub fn snap_window(app: AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window(crate::lifecycle::MAIN_WINDOW_LABEL)
        .ok_or(concat!(
            "The ",
            app_name!(),
            " window wasn't found. Does restarting ",
            app_name!(),
            " help?"
        ))?;
    if window.is_fullscreen().map_err(command_error)? {
        window.set_fullscreen(false).map_err(command_error)?;
    }
    if window.is_maximized().map_err(command_error)? {
        window.unmaximize().map_err(command_error)?;
    }
    let scale = window.scale_factor().map_err(command_error)?;
    let size = window
        .inner_size()
        .map_err(command_error)?
        .to_logical::<f64>(scale);
    let available = window
        .current_monitor()
        .map_err(command_error)?
        .map(|monitor| {
            let area = monitor
                .work_area()
                .size
                .to_logical::<f64>(monitor.scale_factor());
            (area.width * 0.9, area.height * 0.9)
        })
        .unwrap_or((f64::MAX, f64::MAX));
    let (width, height) = snapped_window_size(size.width, available);
    window
        .set_size(tauri::LogicalSize::new(width, height))
        .map_err(command_error)
}

/// Turns the main window into the mini window, `height` logical pixels tall, or restores it when
/// `height` is `None`. The mini window is borderless, fixed in size, and always on top. Restoring
/// brings back the previous position and size and the Always on top setting.
#[tauri::command]
pub fn set_mini_window(
    app: AppHandle,
    height: Option<f64>,
    runtime: State<'_, Runtime>,
    lifecycle: State<'_, Arc<crate::lifecycle::LifecycleState>>,
) -> Result<(), String> {
    let window = app
        .get_webview_window(crate::lifecycle::MAIN_WINDOW_LABEL)
        .ok_or(concat!(
            "The ",
            app_name!(),
            " window wasn't found. Does restarting ",
            app_name!(),
            " help?"
        ))?;
    let mut restore = lifecycle.mini_restore.lock().map_err(command_error)?;
    let Some(height) = height else {
        let Some((position, size)) = restore.take() else {
            return Ok(());
        };
        let always_on_top = runtime
            .storage
            .load_settings()
            .is_ok_and(|settings| settings.always_on_top);
        window.set_decorations(true).map_err(command_error)?;
        window.set_resizable(true).map_err(command_error)?;
        window
            .set_min_size(Some(tauri::LogicalSize::new(MIN_WINDOW.0, MIN_WINDOW.1)))
            .map_err(command_error)?;
        window.set_size(size).map_err(command_error)?;
        window.set_position(position).map_err(command_error)?;
        return window
            .set_always_on_top(always_on_top)
            .map_err(command_error);
    };
    if restore.is_none() {
        if window.is_fullscreen().map_err(command_error)? {
            window.set_fullscreen(false).map_err(command_error)?;
        }
        if window.is_maximized().map_err(command_error)? {
            window.unmaximize().map_err(command_error)?;
        }
        *restore = Some((
            window.outer_position().map_err(command_error)?,
            window.inner_size().map_err(command_error)?,
        ));
        window
            .set_min_size(None::<tauri::LogicalSize<f64>>)
            .map_err(command_error)?;
        window.set_decorations(false).map_err(command_error)?;
        window.set_resizable(false).map_err(command_error)?;
        window.set_always_on_top(true).map_err(command_error)?;
    }
    let (width, height) = mini_window_size(height);
    window
        .set_size(tauri::LogicalSize::new(width, height))
        .map_err(command_error)
}

/// Moves the main window with the pointer, for the mini window, which has no title bar.
#[tauri::command]
pub fn start_window_drag(app: AppHandle) -> Result<(), String> {
    app.get_webview_window(crate::lifecycle::MAIN_WINDOW_LABEL)
        .ok_or(concat!(
            "The ",
            app_name!(),
            " window wasn't found. Does restarting ",
            app_name!(),
            " help?"
        ))?
        .start_dragging()
        .map_err(command_error)
}

/// Shows a system notification, used in place of in-app messages while the mini window is open.
/// The title and body are cut to 64 and 256 characters.
#[tauri::command]
pub fn show_notification(app: AppHandle, title: String, body: String) -> Result<(), String> {
    use tauri_plugin_notification::NotificationExt;
    let title: String = title.chars().take(64).collect();
    let body: String = body.chars().take(256).collect();
    app.notification()
        .builder()
        .title(title)
        .body(body)
        .show()
        .map_err(command_error)
}

/// Event sent to every window when the widget catalogue reloads, or when development builds reinstall
/// widgets from the working tree.
pub const WIDGETS_CHANGED: &str = "widgets-changed";

/// Reinstalls installed widgets whose folder under `widgets/` in the working tree changed since the
/// last call, stopping their processes first. `seen` keeps each folder's fingerprint between calls.
/// Returns whether any widget was reinstalled. Development builds only.
#[cfg(debug_assertions)]
pub fn sync_local_widgets(runtime: &Runtime, seen: &mut HashMap<String, u64>) -> bool {
    let Ok(entries) = std::fs::read_dir(crate::widgets::LOCAL_CATALOGUE[0]) else {
        return false;
    };
    let mut changed = false;
    for entry in entries.flatten() {
        let id = entry.file_name().to_string_lossy().into_owned();
        let folder = entry.path();
        if id.starts_with('.') || !folder.is_dir() {
            continue;
        }
        let fingerprint = crate::widgets::folder_fingerprint(&folder);
        if seen.insert(id.clone(), fingerprint) == Some(fingerprint) {
            continue;
        }
        let Ok(installed) = find_installed_widget(runtime, &id) else {
            continue;
        };
        let stop = || {
            if let Ok(mut processes) = runtime.processes.lock() {
                processes.stop_widget(&id);
            }
        };
        match crate::widgets::reinstall_from_folder(
            &folder,
            &installed.sha256,
            &runtime.widgets_root,
            stop,
        ) {
            Ok(true) => {
                log::info!("Reinstalled widget {id} from the working tree");
                changed = true;
            }
            Ok(false) => {}
            Err(error) => {
                log::warn!("Widget {id} wasn't reinstalled from the working tree: {error}")
            }
        }
    }
    changed
}

/// Event sent to every window with the open popouts' widget IDs whenever one opens or closes.
const POPOUTS_CHANGED: &str = "widget-popouts-changed";

/// IDs of widgets open in their own window, sorted, leaving out `closing`.
fn open_popouts(app: &AppHandle, closing: Option<&str>) -> Vec<String> {
    let mut ids: Vec<String> = app
        .webview_windows()
        .keys()
        .filter(|label| Some(label.as_str()) != closing)
        .filter_map(|label| crate::lifecycle::popout_widget_id(label))
        .map(str::to_owned)
        .collect();
    ids.sort();
    ids
}

/// Closes a widget's popout window, if one is open.
fn close_popout(app: &AppHandle, widget_id: &str) {
    let label = format!("{}{widget_id}", crate::lifecycle::POPOUT_WINDOW_PREFIX);
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.destroy();
    }
}

/// Opens an enabled module widget in its own window, or shows the window when it's already open.
///
/// The window loads the app's own interface, which then runs only that widget's module. Async,
/// because creating a window from a synchronous command can deadlock on Windows.
#[tauri::command]
pub async fn open_widget_popout(
    app: AppHandle,
    widget_id: String,
    runtime: State<'_, Runtime>,
) -> Result<(), String> {
    crate::widgets::validate_widget_id(&widget_id)?;
    if runtime.safe_mode {
        return Err(concat!(
            "Widgets are off in safe mode. Can you restart ",
            app_name!(),
            " normally?"
        )
        .into());
    }
    let settings = runtime.storage.load_settings().map_err(command_error)?;
    if settings.disabled_widgets.contains(&widget_id) {
        return Err("The widget is disabled. Can you enable it first?".into());
    }
    let widget = find_installed_widget(&runtime, &widget_id)?;
    if widget.manifest.module.is_none() {
        return Err("The widget can't open in its own window. Does it have a module?".into());
    }
    let label = format!("{}{widget_id}", crate::lifecycle::POPOUT_WINDOW_PREFIX);
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.unminimize();
        let _ = window.show();
        return window
            .set_focus()
            .map_err(|_| "The widget window couldn't be shown. Is it still open?".to_string());
    }
    let ((width, height), (min_width, min_height)) = match widget.manifest.popout {
        crate::widgets::PopoutShape::Portrait => ((380.0, 520.0), (320.0, 400.0)),
        crate::widgets::PopoutShape::Landscape => ((600.0, 320.0), (520.0, 280.0)),
    };
    let window =
        tauri::WebviewWindowBuilder::new(&app, &label, tauri::WebviewUrl::App("index.html".into()))
            .title(&widget.manifest.name)
            .inner_size(width, height)
            .min_inner_size(min_width, min_height)
            .always_on_top(widget.manifest.popout_on_top)
            .build()
            .map_err(|_| "The widget window didn't open. Does retrying help?".to_string())?;
    let handle = app.clone();
    window.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            let _ = handle.emit(POPOUTS_CHANGED, open_popouts(&handle, Some(&label)));
        }
    });
    log::info!("Opened widget {widget_id} in its own window");
    let _ = app.emit(POPOUTS_CHANGED, open_popouts(&app, None));
    Ok(())
}

/// Closes a widget's own window, returning the widget to the main window.
#[tauri::command]
pub fn close_widget_popout(app: AppHandle, widget_id: String) -> Result<(), String> {
    crate::widgets::validate_widget_id(&widget_id)?;
    close_popout(&app, &widget_id);
    Ok(())
}

/// Ends a widget session. An unknown session is ignored.
#[tauri::command]
pub fn close_widget_session(session_id: String, runtime: State<'_, Runtime>) {
    if let Ok(mut sessions) = runtime.widget_sessions.lock() {
        sessions.remove(&session_id);
    }
}

/// Authorizes a widget message against its session and runs it. Method failures are returned
/// in the response rather than as a command error.
#[tauri::command]
pub async fn widget_request(
    session_id: String,
    widget_id: String,
    message: String,
    runtime: State<'_, Runtime>,
) -> Result<crate::widget_ipc::WidgetResponse, String> {
    let request = runtime
        .widget_sessions
        .lock()
        .map_err(|_| "The widget session manager is busy. Can you try again?".to_string())?
        .authorize(&session_id, &widget_id, message.as_bytes())?;
    let request_id = request.request_id.clone();
    match dispatch_widget_request(&runtime, &widget_id, &request.method, request.params)
        .await
        .and_then(without_session_cookie)
    {
        Ok(result) => Ok(crate::widget_ipc::success(request_id, result)),
        Err(error) => {
            log::warn!(
                target: &widget_target(&widget_id),
                "Request {} failed: {error}",
                request.method
            );
            Ok(crate::widget_ipc::failure(request_id, error))
        }
    }
}

/// Refuses a widget response that contains a Roblox session cookie, whatever its source.
fn without_session_cookie(result: Value) -> Result<Value, String> {
    if crate::logs::contains_session_cookie(&result.to_string()) {
        return Err(
            "The response was blocked because it contained a Roblox session. Can you report this widget?"
                .into(),
        );
    }
    Ok(result)
}

/// Why a widget can't join a game in an edition without the account manager.
#[cfg(feature = "sparrow")]
const JOIN_NEEDS_TOOLBLOX: &str =
    "The join couldn't start because it needs Toolblox's account manager. Is Toolblox installed?";

/// Runs an authorized widget method.
async fn dispatch_widget_request(
    runtime: &Runtime,
    widget_id: &str,
    method: &str,
    params: Value,
) -> Result<Value, String> {
    match method {
        "accounts.list" => {
            let accounts = runtime.storage.load_accounts().map_err(command_error)?;
            Ok(Value::Array(
                accounts
                    .iter()
                    .map(|account| {
                        json!({
                            "id": account.id,
                            "name": account.name,
                            "displayName": account.display_name,
                            "avatarUrl": account.avatar_url,
                        })
                    })
                    .collect(),
            ))
        }
        "widgetData.get" => {
            let account_id = required_u64(&params, "accountId")?;
            let accounts = runtime.storage.load_accounts().map_err(command_error)?;
            let account = accounts
                .iter()
                .find(|account| account.id == account_id)
                .ok_or_else(|| {
                    "The account wasn't found. Can you refresh the widget?".to_string()
                })?;
            Ok(account
                .widget_data
                .get(widget_id)
                .cloned()
                .unwrap_or(Value::Null))
        }
        "widgetData.set" => {
            let account_id = required_u64(&params, "accountId")?;
            let value = params
                .get("value")
                .cloned()
                .ok_or_else(|| "The widget data value is missing.".to_string())?;
            if serde_json::to_vec(&value)
                .map_err(|_| "The widget data isn't valid JSON.".to_string())?
                .len()
                > 1024 * 1024
            {
                return Err("The widget data is larger than 1 MB.".into());
            }
            runtime
                .storage
                .update_accounts(|accounts| {
                    let account = accounts
                        .iter_mut()
                        .find(|account| account.id == account_id)
                        .ok_or_else(|| {
                            StorageError::Invalid(
                                "The account wasn't found. Can you refresh the widget?".into(),
                            )
                        })?;
                    account.widget_data.insert(widget_id.to_owned(), value);
                    Ok(())
                })
                .map_err(command_error)?;
            Ok(Value::Null)
        }
        "roblox.status" => {
            #[cfg(not(feature = "sparrow"))]
            return crate::account_commands::widget_roblox_status(runtime).await;
            #[cfg(feature = "sparrow")]
            Ok(json!({}))
        }
        "roblox.join" => {
            let account_ids = required_u64_array(&params, "accountIds")?;
            #[cfg(not(feature = "sparrow"))]
            return crate::account_commands::join_account_ids(
                runtime,
                &account_ids,
                true,
                None,
                None,
            )
            .await
            .map(|_| Value::Null);
            #[cfg(feature = "sparrow")]
            {
                let _ = account_ids;
                Err(JOIN_NEEDS_TOOLBLOX.into())
            }
        }
        "network.fetch" => widget_network_fetch(runtime, widget_id, &params).await,
        "log.write" => {
            let level = params
                .get("level")
                .cloned()
                .map_or(Ok(LogLevel::Info), serde_json::from_value)
                .map_err(|_| {
                    "The widget parameter level must be debug, info, warn, or error.".to_string()
                })?;
            write_record(
                level,
                &widget_target(widget_id),
                required_string(&params, "message")?,
            );
            Ok(Value::Null)
        }
        "process.spawn" => {
            let process_id = required_string(&params, "processId")?;
            let arguments = optional_string_array(&params, "arguments")?;
            let widget = find_installed_widget(runtime, widget_id)?;
            let declaration = widget
                .manifest
                .processes
                .iter()
                .find(|process| process.id == process_id)
                .ok_or_else(|| "The widget process isn't declared.".to_string())?;
            runtime
                .processes
                .lock()
                .map_err(|_| "The widget process manager is busy. Can you try again?".to_string())?
                .start(
                    widget_id,
                    &runtime.widgets_root.join(widget_id),
                    declaration,
                    &arguments,
                )?;
            Ok(Value::Null)
        }
        "process.send" => {
            let process_id = required_string(&params, "processId")?;
            let value = params
                .get("message")
                .cloned()
                .ok_or_else(|| "The process message is missing.".to_string())?;
            let message = serde_json::to_string(&value)
                .map_err(|_| "The process message isn't valid JSON.".to_string())?;
            let mut processes = runtime.processes.lock().map_err(|_| {
                "The widget process manager is busy. Can you try again?".to_string()
            })?;
            processes.send(widget_id, process_id, &message)?;
            Ok(json!({ "events": processes.drain_events(widget_id) }))
        }
        "process.poll" => {
            let mut processes = runtime.processes.lock().map_err(|_| {
                "The widget process manager is busy. Can you try again?".to_string()
            })?;
            Ok(json!({ "events": processes.drain_events(widget_id) }))
        }
        "process.stop" => {
            let process_id = required_string(&params, "processId")?;
            runtime
                .processes
                .lock()
                .map_err(|_| "The widget process manager is busy. Can you try again?".to_string())?
                .stop(widget_id, process_id)?;
            Ok(Value::Null)
        }
        _ => Err("The widget method isn't supported.".into()),
    }
}

/// Fetches an HTTPS URL for a widget and returns the status and a text body of up to 1 MB.
async fn widget_network_fetch(
    runtime: &Runtime,
    widget_id: &str,
    params: &Value,
) -> Result<Value, String> {
    let url = required_string(params, "url")?;
    let parsed = url::Url::parse(url).map_err(|_| "The widget URL isn't valid.".to_string())?;
    if parsed.scheme() != "https" || parsed.username() != "" || parsed.password().is_some() {
        return Err("Widgets can only fetch HTTPS URLs without embedded credentials.".into());
    }
    find_installed_widget(runtime, widget_id)?;
    let response =
        runtime.client.get(parsed).send().await.map_err(|_| {
            "The widget network request failed. Is the connection working?".to_string()
        })?;
    let status = response.status().as_u16();
    let bytes = read_response_limited(
        response,
        1024 * 1024,
        "The widget network response is larger than 1 MB.",
        "The widget network response couldn't be read.",
    )
    .await?;
    let body = String::from_utf8(bytes)
        .map_err(|_| "The widget network response isn't UTF-8 text.".to_string())?;
    Ok(json!({ "status": status, "body": body }))
}

/// Reads a required non-negative integer parameter.
fn required_u64(params: &Value, field: &str) -> Result<u64, String> {
    params
        .get(field)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("The widget parameter {field} isn't a positive integer."))
}

/// Reads a required non-empty string parameter.
fn required_string<'a>(params: &'a Value, field: &str) -> Result<&'a str, String> {
    params
        .get(field)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("The widget parameter {field} isn't a non-empty string."))
}

/// Reads a required non-empty array of account IDs.
fn required_u64_array(params: &Value, field: &str) -> Result<Vec<u64>, String> {
    let values = params
        .get(field)
        .and_then(Value::as_array)
        .ok_or_else(|| format!("The widget parameter {field} isn't an array."))?;
    let result: Option<Vec<_>> = values.iter().map(Value::as_u64).collect();
    result
        .filter(|values| !values.is_empty())
        .ok_or_else(|| format!("The widget parameter {field} must contain account IDs."))
}

/// Reads an optional array of strings, defaulting to empty.
fn optional_string_array(params: &Value, field: &str) -> Result<Vec<String>, String> {
    let Some(values) = params.get(field) else {
        return Ok(Vec::new());
    };
    let values = values
        .as_array()
        .ok_or_else(|| format!("The widget parameter {field} isn't an array."))?;
    values
        .iter()
        .map(|value| {
            value
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| format!("The widget parameter {field} contains a non-string value."))
        })
        .collect()
}

/// Severity of a record written by the interface or a widget.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Debug,
    Info,
    Warn,
    Error,
}

impl From<LogLevel> for log::Level {
    fn from(level: LogLevel) -> Self {
        match level {
            LogLevel::Debug => log::Level::Debug,
            LogLevel::Info => log::Level::Info,
            LogLevel::Warn => log::Level::Warn,
            LogLevel::Error => log::Level::Error,
        }
    }
}

/// Longest message accepted from the interface or a widget before it's cut.
const MAX_WRITTEN_LOG_BYTES: usize = 64 * 1024;

/// Log target for a widget's records.
fn widget_target(widget_id: &str) -> String {
    format!("{}{widget_id}", crate::logs::WIDGET_TARGET_PREFIX)
}

/// Writes a record for `target`, cutting overlong messages first.
fn write_record(level: LogLevel, target: &str, message: &str) {
    let mut end = message.len().min(MAX_WRITTEN_LOG_BYTES);
    while !message.is_char_boundary(end) {
        end -= 1;
    }
    log::log!(target: target, level.into(), "{}", &message[..end]);
}

/// Returns up to `lines` of the most recent log lines, 300 by default, or the whole log when
/// `all` is set.
#[tauri::command]
pub fn read_log(lines: Option<usize>, all: Option<bool>) -> Result<String, String> {
    crate::logs::tail(match all {
        Some(true) => None,
        _ => Some(lines.unwrap_or(300)),
    })
}

/// Opens the log folder in Explorer or Finder.
#[tauri::command]
pub fn open_log_folder() -> Result<(), String> {
    let directory = crate::logs::directory()
        .ok_or_else(|| "Logging couldn't start. Is the data folder writable?".to_string())?;
    opener::open(directory)
        .map_err(|_| "The log folder couldn't be opened. Does it still exist?".to_string())
}

/// Makes Roblox accept another client next to running ones, or only one when `multi_instance` is
/// off. Call it right before starting a client.
pub(crate) fn prepare_roblox_launch(runtime: &Runtime, multi_instance: bool) -> Result<(), String> {
    if !multi_instance {
        crate::multi_instance::release_roblox_singleton();
        return Ok(());
    }
    let mut cleared = runtime
        .cleared_roblox_pids
        .lock()
        .map_err(|_| "The multi-instance state is busy. Can you try again?".to_string())?;
    crate::multi_instance::clear_new_roblox_instances(
        runtime.multi_instance_helper.as_deref(),
        &mut cleared,
    )
    .inspect_err(|error| log::warn!("Multiple instances couldn't be enabled: {error}"))
}

/// Keeps Roblox accepting several clients while `multi_instance` is on, however they're started.
#[cfg(all(windows, feature = "sparrow"))]
pub(crate) fn keep_multi_instance(app: AppHandle) {
    let settings_app = app.clone();
    crate::multi_instance::keep_roblox_singleton(
        move || {
            settings_app
                .state::<Runtime>()
                .storage
                .load_settings()
                .is_ok_and(|settings| settings.multi_instance)
        },
        move || {
            let runtime = app.state::<Runtime>();
            let mut cleared = runtime
                .cleared_roblox_pids
                .lock()
                .map_err(|_| "The multi-instance state is busy. Can you try again?".to_string())?;
            crate::multi_instance::hold_roblox_singleton(
                runtime.multi_instance_helper.as_deref(),
                &mut cleared,
            )
        },
    );
}

/// Opens the Roblox app without a ticket or an account, so Roblox uses its own saved sign-in.
const ROBLOX_APP_URI: &str = "roblox-player:1+launchmode:app";

/// Opens one more Roblox client, or the one Roblox allows when `multi_instance` is off. Runs off
/// the main thread, because clearing Roblox's single-instance lock waits for other programs.
#[tauri::command(async)]
pub fn open_roblox_client(runtime: State<'_, Runtime>) -> Result<(), String> {
    let settings = runtime.storage.load_settings().map_err(command_error)?;
    prepare_roblox_launch(&runtime, settings.multi_instance)?;
    let opened = if settings.multi_instance && cfg!(target_os = "macos") {
        crate::multi_instance::open_new_roblox_instance(None)
    } else {
        opener::open(ROBLOX_APP_URI)
            .map_err(|_| "Roblox couldn't be opened. Is Roblox installed?".to_string())
    };
    #[cfg(all(windows, feature = "sparrow"))]
    crate::multi_instance::wake_keeper();
    match &opened {
        Ok(()) => log::info!("Opened a Roblox client"),
        Err(error) => log::warn!("A Roblox client couldn't be opened: {error}"),
    }
    opened
}

/// Returns the running Roblox clients, the longest open first.
#[tauri::command(async)]
pub fn roblox_clients() -> Result<Vec<crate::roblox_process::Client>, String> {
    crate::roblox_process::clients()
}

/// Brings one Roblox client's window to the front. Windows only.
#[tauri::command(async)]
pub fn show_client(pid: u32) -> Result<(), String> {
    crate::roblox_process::show(pid)
}

/// Closes one Roblox client, force-closing it if it doesn't close normally.
#[tauri::command(async)]
pub fn close_client(pid: u32) -> Result<(), String> {
    crate::roblox_process::close(pid)?;
    log::info!("Closed a Roblox client");
    Ok(())
}

/// Closes every running Roblox client, force-closing any that don't close normally, and returns
/// how many were running.
#[tauri::command]
pub async fn close_all_clients() -> Result<usize, String> {
    crate::roblox_process::note_closed_all();
    let count = tauri::async_runtime::spawn_blocking(crate::roblox_process::close_all)
        .await
        .map_err(|_| {
            concat!(
                app_name!(),
                " couldn't close the Roblox clients. Can you try again?"
            )
            .to_string()
        })??;
    log::info!("Closed {count} Roblox clients");
    Ok(count)
}

/// Opens the app folder, which holds the `widgets` folder, in Explorer or Finder.
#[tauri::command]
pub fn open_data_folder(runtime: State<'_, Runtime>) -> Result<(), String> {
    opener::open(&runtime.data_root)
        .map_err(|_| "The app folder couldn't be opened. Does it still exist?".to_string())
}

/// Writes a record from the interface, or from a widget when `widget_id` is set. Every line is
/// redacted and messages over 8 KB are cut.
#[tauri::command]
pub fn write_log(
    level: LogLevel,
    message: String,
    widget_id: Option<String>,
) -> Result<(), String> {
    let target = match widget_id {
        Some(widget_id) => {
            crate::widgets::validate_widget_id(&widget_id)?;
            widget_target(&widget_id)
        }
        None => "interface".into(),
    };
    write_record(level, &target, &message);
    Ok(())
}

/// Returns the custom theme CSS.
#[tauri::command]
pub fn get_theme(runtime: State<'_, Runtime>) -> Result<String, String> {
    runtime.storage.load_theme().map_err(command_error)
}

/// Validates and saves the custom theme CSS.
#[tauri::command]
pub fn save_theme(css: String, runtime: State<'_, Runtime>) -> Result<(), String> {
    runtime.storage.save_theme(&css).map_err(command_error)
}

/// Inlines the local CSS files that theme CSS imports and embeds the files its `url()`s name.
#[tauri::command]
pub fn embed_theme_files(css: String) -> Result<String, String> {
    crate::theme::embed_files(&css)
}

/// Writes the saved theme to a new CSS file in the Downloads folder, shows it in Explorer or
/// Finder, and returns its path.
#[tauri::command]
pub fn export_theme(app: AppHandle, runtime: State<'_, Runtime>) -> Result<String, String> {
    let css = runtime.storage.load_theme().map_err(command_error)?;
    let folder = app
        .path()
        .download_dir()
        .or_else(|_| app.path().home_dir())
        .map_err(|_| "The Downloads folder couldn't be found. Does it exist?".to_string())?;
    let written = (1..100).find_map(|copy| {
        let name = match copy {
            1 => concat!(app_name!(), " theme.css").to_string(),
            _ => format!("{} theme ({copy}).css", crate::edition::NAME),
        };
        let path = folder.join(name);
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .ok()?;
        std::io::Write::write_all(&mut file, css.as_bytes()).ok()?;
        Some(path)
    });
    let path = written.ok_or_else(|| {
        "The theme couldn't be saved to the Downloads folder. Is it writable?".to_string()
    })?;
    let _ = tauri_plugin_opener::reveal_item_in_dir(&path);
    Ok(path.display().to_string())
}

#[cfg(test)]
mod tests {

    #[test]
    fn catalogue_rechecks_when_stale_and_retries_failures_sooner() {
        let start = std::time::Instant::now();
        assert!(catalogue_due(None, false, start));
        assert!(!catalogue_due(Some(start), false, start + CATALOGUE_RETRY));
        assert!(catalogue_due(Some(start), false, start + CATALOGUE_FRESH));
        assert!(!catalogue_due(Some(start), true, start));
        assert!(catalogue_due(Some(start), true, start + CATALOGUE_RETRY));
    }

    #[test]
    fn concurrent_widget_data_survives_saving_and_restoring_settings() {
        let root = tempfile::tempdir().unwrap();
        let storage = Storage::new(root.path().into());
        let submitted = SettingsDto {
            auto_rejoin: true,
            place_id: "1818".into(),
            ..SettingsDto::from(&storage.load_settings().unwrap())
        };
        let write_store = |value: u32| {
            storage
                .update_settings(|settings| {
                    settings
                        .widget_settings
                        .insert("sample".into(), json!(value));
                    Ok(())
                })
                .unwrap();
        };
        write_store(1);
        let previous = storage
            .update_settings(|stored| Ok(submitted.apply(stored)))
            .unwrap();
        let saved = storage.load_settings().unwrap();
        assert!(saved.auto_rejoin);
        assert_eq!(saved.place_id, "1818");
        assert_eq!(saved.widget_settings["sample"], json!(1));

        write_store(2);
        storage
            .update_settings(|stored| {
                previous.apply(stored);
                Ok(())
            })
            .unwrap();
        let restored = storage.load_settings().unwrap();
        assert!(!restored.auto_rejoin);
        assert_eq!(restored.place_id, "");
        assert_eq!(restored.widget_settings["sample"], json!(2));
    }

    #[test]
    fn module_urls_change_with_the_installed_package() {
        let first = module_url("sample", "main.js", "0123456789abcdef0123", "1.0.0");
        let second = module_url("sample", "main.js", "fedcba98765432100123", "1.0.0");
        assert!(first.ends_with("/sample/main.js?v=0123456789abcdef"));
        assert_ne!(first, second);
        assert!(module_url("sample", "main.js", "", "1.0.0").ends_with("?v=1.0.0"));
    }

    #[test]
    fn the_mini_window_stays_within_its_size_range() {
        assert_eq!(mini_window_size(120.0), (280.0, 120.0));
        assert_eq!(mini_window_size(10.0), (280.0, 40.0));
        assert_eq!(mini_window_size(5000.0), (280.0, 420.0));
        assert_eq!(mini_window_size(f64::NAN), (280.0, 40.0));
    }

    #[test]
    fn snapping_keeps_the_default_aspect_ratio_within_the_screen() {
        let unlimited = (f64::MAX, f64::MAX);
        assert_eq!(snapped_window_size(900.0, unlimited), (900.0, 500.0));
        assert_eq!(snapped_window_size(1440.0, unlimited), (1440.0, 800.0));
        assert_eq!(snapped_window_size(720.0, unlimited), (864.0, 480.0));
        assert_eq!(
            snapped_window_size(2560.0, (1728.0, 1000.0)),
            (1728.0, 960.0)
        );
    }

    use super::*;

    #[test]
    fn written_records_need_a_valid_widget_id() {
        assert!(write_log(LogLevel::Info, "ok".into(), Some("sample_widget".into())).is_ok());
        assert!(write_log(LogLevel::Info, "ok".into(), Some("Bad ID".into())).is_err());
        assert!(write_log(LogLevel::Info, "é".repeat(MAX_WRITTEN_LOG_BYTES), None).is_ok());
    }

    #[test]
    fn widget_responses_never_carry_a_session_cookie() {
        let cookie = "_|WARNING:-DO-NOT-SHARE-THIS.--Sharing|_ABCDEF";
        let nested = json!({ "events": [{ "line": format!("token {cookie}") }] });
        assert!(without_session_cookie(nested).is_err());
        assert!(without_session_cookie(json!({ "status": 200, "body": cookie })).is_err());
        let safe = json!([{ "id": 1, "name": "builderman" }]);
        assert_eq!(without_session_cookie(safe.clone()).unwrap(), safe);
    }
}
