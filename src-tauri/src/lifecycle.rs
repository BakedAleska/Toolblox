//! Window, tray, and single-instance lifecycle helpers.

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{Manager, PhysicalPosition, PhysicalSize, WebviewWindow};

/// Window label of the main app window.
pub const MAIN_WINDOW_LABEL: &str = "main";
/// Window label prefix for a widget shown in its own window: `popout-<widget id>`.
pub const POPOUT_WINDOW_PREFIX: &str = "popout-";

/// The widget ID a popout window label names, or `None` for other windows.
pub fn popout_widget_id(label: &str) -> Option<&str> {
    label
        .strip_prefix(POPOUT_WINDOW_PREFIX)
        .filter(|id| crate::widgets::validate_widget_id(id).is_ok())
}

/// Whether a window shows Toolblox's own interface: the main window or a widget popout.
pub fn is_app_window(label: &str) -> bool {
    label == MAIN_WINDOW_LABEL || popout_widget_id(label).is_some()
}

/// ID of the system tray or menu bar icon.
pub const TRAY_ID: &str = "toolblox-tray";
/// Tray menu item that shows the main window.
const TRAY_OPEN_ID: &str = "toolblox-open";
/// Tray menu item that quits the app.
const TRAY_QUIT_ID: &str = "toolblox-quit";

/// Quit and activation requests shared between the tray, window, and single-instance handler.
#[derive(Default)]
pub struct LifecycleState {
    /// Set when the user chose Quit, so closing the window exits instead of hiding.
    quit_requested: AtomicBool,
    /// Set when a second launch arrived before the main window could be shown.
    pending_activation: AtomicBool,
    /// The window's position and size before it became the mini window, while it is one.
    pub mini_restore: Mutex<Option<(PhysicalPosition<i32>, PhysicalSize<u32>)>>,
}

impl LifecycleState {
    /// Records that the user chose to quit.
    pub fn mark_quit_requested(&self) {
        self.quit_requested.store(true, Ordering::SeqCst);
    }

    /// Returns whether the user chose to quit.
    pub fn quit_requested(&self) -> bool {
        self.quit_requested.load(Ordering::SeqCst)
    }

    /// Returns and clears a deferred activation request.
    pub fn take_pending_activation(&self) -> bool {
        self.pending_activation.swap(false, Ordering::SeqCst)
    }
}

/// What closing the main window does.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CloseDecision {
    /// Hide the window and keep running in the tray or menu bar.
    HideToTray,
    /// Let the window close and the app exit.
    Exit,
}

/// Hides to the tray only when background mode is on, the tray exists, and the user didn't
/// choose Quit.
pub fn decide_close(
    run_in_background: bool,
    tray_ready: bool,
    quit_requested: bool,
) -> CloseDecision {
    if run_in_background && tray_ready && !quit_requested {
        CloseDecision::HideToTray
    } else {
        CloseDecision::Exit
    }
}

/// Applies the close decision to the main window. If hiding fails, the window is shown again
/// and an error is returned instead of leaving it invisible.
pub fn handle_close_request(
    window: &WebviewWindow,
    api: &tauri::CloseRequestApi,
    state: &LifecycleState,
    run_in_background: bool,
) -> Result<CloseDecision, LifecycleError> {
    let tray_ready = window.app_handle().tray_by_id(TRAY_ID).is_some();
    let decision = decide_close(run_in_background, tray_ready, state.quit_requested());
    if decision == CloseDecision::Exit {
        return Ok(decision);
    }

    api.prevent_close();
    if window.set_skip_taskbar(true).is_err() || window.hide().is_err() {
        let _ = window.set_skip_taskbar(false);
        let _ = window.show();
        return Err(LifecycleError::Hide);
    }
    Ok(decision)
}

/// Shows, unminimizes, and focuses the main window and restores its taskbar button.
pub fn restore_main_window(app: &tauri::AppHandle) -> Result<(), LifecycleError> {
    let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) else {
        return Err(LifecycleError::MissingMainWindow);
    };
    window
        .set_skip_taskbar(false)
        .map_err(|_| LifecycleError::Restore)?;
    window.unminimize().map_err(|_| LifecycleError::Restore)?;
    window.show().map_err(|_| LifecycleError::Restore)?;
    window.set_focus().map_err(|_| LifecycleError::Restore)?;
    Ok(())
}

/// Restores the main window, or remembers the request until the window exists.
pub fn activate_or_defer(app: &tauri::AppHandle, state: &LifecycleState) {
    if restore_main_window(app).is_err() {
        state.pending_activation.store(true, Ordering::SeqCst);
    }
}

/// Restores the main window if a second launch asked for it earlier.
pub fn apply_pending_activation(
    app: &tauri::AppHandle,
    state: &LifecycleState,
) -> Result<(), LifecycleError> {
    if state.take_pending_activation() {
        restore_main_window(app)?;
    }
    Ok(())
}

/// Turns launch at login on or off for this edition.
///
/// The autostart plugin saves the program's path without quotes. Windows can read a path with a
/// space as its first part, such as `...\Toolblox` for `...\Toolblox Sparrow\toolblox-sparrow.exe`,
/// so the entry is saved again with quotes.
pub fn set_autostart(app: &tauri::AppHandle, enabled: bool) -> Result<(), String> {
    use tauri_plugin_autostart::ManagerExt;

    let autostart = app.autolaunch();
    if !enabled {
        return autostart.disable().map_err(|error| error.to_string());
    }
    autostart.enable().map_err(|error| error.to_string())?;
    #[cfg(windows)]
    quote_autostart_path(&app.package_info().name).map_err(|error| error.to_string())?;
    Ok(())
}

/// Saves the running program's quoted path as the `name` entry of the user's `Run` key.
#[cfg(windows)]
fn quote_autostart_path(name: &str) -> std::io::Result<()> {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};

    let wide = |text: &str| text.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Run");
    let name = wide(name);
    let command = wide(&format!("\"{}\"", std::env::current_exe()?.display()));
    // SAFETY: the strings are NUL-terminated and outlive the call, and the size is in bytes.
    let status = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            REG_SZ,
            command.as_ptr().cast(),
            size_of_val(command.as_slice()) as u32,
        )
    };
    match status {
        0 => Ok(()),
        status => Err(std::io::Error::from_raw_os_error(status as i32)),
    }
}

/// Adds the tray icon with Open and Quit items. Does nothing when the icon already exists.
pub fn install_tray(
    app: &tauri::AppHandle,
    state: Arc<LifecycleState>,
    before_quit: Arc<dyn Fn() + Send + Sync>,
) -> Result<(), LifecycleError> {
    if app.tray_by_id(TRAY_ID).is_some() {
        return Ok(());
    }

    let open = MenuItem::with_id(
        app,
        TRAY_OPEN_ID,
        concat!("Open ", app_name!()),
        true,
        None::<&str>,
    )
    .map_err(|_| LifecycleError::Tray)?;
    let quit = MenuItem::with_id(app, TRAY_QUIT_ID, "Quit", true, None::<&str>)
        .map_err(|_| LifecycleError::Tray)?;
    let menu = Menu::with_items(app, &[&open, &quit]).map_err(|_| LifecycleError::Tray)?;

    let quit_state = state.clone();
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip(crate::edition::NAME)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            TRAY_OPEN_ID => {
                activate_or_defer(app, &quit_state);
            }
            TRAY_QUIT_ID => {
                quit_state.mark_quit_requested();
                before_quit();
                app.exit(0);
            }
            _ => {}
        });
    #[cfg(target_os = "macos")]
    {
        builder = builder
            .icon(tauri::include_image!("icons/tray-template.png"))
            .icon_as_template(true);
    }
    #[cfg(not(target_os = "macos"))]
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app).map_err(|_| LifecycleError::Tray)?;
    Ok(())
}

/// Why a window or tray change failed. Displays as a user-facing message.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LifecycleError {
    Tray,
    Hide,
    Restore,
    MissingMainWindow,
}

impl fmt::Display for LifecycleError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Tray => "The tray icon couldn't open. Would turning off background mode help?",
            Self::Hide => concat!(
                app_name!(),
                " couldn't hide its window. Would closing it again help?"
            ),
            Self::Restore => concat!(
                app_name!(),
                " couldn't restore its window. Would reopening it help?"
            ),
            Self::MissingMainWindow => {
                concat!(
                    "The ",
                    app_name!(),
                    " window isn't ready yet. Would waiting for startup help?"
                )
            }
        })
    }
}

impl std::error::Error for LifecycleError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_hides_only_when_a_tray_recovery_path_exists() {
        assert_eq!(decide_close(true, true, false), CloseDecision::HideToTray);
        assert_eq!(decide_close(true, false, false), CloseDecision::Exit);
        assert_eq!(decide_close(false, true, false), CloseDecision::Exit);
        assert_eq!(decide_close(true, true, true), CloseDecision::Exit);
    }

    #[test]
    fn deferred_activation_is_consumed_once() {
        let state = LifecycleState::default();
        state.pending_activation.store(true, Ordering::SeqCst);
        assert!(state.take_pending_activation());
        assert!(!state.take_pending_activation());
    }

    #[test]
    fn only_main_and_popout_windows_show_the_app() {
        assert!(is_app_window("main"));
        assert!(is_app_window("popout-autoclicker"));
        assert_eq!(popout_widget_id("popout-autoclicker"), Some("autoclicker"));
        assert!(!is_app_window("popout-"));
        assert!(!is_app_window("popout-Bad-Id"));
        assert!(!is_app_window("roblox-login"));
    }
}
