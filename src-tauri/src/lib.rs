//! Toolblox native host.
//!
//! Toolblox is a Tauri 2 desktop app for managing and launching Roblox accounts. This crate owns
//! everything that touches secrets, the network, the file system, or other processes. The React
//! interface receives display data and opaque IDs only.
//!
//! The same code builds several [`edition`]s. Toolblox Sparrow leaves out the account manager:
//! [`account_commands`], [`auto_rejoin`], [`credentials`], [`login`], and [`roblox`] aren't
//! compiled into it.
//!
//! # Modules
//!
//! - [`edition`]: the name and identity of the app being built.
//! - [`app_commands`]: the Tauri commands the interface calls, and the shared [`Runtime`].
//! - [`account_commands`]: the commands for accounts, players, and places.
//! - [`startup`] and [`update`]: the fail-closed update gate that runs before the app opens.
//! - [`storage`] and [`models`]: validated, atomic JSON persistence for settings and accounts.
//! - [`credentials`]: Roblox sessions in Windows Credential Manager or the macOS Keychain.
//! - [`login`]: the isolated Roblox sign-in window.
//! - [`roblox`]: Roblox web APIs for profiles, presence, games, and join tickets.
//! - [`auto_rejoin`]: presence monitoring for drop notifications and auto-rejoin.
//! - [`multi_instance`]: running several Roblox clients on Windows and macOS.
//! - [`roblox_process`]: running Roblox client processes.
//! - [`lifecycle`]: window, tray, and single-instance behavior.
//! - [`logs`]: the rotating, redacted log file.
//! - [`widgets`], [`widget_protocol`], [`widget_ipc`], and [`widget_process`]: signed widget
//!   packages, their assets, permission-checked messages, and sidecar processes.
//!
//! # Data
//!
//! Data lives in a folder named after the edition, such as `%LOCALAPPDATA%\Toolblox` on Windows and
//! `~/Library/Application Support/Toolblox` on macOS.

#![allow(rustdoc::private_intra_doc_links)]

#[macro_use]
mod edition;

#[cfg(not(feature = "sparrow"))]
mod account_commands;
mod app_commands;
#[cfg(not(feature = "sparrow"))]
mod auto_rejoin;
#[cfg(not(feature = "sparrow"))]
mod credentials;
mod lifecycle;
#[cfg(not(feature = "sparrow"))]
mod login;
mod logs;
mod models;
mod multi_instance;
#[cfg(not(feature = "sparrow"))]
mod roblox;
mod roblox_process;
mod startup;
mod storage;
mod theme;
mod update;
mod widget_ipc;
mod widget_process;
mod widget_protocol;
mod widgets;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use app_commands::Runtime;
use lifecycle::LifecycleState;
use tauri::Manager;

/// Returns the data folder called `name`: the edition's own, or [`edition::STORE`].
///
/// For Toolblox, both are `%LOCALAPPDATA%\Toolblox` on Windows and
/// `~/Library/Application Support/Toolblox` on macOS. Debug builds use `TOOLBLOX_DATA_DIR` instead
/// when it's set.
fn toolblox_data_root(name: &str) -> Result<PathBuf, std::io::Error> {
    #[cfg(debug_assertions)]
    if let Some(path) = std::env::var_os("TOOLBLOX_DATA_DIR") {
        return Ok(PathBuf::from(path));
    }
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join("AppData/Local"))
        });
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join("Library/Application Support"));
    #[cfg(not(any(windows, target_os = "macos")))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")));
    base.map(|path| path.join(name)).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::NotFound,
            concat!(
                app_name!(),
                " couldn't locate its data folder. Is the user profile available?"
            ),
        )
    })
}

/// Moves data that 0.2.0 beta saved in a `v2` subfolder into the data folder.
///
/// Moved entries replace same-named ones already in the data folder. An interrupted move
/// continues on the next launch, and nothing happens once the subfolder is gone.
fn move_beta_data(data_root: &std::path::Path) -> std::io::Result<()> {
    let beta_root = data_root.join("v2");
    let entries = match std::fs::read_dir(&beta_root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    for entry in entries {
        let entry = entry?;
        let target = data_root.join(entry.file_name());
        match std::fs::symlink_metadata(&target) {
            Ok(metadata) if metadata.is_dir() => std::fs::remove_dir_all(&target)?,
            Ok(_) => std::fs::remove_file(&target)?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        std::fs::rename(entry.path(), target)?;
    }
    std::fs::remove_dir(beta_root)
}

/// Name of the marker file that requests safe mode for the next launch.
const SAFE_MODE_MARKER: &str = "safe-mode-next-launch";

/// Records whether the next launch skips widgets, overriding a repeated `--safe-mode` argument.
/// Failures only lose the one-time request.
pub fn set_safe_mode_marker(data_root: &std::path::Path, enabled: bool) {
    let content = if enabled { "on" } else { "off" };
    let _ = std::fs::create_dir_all(data_root)
        .and_then(|_| std::fs::write(data_root.join(SAFE_MODE_MARKER), content));
}

/// Whether this launch skips widgets. The marker decides when there is one: `off` means no and any
/// other content, including none, means yes. It's consumed, so it applies to one launch. Without a
/// marker, `requested` decides, which is whether `--safe-mode` was passed.
fn take_safe_mode(data_root: &std::path::Path, requested: bool) -> bool {
    let marker = data_root.join(SAFE_MODE_MARKER);
    let content = std::fs::read(&marker);
    if std::fs::remove_file(&marker).is_err() {
        return requested;
    }
    content.map_or(true, |content| content.trim_ascii() != b"off")
}

/// Builds and runs the Tauri application.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let lifecycle_state = Arc::new(LifecycleState::default());
    let single_instance_state = Arc::clone(&lifecycle_state);
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(move |app, _, _| {
            lifecycle::activate_or_defer(app, &single_instance_state);
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .register_uri_scheme_protocol("widget", widget_protocol::response)
        .setup(move |app| {
            app.handle().plugin(tauri_plugin_autostart::init(
                tauri_plugin_autostart::MacosLauncher::LaunchAgent,
                None,
            ))?;

            let data_root = toolblox_data_root(edition::NAME)?;
            let moved = move_beta_data(&data_root);
            let widgets_root = data_root.join("widgets");
            let safe_mode = take_safe_mode(
                &data_root,
                std::env::args().any(|argument| argument == "--safe-mode"),
            );
            let _ = logs::init(&data_root.join("logs"));
            log::info!(
                "{} {} ({}) starting on {} {}{}",
                edition::NAME,
                env!("CARGO_PKG_VERSION"),
                if cfg!(debug_assertions) {
                    "debug"
                } else {
                    "release"
                },
                std::env::consts::OS,
                std::env::consts::ARCH,
                if safe_mode { " in safe mode" } else { "" }
            );
            if let Err(error) = moved {
                log::error!("Moving data from the 0.2.0 beta folder failed: {error}");
            }
            let storage = Arc::new(storage::Storage::new(toolblox_data_root(edition::STORE)?));
            let updated = semver::Version::parse(env!("CARGO_PKG_VERSION"))
                .map_err(|error| error.to_string())
                .and_then(|version| {
                    storage
                        .record_version(&version)
                        .map_err(|error| error.to_string())
                })
                .unwrap_or_else(|error| {
                    log::error!("Recording the app version failed: {error}");
                    false
                });
            if let Err(error) = storage.move_to_games() {
                log::error!("Moving pins, destinations, and groups to their game failed: {error}");
            }
            #[cfg(not(feature = "sparrow"))]
            let credentials = Arc::new(credentials::OsCredentialStore);
            let client = reqwest::Client::builder()
                .https_only(true)
                .redirect(reqwest::redirect::Policy::none())
                .timeout(std::time::Duration::from_secs(20))
                .user_agent(concat!(app_name!(), "/", env!("CARGO_PKG_VERSION")))
                .build()?;
            let processes = Arc::new(Mutex::new(widget_process::WidgetProcessManager::default()));
            let runtime = Runtime {
                storage,
                #[cfg(not(feature = "sparrow"))]
                credentials,
                client,
                data_root,
                widgets_root,
                catalogue: Mutex::new(None),
                catalogue_error: Mutex::new(None),
                catalogue_checked: Mutex::new(None),
                processes: Arc::clone(&processes),
                widget_sessions: Mutex::new(widget_ipc::WidgetSessions::default()),
                multi_instance_helper: Some(
                    app.path()
                        .resource_dir()?
                        .join("resources/multi-instance/multi_instance_helper.exe"),
                ),
                cleared_roblox_pids: Mutex::new(Default::default()),
                #[cfg(not(feature = "sparrow"))]
                expired_sessions: Mutex::new(Default::default()),
                #[cfg(not(feature = "sparrow"))]
                join_generation: Default::default(),
                #[cfg(not(feature = "sparrow"))]
                cancelled_joins: Mutex::new(Default::default()),
                safe_mode,
                updated: updated.into(),
            };
            app.manage(runtime);
            app.manage(Arc::clone(&lifecycle_state));
            app.manage(startup::StartupState::new());

            #[cfg(debug_assertions)]
            {
                use tauri::Emitter;
                let sync_app = app.handle().clone();
                std::thread::spawn(move || {
                    let mut seen = std::collections::HashMap::new();
                    loop {
                        if app_commands::sync_local_widgets(&sync_app.state::<Runtime>(), &mut seen)
                        {
                            let _ = sync_app.emit(app_commands::WIDGETS_CHANGED, ());
                        }
                        std::thread::sleep(std::time::Duration::from_secs(1));
                    }
                });
            }

            let before_quit = Arc::new(move || {
                if let Ok(mut processes) = processes.lock() {
                    processes.stop_all();
                }
            });
            lifecycle::install_tray(app.handle(), Arc::clone(&lifecycle_state), before_quit)?;

            if let Some(window) = app.get_webview_window(lifecycle::MAIN_WINDOW_LABEL) {
                let close_state = Arc::clone(&lifecycle_state);
                let close_window = window.clone();
                window.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                        let app = close_window.app_handle();
                        let startup_ready = matches!(
                            app.state::<startup::StartupState>().view(),
                            startup::StartupView::Ready
                        );
                        let run_in_background = startup_ready
                            && app
                                .state::<Runtime>()
                                .storage
                                .load_settings()
                                .map(|settings| settings.run_in_background)
                                .unwrap_or(false);
                        if matches!(
                            lifecycle::handle_close_request(
                                &close_window,
                                api,
                                &close_state,
                                run_in_background,
                            ),
                            Ok(lifecycle::CloseDecision::Exit)
                        ) {
                            app.exit(0);
                        }
                    }
                });
            }

            if let Some(window) = app.get_webview_window(lifecycle::MAIN_WINDOW_LABEL) {
                window.set_title(edition::NAME)?;
                window.show()?;
                lifecycle::apply_pending_activation(app.handle(), &lifecycle_state)?;
            }
            tauri::async_runtime::spawn(startup::run(app.handle().clone()));
            let services_app = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                startup::wait_until_ready(&services_app).await;
                #[cfg(not(debug_assertions))]
                {
                    use tauri_plugin_autostart::ManagerExt;

                    let runtime = services_app.state::<Runtime>();
                    if let Ok(settings) = runtime.storage.load_settings() {
                        let autostart = services_app.autolaunch();
                        if autostart.is_enabled().ok() != Some(settings.open_on_launch) {
                            let _ =
                                lifecycle::set_autostart(&services_app, settings.open_on_launch);
                        }
                    }
                }
                let always_on_top = services_app
                    .state::<Runtime>()
                    .storage
                    .load_settings()
                    .is_ok_and(|settings| settings.always_on_top);
                if always_on_top
                    && let Some(window) =
                        services_app.get_webview_window(lifecycle::MAIN_WINDOW_LABEL)
                {
                    let _ = window.set_always_on_top(true);
                }
                #[cfg(all(windows, feature = "sparrow"))]
                app_commands::keep_multi_instance(services_app);
                #[cfg(not(feature = "sparrow"))]
                {
                    account_commands::backfill_profiles(&services_app.state::<Runtime>()).await;
                    account_commands::check_sessions(&services_app.state::<Runtime>()).await;
                    auto_rejoin::run(services_app).await;
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_commands::get_app_state,
            app_commands::take_updated,
            #[cfg(not(feature = "sparrow"))]
            account_commands::begin_roblox_login,
            #[cfg(not(feature = "sparrow"))]
            account_commands::update_account_notes,
            #[cfg(not(feature = "sparrow"))]
            account_commands::set_account_place,
            #[cfg(not(feature = "sparrow"))]
            account_commands::set_account_pinned,
            #[cfg(not(feature = "sparrow"))]
            account_commands::place_exists,
            #[cfg(not(feature = "sparrow"))]
            account_commands::search_places,
            #[cfg(not(feature = "sparrow"))]
            account_commands::get_recent_place_icons,
            #[cfg(not(feature = "sparrow"))]
            account_commands::get_online_friends,
            #[cfg(not(feature = "sparrow"))]
            account_commands::search_players,
            #[cfg(not(feature = "sparrow"))]
            account_commands::get_relationship,
            #[cfg(not(feature = "sparrow"))]
            account_commands::change_relationship,
            #[cfg(not(feature = "sparrow"))]
            account_commands::open_roblox_profile,
            #[cfg(not(feature = "sparrow"))]
            account_commands::forget_recent_place,
            app_commands::get_widget_store,
            app_commands::set_widget_store,
            app_commands::restart_app,
            app_commands::snap_window,
            app_commands::set_mini_window,
            app_commands::start_window_drag,
            app_commands::show_notification,
            #[cfg(not(feature = "sparrow"))]
            account_commands::remove_account,
            #[cfg(not(feature = "sparrow"))]
            account_commands::join_accounts,
            #[cfg(not(feature = "sparrow"))]
            account_commands::cancel_join,
            app_commands::save_settings,
            app_commands::install_widget,
            app_commands::set_widget_enabled,
            app_commands::update_widget,
            app_commands::uninstall_widget,
            app_commands::retry_catalogue,
            app_commands::open_widget,
            app_commands::close_widget_session,
            app_commands::open_widget_popout,
            app_commands::close_widget_popout,
            app_commands::widget_request,
            app_commands::read_log,
            app_commands::open_log_folder,
            app_commands::open_data_folder,
            app_commands::close_all_clients,
            app_commands::open_roblox_client,
            app_commands::roblox_clients,
            app_commands::show_client,
            app_commands::close_client,
            app_commands::write_log,
            app_commands::get_theme,
            app_commands::save_theme,
            app_commands::embed_theme_files,
            app_commands::export_theme,
            startup::startup_status,
            startup::retry_startup_update,
            startup::quit_startup,
        ])
        .build(tauri::generate_context!())
        .expect(concat!(app_name!(), " couldn't start"))
        .run(|app, event| {
            #[cfg(target_os = "macos")]
            if matches!(event, tauri::RunEvent::Reopen { .. }) {
                lifecycle::activate_or_defer(
                    app,
                    app.state::<Arc<LifecycleState>>().inner().as_ref(),
                );
            }
            if matches!(event, tauri::RunEvent::Exit) {
                if let Ok(mut processes) = app.state::<Runtime>().processes.lock() {
                    processes.stop_all();
                }
                log::info!("{} exited", edition::NAME);
                log::logger().flush();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Module widgets share the main webview and widget popouts, so their permissions and network
    /// policy are pinned. Widening them needs security review: no permission may create or script
    /// webviews, read cookies, or reach the network outside IPC.
    #[test]
    fn webview_permissions_match_the_reviewed_list() {
        let capability: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/default.json")).unwrap();
        assert_eq!(
            capability["permissions"],
            serde_json::json!(["core:default", "opener:default"])
        );
        assert_eq!(
            capability["windows"],
            serde_json::json!(["main", "popout-*"])
        );
        let capabilities = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/capabilities"))
            .unwrap()
            .count();
        assert_eq!(capabilities, 1);

        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let security = &config["app"]["security"];
        assert_eq!(security["capabilities"], serde_json::json!(["default"]));
        let connect = security["csp"]
            .as_str()
            .unwrap()
            .split(';')
            .map(str::trim)
            .find(|directive| directive.starts_with("connect-src"));
        assert_eq!(connect, Some("connect-src ipc: http://ipc.localhost"));
    }

    #[test]
    fn beta_data_moves_up_and_replaces_older_entries() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path();
        std::fs::create_dir_all(data.join("v2/logs")).unwrap();
        std::fs::create_dir_all(data.join("logs")).unwrap();
        std::fs::write(data.join("v2/accounts.json"), "new").unwrap();
        std::fs::write(data.join("v2/logs/toolblox.log"), "new").unwrap();
        std::fs::write(data.join("accounts.json"), "old").unwrap();
        std::fs::write(data.join("logs/old.log"), "old").unwrap();
        std::fs::write(data.join("notes.txt"), "kept").unwrap();

        move_beta_data(data).unwrap();

        assert!(!data.join("v2").exists());
        assert_eq!(
            std::fs::read_to_string(data.join("accounts.json")).unwrap(),
            "new"
        );
        assert!(data.join("logs/toolblox.log").exists());
        assert!(!data.join("logs/old.log").exists());
        assert!(data.join("notes.txt").exists());
        move_beta_data(data).unwrap();
        assert_eq!(
            std::fs::read_to_string(data.join("accounts.json")).unwrap(),
            "new"
        );
    }

    #[test]
    fn safe_mode_marker_applies_to_one_launch() {
        let root = tempfile::tempdir().unwrap();
        set_safe_mode_marker(root.path(), true);
        assert!(take_safe_mode(root.path(), false));
        assert!(!take_safe_mode(root.path(), false));
        set_safe_mode_marker(root.path(), true);
        set_safe_mode_marker(root.path(), false);
        assert!(!take_safe_mode(root.path(), false));
        assert!(take_safe_mode(root.path(), true));
        set_safe_mode_marker(root.path(), false);
        assert!(!take_safe_mode(root.path(), true));
        assert!(take_safe_mode(root.path(), true));
        std::fs::write(root.path().join(SAFE_MODE_MARKER), b"").unwrap();
        assert!(take_safe_mode(root.path(), false));
        assert!(!root.path().join(SAFE_MODE_MARKER).exists());
    }
}
