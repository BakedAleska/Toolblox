//! Running several Roblox clients at once.
//!
//! On Windows, the bundled audited helper closes Roblox's singleton handles. On macOS, Roblox's
//! single-instance semaphore name is removed and the player is started directly, because Launch
//! Services refuses a second instance of a bundle with `LSMultipleInstancesProhibited`. The
//! semaphore was identified by [multi-roblox-macos](https://github.com/Insadem/multi-roblox-macos)
//! and [rororo-mac](https://github.com/estevanhernandez-stack-ed/rororo-mac).

use std::collections::HashSet;
use std::path::{Path, PathBuf};
#[cfg(any(windows, target_os = "macos"))]
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

/// Process creation flag that keeps console helpers from opening a window.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

/// The named event `RobloxPlayerBeta.exe` creates to refuse a second client.
#[cfg(windows)]
const ROBLOX_SINGLETON: &str = "ROBLOX_singletonEvent";

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateMutexW(
        attributes: *const std::ffi::c_void,
        initial_owner: i32,
        name: *const u16,
    ) -> *mut std::ffi::c_void;
    fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
}

/// The handle of the mutex holding the Roblox singleton name, or 0.
#[cfg(windows)]
static SINGLETON_HANDLE: std::sync::Mutex<usize> = std::sync::Mutex::new(0);

/// Creates a mutex under `name` and returns its handle. Returns `None` when the name is already
/// taken by an object of another type, such as an event.
#[cfg(windows)]
fn hold_name(name: &str) -> Option<usize> {
    let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    // SAFETY: `wide` is NUL-terminated and outlives the call; null attributes are allowed.
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, wide.as_ptr()) };
    (!handle.is_null()).then_some(handle as usize)
}

/// Lets the next Roblox client open alongside running ones. Only a missing or failing helper is an
/// error; a name that still can't be held is logged, and the next client may replace a running one.
pub fn clear_new_roblox_instances(
    helper: Option<&Path>,
    cleared: &mut HashSet<u32>,
) -> Result<(), String> {
    if !hold_roblox_singleton(helper, cleared)? {
        log::warn!("Roblox's single-instance name couldn't be held after clearing it");
    }
    Ok(())
}

/// Holds Roblox's singleton name and returns whether it's held.
///
/// The name is held as a mutex, so clients started afterwards can't create the shared event and
/// never signal or wait on each other. Several editions can hold it at once, each with its own
/// handle, and it stays taken until the last one lets go. When a client already owns the event,
/// the helper closes the handle of each process not yet in `cleared`, once, and the name is
/// held after that. `cleared` drops IDs that have exited. Does nothing outside Windows.
pub fn hold_roblox_singleton(
    helper: Option<&Path>,
    cleared: &mut HashSet<u32>,
) -> Result<bool, String> {
    #[cfg(not(windows))]
    {
        let _ = (helper, cleared);
        Ok(true)
    }
    #[cfg(windows)]
    {
        let mut held = SINGLETON_HANDLE
            .lock()
            .map_err(|_| "The multi-instance state is busy. Can you try again?".to_string())?;
        if *held != 0 {
            return Ok(true);
        }
        if let Some(handle) = hold_name(ROBLOX_SINGLETON) {
            *held = handle;
            return Ok(true);
        }
        close_singleton_handles(helper, cleared)?;
        match hold_name(ROBLOX_SINGLETON) {
            Some(handle) => {
                *held = handle;
                Ok(true)
            }
            None => {
                cleared.clear();
                Ok(false)
            }
        }
    }
}

/// Releases the Roblox singleton name, so Roblox allows one client again. Does nothing when the
/// name isn't held or outside Windows.
pub fn release_roblox_singleton() {
    #[cfg(windows)]
    if let Ok(mut held) = SINGLETON_HANDLE.lock()
        && *held != 0
    {
        // SAFETY: `held` is an open handle from `CreateMutexW`, closed only here.
        unsafe { CloseHandle(*held as *mut std::ffi::c_void) };
        *held = 0;
    }
}

/// First wait after a failed attempt to hold the singleton name.
#[cfg(all(windows, feature = "sparrow"))]
const FIRST_RETRY: std::time::Duration = std::time::Duration::from_secs(5);
/// Longest wait between attempts to hold the singleton name.
#[cfg(all(windows, feature = "sparrow"))]
const MAX_RETRY: std::time::Duration = std::time::Duration::from_secs(60);

/// How long the keeper waits after `failures` failed attempts in a row. `None`, when the name is
/// held or the setting is off, waits until the setting changes.
#[cfg(all(windows, feature = "sparrow"))]
fn retry_delay(failures: u32) -> Option<std::time::Duration> {
    let doublings = failures.checked_sub(1)?;
    Some((FIRST_RETRY * 2u32.pow(doublings.min(8))).min(MAX_RETRY))
}

/// The thread started by [`keep_roblox_singleton`].
#[cfg(all(windows, feature = "sparrow"))]
static KEEPER: std::sync::OnceLock<std::thread::Thread> = std::sync::OnceLock::new();

/// Starts a thread that holds the singleton name while `enabled` returns `true` and releases it
/// otherwise. `hold` makes one attempt and returns whether the name is held. Failed attempts are
/// retried and only the first in a row is logged. The thread sleeps while there's nothing to do;
/// [`wake_keeper`] makes it check `enabled` again.
#[cfg(all(windows, feature = "sparrow"))]
pub fn keep_roblox_singleton(
    enabled: impl Fn() -> bool + Send + 'static,
    hold: impl Fn() -> Result<bool, String> + Send + 'static,
) {
    std::thread::spawn(move || {
        let _ = KEEPER.set(std::thread::current());
        let mut failures = 0u32;
        loop {
            let error = if !enabled() {
                release_roblox_singleton();
                None
            } else {
                match hold() {
                    Ok(true) => None,
                    Ok(false) => Some("a running client still owns the name".to_string()),
                    Err(error) => Some(error),
                }
            };
            failures = match error {
                None => 0,
                Some(error) => {
                    if failures == 0 {
                        log::warn!("Multiple instances couldn't be enabled, retrying: {error}");
                    }
                    failures.saturating_add(1)
                }
            };
            match retry_delay(failures) {
                Some(delay) => std::thread::park_timeout(delay),
                None => std::thread::park(),
            }
        }
    });
}

/// Makes the keeper thread check the setting now.
#[cfg(all(windows, feature = "sparrow"))]
pub fn wake_keeper() {
    if let Some(keeper) = KEEPER.get() {
        keeper.unpark();
    }
}

/// Runs the helper on Roblox processes not yet in `cleared`.
#[cfg(windows)]
fn close_singleton_handles(
    helper: Option<&Path>,
    cleared: &mut HashSet<u32>,
) -> Result<(), String> {
    let helper = helper.filter(|path| path.is_file()).ok_or_else(|| {
        concat!(
            "The multi-instance helper isn't installed. Can you reinstall ",
            app_name!(),
            "?"
        )
        .to_string()
    })?;
    let running = crate::roblox_process::roblox_pids()?;
    cleared.retain(|pid| running.contains(pid));
    let new: Vec<_> = running.difference(cleared).copied().collect();
    if new.is_empty() {
        return Ok(());
    }
    let status = Command::new(helper)
        .args(new.iter().map(u32::to_string))
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|_| "The multi-instance helper couldn't start. Can you try again?".to_string())?;
    if !status.success() {
        return Err("The multi-instance helper failed. Can you try again?".into());
    }
    cleared.extend(new);
    Ok(())
}

/// The POSIX semaphore the macOS Roblox player uses to refuse a second client.
#[cfg(target_os = "macos")]
const ROBLOX_SEMAPHORE: &std::ffi::CStr = c"/RobloxPlayerUniq";

/// The player executable inside `Roblox.app`.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const PLAYER_EXECUTABLE: &str = "Contents/MacOS/RobloxPlayer";

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn sem_unlink(name: *const std::ffi::c_char) -> std::ffi::c_int;
}

/// Removes a named semaphore. A semaphore that doesn't exist isn't an error. Processes that
/// already opened it keep their handle.
#[cfg(target_os = "macos")]
fn unlink_semaphore(name: &std::ffi::CStr) -> Result<(), String> {
    // SAFETY: `name` is a valid NUL-terminated string that outlives the call.
    if unsafe { sem_unlink(name.as_ptr()) } == 0 {
        return Ok(());
    }
    match std::io::Error::last_os_error().kind() {
        std::io::ErrorKind::NotFound => Ok(()),
        _ => Err("Roblox's single-instance lock couldn't be cleared. Can you try again?".into()),
    }
}

/// Returns the first installed Roblox player under the given application folders.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn find_roblox_player(application_dirs: &[PathBuf]) -> Option<PathBuf> {
    application_dirs
        .iter()
        .map(|dir| dir.join("Roblox.app").join(PLAYER_EXECUTABLE))
        .find(|path| path.is_file())
}

/// Builds the command that starts the player. A join URI is passed with the same arguments Roblox's
/// own launcher uses; without one, the player opens Roblox's home page.
#[cfg(target_os = "macos")]
fn player_command(player: &Path, uri: Option<&str>) -> Command {
    use std::os::unix::process::CommandExt;

    let mut command = Command::new(player);
    if let Some(uri) = uri {
        command.args(["-protocolString", uri]);
    }
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .process_group(0);
    command
}

/// Starts a new Roblox client alongside any running clients, for a join URI when given.
///
/// Removes Roblox's single-instance semaphore name before and after starting the player, so
/// neither a running client nor the new one blocks the next. The URI holds a one-time ticket, so
/// it must not be logged. Only supported on macOS.
pub fn open_new_roblox_instance(uri: Option<&str>) -> Result<(), String> {
    #[cfg(not(target_os = "macos"))]
    {
        let _ = uri;
        Err("Starting a separate Roblox client isn't supported on this platform. Is this device running Windows or macOS?".into())
    }
    #[cfg(target_os = "macos")]
    {
        let mut application_dirs = vec![PathBuf::from("/Applications")];
        if let Some(home) = std::env::var_os("HOME") {
            application_dirs.push(PathBuf::from(home).join("Applications"));
        }
        let player = find_roblox_player(&application_dirs).ok_or_else(|| {
            "Roblox wasn't found in the Applications folder. Is Roblox installed?".to_string()
        })?;
        unlink_semaphore(ROBLOX_SEMAPHORE)?;
        let mut child = player_command(&player, uri)
            .spawn()
            .map_err(|_| "Roblox couldn't be started. Is Roblox installed?".to_string())?;
        std::thread::spawn(move || child.wait());
        unlink_semaphore(ROBLOX_SEMAPHORE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roblox_player_is_found_in_the_first_folder_that_has_it() {
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let dirs = [first.path().to_path_buf(), second.path().to_path_buf()];
        assert_eq!(find_roblox_player(&dirs), None);

        let player = second.path().join("Roblox.app").join(PLAYER_EXECUTABLE);
        std::fs::create_dir_all(player.parent().unwrap()).unwrap();
        std::fs::write(&player, b"").unwrap();
        assert_eq!(find_roblox_player(&dirs), Some(player.clone()));

        std::fs::create_dir_all(first.path().join("Roblox.app").join(PLAYER_EXECUTABLE)).unwrap();
        assert_eq!(find_roblox_player(&dirs), Some(player));
    }

    #[cfg(windows)]
    #[test]
    fn held_name_blocks_an_event_with_the_same_name() {
        unsafe extern "system" {
            fn CreateEventW(
                attributes: *const std::ffi::c_void,
                manual_reset: i32,
                initial_state: i32,
                name: *const u16,
            ) -> *mut std::ffi::c_void;
        }
        let create_event = |name: &str| {
            let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
            // SAFETY: `wide` is NUL-terminated and outlives the call.
            unsafe { CreateEventW(std::ptr::null(), 0, 0, wide.as_ptr()) }
        };
        // SAFETY: each handle is open and closed once.
        let close = |handle: *mut std::ffi::c_void| unsafe { CloseHandle(handle) };

        let held = format!("tbx-held-{}", std::process::id());
        let first = hold_name(&held).unwrap();
        let second = hold_name(&held).unwrap();
        assert!(create_event(&held).is_null());
        close(first as _);
        assert!(create_event(&held).is_null());
        close(second as _);
        let event = create_event(&held);
        assert!(!event.is_null());
        close(event);

        let taken = format!("tbx-taken-{}", std::process::id());
        let event = create_event(&taken);
        assert!(!event.is_null());
        assert_eq!(hold_name(&taken), None);
        close(event);
        close(hold_name(&taken).unwrap() as _);
    }

    #[cfg(all(windows, feature = "sparrow"))]
    #[test]
    fn keeper_retries_less_often_and_only_while_the_name_is_not_held() {
        let delays: Vec<_> = [0, 1, 2, 3, 4, 5, u32::MAX]
            .map(|failures| retry_delay(failures).map(|delay| delay.as_secs()))
            .into();
        assert_eq!(
            delays,
            [
                None,
                Some(5),
                Some(10),
                Some(20),
                Some(40),
                Some(60),
                Some(60)
            ]
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn player_receives_the_uri_as_one_protocol_string_argument() {
        let uri = "roblox-player:1+launchmode:play+gameinfo:ticket +placelauncherurl:x";
        let command = player_command(Path::new("/Applications/Roblox.app/x"), Some(uri));
        let args: Vec<_> = command.get_args().collect();
        assert_eq!(args, ["-protocolString", uri]);
        let home = player_command(Path::new("/Applications/Roblox.app/x"), None);
        assert_eq!(home.get_args().count(), 0);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn missing_semaphore_unlinks_without_error() {
        let name = format!("/tbx-test-{}\0", std::process::id());
        let name = std::ffi::CStr::from_bytes_with_nul(name.as_bytes()).unwrap();
        assert_eq!(unlink_semaphore(name), Ok(()));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn existing_semaphore_is_removed_by_name() {
        unsafe extern "C" {
            fn sem_open(name: *const std::ffi::c_char, flags: std::ffi::c_int, ...) -> isize;
            fn sem_close(semaphore: isize) -> std::ffi::c_int;
        }
        const O_CREAT: std::ffi::c_int = 0x200;
        const SEM_FAILED: isize = -1;
        let name = format!("/tbx-live-{}\0", std::process::id());
        let name = std::ffi::CStr::from_bytes_with_nul(name.as_bytes()).unwrap();
        // SAFETY: `name` is NUL-terminated and the variadic mode and value match `sem_open`.
        let created = unsafe { sem_open(name.as_ptr(), O_CREAT, 0o600 as std::ffi::c_uint, 0) };
        assert_ne!(created, SEM_FAILED);
        assert_eq!(unlink_semaphore(name), Ok(()));
        // SAFETY: `name` is NUL-terminated; opening without `O_CREAT` takes no variadic values.
        let reopened = unsafe { sem_open(name.as_ptr(), 0) };
        assert_eq!(reopened, SEM_FAILED);
        // SAFETY: `created` is an open semaphore from `sem_open`.
        unsafe { sem_close(created) };
    }
}
