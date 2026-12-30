//! Running Roblox clients.
//!
//! Uses operating-system process APIs only. Nothing is read from or written to a client's memory
//! or files.

use std::collections::HashSet;

/// Process IDs of the running Roblox clients.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn roblox_pids() -> Result<HashSet<u32>, String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;

        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let output = std::process::Command::new("tasklist.exe")
            .args([
                "/FI",
                "IMAGENAME eq RobloxPlayerBeta.exe",
                "/FO",
                "CSV",
                "/NH",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|_| {
                concat!(
                    app_name!(),
                    " couldn't inspect running Roblox processes. Can you try again?"
                )
                .to_string()
            })?;
        Ok(parse_tasklist(&String::from_utf8_lossy(&output.stdout)))
    }
    #[cfg(target_os = "macos")]
    {
        let output = std::process::Command::new("/usr/bin/pgrep")
            .args(["-x", "RobloxPlayer"])
            .output()
            .map_err(|_| {
                concat!(
                    app_name!(),
                    " couldn't inspect running Roblox processes. Can you try again?"
                )
                .to_string()
            })?;
        Ok(String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter_map(|line| line.trim().parse().ok())
            .collect())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        Ok(HashSet::new())
    }
}

/// A running Roblox client.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Client {
    pub pid: u32,
    /// Seconds since it started, or `None` when the system doesn't say.
    pub open_seconds: Option<u64>,
}

/// The running Roblox clients, the longest open first.
pub fn clients() -> Result<Vec<Client>, String> {
    let mut clients: Vec<_> = roblox_pids()?
        .into_iter()
        .map(|pid| Client {
            pid,
            open_seconds: open_seconds(pid),
        })
        .collect();
    clients.sort_by_key(|client| (std::cmp::Reverse(client.open_seconds), client.pid));
    Ok(clients)
}

/// How long a process has been running. The handle can only query it, not read its memory.
#[cfg(windows)]
fn open_seconds(pid: u32) -> Option<u64> {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    /// Seconds between the Windows epoch, 1601, and the Unix epoch.
    const UNIX_EPOCH_SECONDS: u64 = 11_644_473_600;
    const ZERO: FILETIME = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut created, mut exited, mut kernel, mut user) = (ZERO, ZERO, ZERO, ZERO);
    let read = unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let read = GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user);
        CloseHandle(process);
        read
    };
    if read == 0 {
        return None;
    }
    let ticks = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
    let started = (ticks / 10_000_000).checked_sub(UNIX_EPOCH_SECONDS)?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    Some(now.saturating_sub(started))
}

/// How long a process has been running, from `ps`.
#[cfg(not(windows))]
fn open_seconds(pid: u32) -> Option<u64> {
    let output = std::process::Command::new("/bin/ps")
        .args(["-o", "etime=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    parse_elapsed(&String::from_utf8_lossy(&output.stdout))
}

/// Reads the `[[days-]hours:]minutes:seconds` that `ps` prints as seconds.
#[cfg_attr(windows, allow(dead_code))]
fn parse_elapsed(text: &str) -> Option<u64> {
    let (days, time) = text.trim().split_once('-').unwrap_or(("0", text.trim()));
    let seconds = time.split(':').try_fold(0, |total: u64, part| {
        Some(total * 60 + part.parse::<u64>().ok()?)
    })?;
    Some(days.parse::<u64>().ok()? * 86_400 + seconds)
}

/// Fails unless `pid` is a running Roblox client, so no other program can be shown or closed.
fn require_client(pid: u32) -> Result<(), String> {
    if roblox_pids()?.contains(&pid) {
        Ok(())
    } else {
        Err("That Roblox client isn't running. Was it already closed?".into())
    }
}

/// Brings a Roblox client's window to the front, restoring it if it's minimized. Windows can refuse
/// to change the front window, and highlights the client in the taskbar instead.
#[cfg(windows)]
pub fn show(pid: u32) -> Result<(), String> {
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
        SW_RESTORE, SetForegroundWindow, ShowWindow,
    };

    struct Search {
        pid: u32,
        window: HWND,
    }
    /// Stops at the first visible window with a title that belongs to the process.
    unsafe extern "system" fn check(window: HWND, search: LPARAM) -> BOOL {
        let search = unsafe { &mut *(search as *mut Search) };
        let mut owner = 0;
        let found = unsafe {
            GetWindowThreadProcessId(window, &mut owner);
            owner == search.pid && IsWindowVisible(window) != 0 && GetWindowTextLengthW(window) > 0
        };
        if found {
            search.window = window;
        }
        BOOL::from(!found)
    }

    require_client(pid)?;
    let mut search = Search {
        pid,
        window: std::ptr::null_mut(),
    };
    unsafe { EnumWindows(Some(check), &raw mut search as LPARAM) };
    if search.window.is_null() {
        return Err("The client's window couldn't be shown. Is it still opening?".into());
    }
    unsafe {
        if IsIconic(search.window) != 0 {
            ShowWindow(search.window, SW_RESTORE);
        }
        SetForegroundWindow(search.window);
    }
    Ok(())
}

/// macOS needs an extra permission to focus another app's window, so the interface hides this.
#[cfg(not(windows))]
pub fn show(pid: u32) -> Result<(), String> {
    require_client(pid)?;
    Err("Showing one client is supported only on Windows. Can you use the Dock instead?".into())
}

/// Drops within this time of closing every client are treated as intended.
#[cfg(not(feature = "sparrow"))]
const CLOSE_GRACE: std::time::Duration = std::time::Duration::from_secs(120);

/// The file whose modified time is when an edition last closed every client. It's in the user's
/// temporary folder, so every edition sees it.
fn closed_all_marker() -> std::path::PathBuf {
    std::env::temp_dir().join("toolblox-clients-closed")
}

/// Records that every client was closed on purpose, so the drops that follow don't rejoin or
/// notify in any edition.
pub fn note_closed_all() {
    if let Err(error) = std::fs::write(closed_all_marker(), "closed") {
        log::warn!("Closing every client couldn't be recorded: {error}");
    }
}

/// Whether an edition closed every client within [`CLOSE_GRACE`].
#[cfg(not(feature = "sparrow"))]
pub fn closed_all_recently() -> bool {
    std::fs::metadata(closed_all_marker())
        .and_then(|metadata| metadata.modified())
        .is_ok_and(|closed| closed.elapsed().is_ok_and(|elapsed| elapsed < CLOSE_GRACE))
}

/// How long clients get to close normally before they're force-closed.
const CLOSE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// Closes every running Roblox client and returns how many were running.
pub fn close_all() -> Result<usize, String> {
    let count = roblox_pids()?.len();
    if count > 0 {
        close_and_wait(None)?;
    }
    Ok(count)
}

/// Closes one Roblox client.
pub fn close(pid: u32) -> Result<(), String> {
    require_client(pid)?;
    close_and_wait(Some(pid))
}

/// Asks one client, or every client, to close normally, so it removes its tray icon, then
/// force-closes any still running after [`CLOSE_TIMEOUT`]. Blocks until done.
fn close_and_wait(pid: Option<u32>) -> Result<(), String> {
    let closed =
        || roblox_pids().map(|pids| pid.map_or(pids.is_empty(), |pid| !pids.contains(&pid)));
    let _ = signal(pid, false);
    let deadline = std::time::Instant::now() + CLOSE_TIMEOUT;
    while std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(250));
        if closed()? {
            return Ok(());
        }
    }
    let forced = signal(pid, true).is_ok_and(|status| status.success());
    if forced || closed()? {
        Ok(())
    } else {
        Err(concat!(
            app_name!(),
            " couldn't close the Roblox clients. Can you try again?"
        )
        .to_string())
    }
}

/// Asks one Roblox client, or every one, to close, or ends it at once when `force` is set.
fn signal(pid: Option<u32>, force: bool) -> std::io::Result<std::process::ExitStatus> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;

        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let mut command = std::process::Command::new("taskkill.exe");
        if force {
            command.arg("/F");
        }
        match pid {
            Some(pid) => command.args(["/T", "/PID", &pid.to_string()]),
            None => command.args(["/T", "/IM", "RobloxPlayerBeta.exe"]),
        };
        command.creation_flags(CREATE_NO_WINDOW).status()
    }
    #[cfg(target_os = "macos")]
    {
        let signal = if force { "-KILL" } else { "-TERM" };
        match pid {
            Some(pid) => std::process::Command::new("/bin/kill")
                .args([signal, &pid.to_string()])
                .status(),
            None => std::process::Command::new("/usr/bin/pkill")
                .args([signal, "-x", "RobloxPlayer"])
                .status(),
        }
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (pid, force);
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

/// Reads process IDs from `tasklist /FO CSV /NH` output.
#[cfg_attr(not(windows), allow(dead_code))]
fn parse_tasklist(text: &str) -> HashSet<u32> {
    text.lines()
        .filter_map(|line| line.split("\",\"").nth(1))
        .filter_map(|value| value.trim_matches('"').parse().ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_roblox_clients_can_be_shown_or_closed() {
        let own = std::process::id();
        assert!(close(own).is_err());
        assert!(show(own).is_err());
    }

    #[test]
    fn elapsed_times_become_seconds() {
        assert_eq!(parse_elapsed("   05:07\n"), Some(307));
        assert_eq!(parse_elapsed("01:02:03"), Some(3_723));
        assert_eq!(parse_elapsed("2-00:00:01"), Some(172_801));
        assert_eq!(parse_elapsed(""), None);
        assert!(open_seconds(std::process::id()).is_some_and(|seconds| seconds < 3_600));
    }

    #[test]
    fn tasklist_rows_give_process_ids() {
        let text = "\"RobloxPlayerBeta.exe\",\"4120\",\"Console\",\"1\",\"512,000 K\"\r\n\
                    \"RobloxPlayerBeta.exe\",\"88\",\"Console\",\"1\",\"1 K\"\r\n\
                    INFO: No tasks are running which match the specified criteria.\r\n";
        assert_eq!(parse_tasklist(text), HashSet::from([4120, 88]));
    }
}
