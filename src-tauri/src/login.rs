//! Isolated Roblox login webview and secret handoff.

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::{Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use zeroize::Zeroizing;

/// Window label of the Roblox sign-in webview.
pub const LOGIN_WINDOW_LABEL: &str = "roblox-login";
/// Page the sign-in webview opens.
pub const LOGIN_URL: &str = "https://www.roblox.com/login";
/// Name of the Roblox session cookie.
const SECURITY_COOKIE_NAME: &str = ".ROBLOSECURITY";

/// A session cookie read from the sign-in webview. Its memory is zeroed on drop.
pub struct RobloxCookie(Zeroizing<String>);

impl RobloxCookie {
    /// Returns the raw cookie value. Callers must not log or return it to JavaScript.
    pub fn expose_secret(&self) -> &str {
        self.0.as_str()
    }
}

/// The Roblox user a session belongs to.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountIdentity {
    pub id: u64,
    pub name: String,
    pub display_name: String,
    pub avatar_url: Option<String>,
}

/// Progress of a sign-in window.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LoginPhase {
    /// Waiting for the user to sign in.
    Waiting,
    /// Reading the session cookie.
    Checking,
    Complete,
    Cancelled,
    Failed,
}

/// Why a sign-in failed. Displays as a user-facing message.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LoginError {
    AlreadyOpen,
    Window,
    CookieRead,
    Network,
    InvalidSession,
    CredentialStore,
    Cleanup,
    /// The sign-in was for a different account than the one being signed in again.
    WrongAccount,
}

impl fmt::Display for LoginError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::AlreadyOpen => "The Roblox sign-in window is already open. Can you continue in that window?",
            Self::Window => "The Roblox sign-in window couldn't open. Would trying again help?",
            Self::CookieRead => "The Roblox session couldn't be read. Would signing in again help?",
            Self::Network => concat!(app_name!(), " couldn't reach Roblox. Is the connection working?"),
            Self::InvalidSession => "Roblox didn't accept the session. Would signing in again help?",
            Self::CredentialStore => {
                "The Roblox session couldn't be stored securely. Is the credential store available?"
            }
            Self::Cleanup => {
                concat!("The temporary Roblox browsing data couldn't be cleared. Would restarting ", app_name!(), " help?")
            }
            Self::WrongAccount => {
                "The signed-in Roblox account doesn't match. Can you sign in with the selected account?"
            }
        })
    }
}

impl std::error::Error for LoginError {}

/// The outcome of a sign-in, delivered once.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LoginNotice {
    Complete(AccountIdentity),
    Failed(LoginError),
    Cancelled,
}

/// Checks a session with Roblox and returns its user.
type ValidateSession =
    dyn Fn(&RobloxCookie) -> Result<AccountIdentity, LoginError> + Send + Sync + 'static;
/// Stores a validated session.
type StoreSession =
    dyn Fn(&AccountIdentity, &RobloxCookie) -> Result<(), LoginError> + Send + Sync + 'static;
/// Receives the sign-in outcome.
type Notify = dyn Fn(LoginNotice) + Send + Sync + 'static;

/// State shared by one sign-in window's callbacks.
struct LoginRuntime {
    /// Whether a cookie check is running.
    in_flight: AtomicBool,
    /// Set once the window closes or the sign-in fails, stopping further checks.
    cancelled: AtomicBool,
    phase: Mutex<LoginPhase>,
    validate: Arc<ValidateSession>,
    store: Arc<StoreSession>,
    notify: Arc<Notify>,
}

impl LoginRuntime {
    /// Replaces the current phase.
    fn set_phase(&self, phase: LoginPhase) {
        *self.phase.lock().unwrap_or_else(|error| error.into_inner()) = phase;
    }
}

/// Opens an isolated, incognito Roblox sign-in window.
///
/// After each page load the window's cookies are polled for the session cookie. When found, the
/// session is validated, the window's browsing data is cleared, the session is stored, and `notify`
/// receives the outcome. Navigation is limited to HTTPS Roblox hosts, and new windows are blocked.
pub fn open_roblox_login<V, S, N>(
    app: &tauri::AppHandle,
    validate: V,
    store: S,
    notify: N,
) -> Result<(), LoginError>
where
    V: Fn(&RobloxCookie) -> Result<AccountIdentity, LoginError> + Send + Sync + 'static,
    S: Fn(&AccountIdentity, &RobloxCookie) -> Result<(), LoginError> + Send + Sync + 'static,
    N: Fn(LoginNotice) + Send + Sync + 'static,
{
    if app.get_webview_window(LOGIN_WINDOW_LABEL).is_some() {
        return Err(LoginError::AlreadyOpen);
    }

    let runtime = Arc::new(LoginRuntime {
        in_flight: AtomicBool::new(false),
        cancelled: AtomicBool::new(false),
        phase: Mutex::new(LoginPhase::Waiting),
        validate: Arc::new(validate),
        store: Arc::new(store),
        notify: Arc::new(notify),
    });
    let page_runtime = runtime.clone();
    let login_url = LOGIN_URL.parse().map_err(|_| LoginError::Window)?;

    let window =
        WebviewWindowBuilder::new(app, LOGIN_WINDOW_LABEL, WebviewUrl::External(login_url))
            .title("Sign in to Roblox")
            .inner_size(480.0, 640.0)
            .incognito(true)
            .devtools(false)
            .on_navigation(is_allowed_roblox_navigation)
            .on_new_window(|_, _| NewWindowResponse::Deny)
            .on_page_load(move |window, payload| {
                if payload.event() == PageLoadEvent::Finished {
                    schedule_cookie_check(window, page_runtime.clone());
                }
            })
            .build()
            .map_err(|_| LoginError::Window)?;

    let closed_runtime = runtime.clone();
    window.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            closed_runtime.cancelled.store(true, Ordering::SeqCst);
            if closed_runtime.phase.lock().is_ok_and(|phase| {
                !matches!(
                    *phase,
                    LoginPhase::Complete | LoginPhase::Cancelled | LoginPhase::Failed
                )
            }) {
                closed_runtime.set_phase(LoginPhase::Cancelled);
                (closed_runtime.notify)(LoginNotice::Cancelled);
            }
        }
    });

    Ok(())
}

/// Window label of the signed-in Roblox profile webview.
pub const PROFILE_WINDOW_LABEL: &str = "roblox-profile";

/// Opens an isolated, incognito roblox.com window signed in with `session`, on the profile of
/// `user_id`, for actions Roblox only allows after a verification check it shows itself. An open
/// profile window is replaced. The session cookie is HTTP-only, so the page can't read it, and
/// the incognito data is discarded when the window closes. Navigation is limited to HTTPS Roblox
/// hosts, and new windows are blocked.
pub fn open_roblox_profile(
    app: &tauri::AppHandle,
    session: &crate::credentials::Secret,
    user_id: u64,
) -> Result<(), LoginError> {
    if let Some(window) = app.get_webview_window(PROFILE_WINDOW_LABEL) {
        let _ = window.destroy();
    }
    let blank = "about:blank".parse().map_err(|_| LoginError::Window)?;
    let window = WebviewWindowBuilder::new(app, PROFILE_WINDOW_LABEL, WebviewUrl::External(blank))
        .title("Roblox")
        .inner_size(1000.0, 720.0)
        .incognito(true)
        .devtools(false)
        .on_navigation(|url| url.as_str() == "about:blank" || is_allowed_roblox_navigation(url))
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .build()
        .map_err(|_| LoginError::Window)?;
    let cookie = tauri::webview::cookie::Cookie::build((SECURITY_COOKIE_NAME, session.expose()))
        .domain(".roblox.com")
        .path("/")
        .secure(true)
        .http_only(true)
        .build();
    let profile = format!("https://www.roblox.com/users/{user_id}/profile")
        .parse()
        .map_err(|_| LoginError::Window)?;
    if window.set_cookie(cookie).is_err() || window.navigate(profile).is_err() {
        let _ = window.destroy();
        return Err(LoginError::Window);
    }
    Ok(())
}

/// Allows navigation only to `roblox.com` and its subdomains over HTTPS.
pub fn is_allowed_roblox_navigation(url: &tauri::Url) -> bool {
    url.scheme() == "https"
        && url.host_str().is_some_and(|host| {
            let host = host.to_ascii_lowercase();
            host == "roblox.com" || host.ends_with(".roblox.com")
        })
}

/// Matches the secure, HTTP-only `.ROBLOSECURITY` cookie on a Roblox domain.
pub fn is_roblox_security_cookie(
    name: &str,
    domain: Option<&str>,
    secure: Option<bool>,
    http_only: Option<bool>,
) -> bool {
    if name != SECURITY_COOKIE_NAME || secure != Some(true) || http_only != Some(true) {
        return false;
    }
    domain.is_some_and(|domain| {
        let domain = domain.trim_start_matches('.').to_ascii_lowercase();
        domain == "roblox.com" || domain.ends_with(".roblox.com")
    })
}

/// Checks for the session cookie on a background thread, retrying every second until it's
/// found, the window closes, or the sign-in fails.
fn schedule_cookie_check(window: WebviewWindow, runtime: Arc<LoginRuntime>) {
    if runtime.cancelled.load(Ordering::SeqCst) || runtime.in_flight.swap(true, Ordering::SeqCst) {
        return;
    }
    runtime.set_phase(LoginPhase::Checking);

    std::thread::spawn(move || {
        let result = read_security_cookie(&window);
        match result {
            Ok(None) => {
                runtime.set_phase(LoginPhase::Waiting);
                runtime.in_flight.store(false, Ordering::SeqCst);
                if !runtime.cancelled.load(Ordering::SeqCst) {
                    std::thread::sleep(std::time::Duration::from_secs(1));
                    schedule_cookie_check(window, runtime);
                }
            }
            Ok(Some(cookie)) => finish_login(&window, &runtime, cookie),
            Err(error) => fail_login(&window, &runtime, error),
        }
    });
}

/// Reads the session cookie from the window, if it's set.
fn read_security_cookie(window: &WebviewWindow) -> Result<Option<RobloxCookie>, LoginError> {
    let cookies = window.cookies().map_err(|_| LoginError::CookieRead)?;
    Ok(cookies.into_iter().find_map(|cookie| {
        is_roblox_security_cookie(
            cookie.name(),
            cookie.domain(),
            cookie.secure(),
            cookie.http_only(),
        )
        .then(|| RobloxCookie(Zeroizing::new(cookie.value().to_owned())))
    }))
}

/// Validates and stores the session, clearing browsing data before storing it and closing the
/// window afterwards.
fn finish_login(window: &WebviewWindow, runtime: &LoginRuntime, cookie: RobloxCookie) {
    if runtime.cancelled.load(Ordering::SeqCst) {
        runtime.in_flight.store(false, Ordering::SeqCst);
        return;
    }

    let identity = match (runtime.validate)(&cookie) {
        Ok(identity) => identity,
        Err(error) => {
            fail_login(window, runtime, error);
            return;
        }
    };

    if window.clear_all_browsing_data().is_err() {
        fail_login(window, runtime, LoginError::Cleanup);
        return;
    }
    if runtime.cancelled.load(Ordering::SeqCst) {
        let _ = window.destroy();
        runtime.in_flight.store(false, Ordering::SeqCst);
        return;
    }
    if (runtime.store)(&identity, &cookie).is_err() {
        fail_login(window, runtime, LoginError::CredentialStore);
        return;
    }

    runtime.set_phase(LoginPhase::Complete);
    runtime.in_flight.store(false, Ordering::SeqCst);
    let _ = window.destroy();
    (runtime.notify)(LoginNotice::Complete(identity));
}

/// Marks the sign-in failed, clears browsing data, closes the window, and reports the error.
fn fail_login(window: &WebviewWindow, runtime: &LoginRuntime, error: LoginError) {
    runtime.set_phase(LoginPhase::Failed);
    runtime.cancelled.store(true, Ordering::SeqCst);
    runtime.in_flight.store(false, Ordering::SeqCst);
    let _ = window.clear_all_browsing_data();
    let _ = window.destroy();
    (runtime.notify)(LoginNotice::Failed(error));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigation_allows_only_https_roblox_hosts() {
        assert!(is_allowed_roblox_navigation(
            &"https://www.roblox.com/login".parse().unwrap()
        ));
        assert!(is_allowed_roblox_navigation(
            &"https://auth.roblox.com/".parse().unwrap()
        ));
        assert!(!is_allowed_roblox_navigation(
            &"http://www.roblox.com/login".parse().unwrap()
        ));
        assert!(!is_allowed_roblox_navigation(
            &"https://roblox.com.example.test/".parse().unwrap()
        ));
        assert!(!is_allowed_roblox_navigation(
            &"https://evilroblox.com/".parse().unwrap()
        ));
    }

    #[test]
    fn cookie_filter_requires_exact_name_security_flags_and_roblox_domain() {
        assert!(is_roblox_security_cookie(
            ".ROBLOSECURITY",
            Some(".roblox.com"),
            Some(true),
            Some(true)
        ));
        assert!(!is_roblox_security_cookie(
            ".ROBLOSECURITY",
            Some("evilroblox.com"),
            Some(true),
            Some(true)
        ));
        assert!(!is_roblox_security_cookie(
            ".ROBLOSECURITY",
            Some(".roblox.com"),
            Some(false),
            Some(true)
        ));
        assert!(!is_roblox_security_cookie(
            "session",
            Some(".roblox.com"),
            Some(true),
            Some(true)
        ));
    }

    crate::credentials::assert_not_impl!(
        RobloxCookie: Clone,
        std::fmt::Debug,
        std::fmt::Display,
        serde::Serialize
    );

    #[test]
    fn cookie_secret_has_no_debug_or_serialized_representation() {
        let cookie = RobloxCookie(Zeroizing::new("secret".to_owned()));
        assert_eq!(cookie.expose_secret(), "secret");
    }
}
