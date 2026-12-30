//! Account, player, and place commands. Compiled out of editions without the account manager.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::app_commands::{Runtime, command_error};
use crate::credentials::{CredentialStore, Secret};
use crate::login::{AccountIdentity, LoginError, LoginNotice};
use crate::models::{AccountDto, PresenceState, Settings, StoredAccount};
use crate::storage::StorageError;

/// The account and previous session to restore if saving a signed-in account fails.
type CredentialRollback = Arc<Mutex<Option<(u64, Option<Secret>)>>>;

impl Runtime {
    /// Whether the account needs to sign in again.
    pub(crate) fn session_expired(&self, account_id: u64) -> bool {
        self.expired_sessions
            .lock()
            .is_ok_and(|expired| expired.contains(&account_id))
    }

    /// Marks an account's session as expired or valid.
    pub(crate) fn set_session_expired(&self, account_id: u64, expired: bool) {
        let Ok(mut sessions) = self.expired_sessions.lock() else {
            return;
        };
        if expired && sessions.insert(account_id) {
            log::info!("Session for account {account_id} has expired");
        } else if !expired {
            sessions.remove(&account_id);
        }
    }

    /// Records what a Roblox request made with an account's session says about it. Success marks
    /// it valid and a 401 marks it expired. Other failures say nothing about the session.
    pub(crate) fn note_session<T>(
        &self,
        account_id: u64,
        result: &Result<T, crate::roblox::RobloxError>,
    ) {
        if let Some(expired) = session_verdict(result) {
            self.set_session_expired(account_id, expired);
        }
    }

    /// Reads an account's session. A missing session marks the account expired.
    pub(crate) fn session(
        &self,
        account_id: u64,
    ) -> Result<Secret, crate::credentials::CredentialError> {
        self.credentials.get(account_id).inspect_err(|error| {
            if matches!(error, crate::credentials::CredentialError::Missing) {
                self.set_session_expired(account_id, true);
            }
        })
    }
}

/// An account with its presence, as shown in the interface.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountView {
    #[serde(flatten)]
    account: AccountDto,
    presence: FrontendPresence,
    /// The account is in Roblox Studio rather than a game. Its presence is still `Playing`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    in_studio: bool,
    /// Name of the game the account is in, when game details are on.
    #[serde(skip_serializing_if = "Option::is_none")]
    game_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    game_place_id: Option<u64>,
    /// The account needs to sign in again.
    session_expired: bool,
}

/// Presence as the interface shows it.
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
enum FrontendPresence {
    Offline,
    Playing,
    /// Presence couldn't be determined.
    Warning,
}

/// Whether a Roblox response shows the session expired (`Some(true)`), valid (`Some(false)`), or
/// says nothing about it (`None`). Only a 401 means Roblox no longer accepts the session.
fn session_verdict<T>(result: &Result<T, crate::roblox::RobloxError>) -> Option<bool> {
    match result {
        Ok(_) => Some(false),
        Err(crate::roblox::RobloxError::Rejected(401)) => Some(true),
        Err(_) => None,
    }
}

/// Current Unix time in seconds.
fn now_seconds() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}

/// Checks every saved session with Roblox once, so expired ones show before they're used.
/// Network failures leave the state unchanged.
pub(crate) async fn check_sessions(runtime: &Runtime) {
    let Ok(accounts) = runtime.storage.load_accounts() else {
        return;
    };
    for account in accounts {
        let Ok(secret) = runtime.session(account.id) else {
            continue;
        };
        let result = crate::roblox::authenticated_profile(&runtime.client, &secret).await;
        runtime.note_session(account.id, &result);
    }
}

/// Fills in names and avatars for accounts saved without an avatar.
pub(crate) async fn backfill_profiles(runtime: &Runtime) {
    let Ok(accounts) = runtime.storage.load_accounts() else {
        return;
    };
    let missing: Vec<_> = accounts
        .iter()
        .filter(|account| account.avatar_url.is_none())
        .map(|account| account.id)
        .collect();
    for account_id in missing {
        let profile = match crate::roblox::public_profile(&runtime.client, account_id).await {
            Ok(profile) => profile,
            Err(error) => {
                log::warn!("Profile for account {account_id} couldn't be loaded: {error}");
                continue;
            }
        };
        let _ = runtime.storage.update_accounts(|accounts| {
            if let Some(account) = accounts.iter_mut().find(|account| account.id == account_id) {
                account.name = profile.name.clone();
                account.display_name = profile.display_name.clone();
                account.avatar_url = profile.avatar_url.clone();
            }
            Ok(())
        });
    }
}

/// Adds presence to each account.
///
/// Presence is fetched with the first session Roblox accepts. When game details are on, accounts
/// whose place is hidden from others are checked with their own session, and game names are
/// looked up.
pub(crate) async fn account_views(
    runtime: &Runtime,
    accounts: &[StoredAccount],
) -> Vec<AccountView> {
    if accounts.is_empty() {
        return Vec::new();
    }
    let ids: Vec<_> = accounts.iter().map(|account| account.id).collect();
    let mut states = None;
    for account in accounts {
        let Ok(secret) = runtime.session(account.id) else {
            continue;
        };
        let result = crate::roblox::fetch_presence_details(&runtime.client, &secret, &ids).await;
        runtime.note_session(account.id, &result);
        match result {
            Ok(found) => {
                states = Some(found);
                break;
            }
            Err(crate::roblox::RobloxError::Rejected(_)) => continue,
            Err(_) => break,
        }
    }
    let mut game_names = BTreeMap::new();
    if let Some(states) = states.as_mut() {
        for account in accounts {
            let hidden = states
                .get(&account.id)
                .is_some_and(|detail| detail.in_game() && detail.place_id.is_none());
            if !hidden {
                continue;
            }
            let Ok(secret) = runtime.session(account.id) else {
                continue;
            };
            let own =
                crate::roblox::fetch_presence_details(&runtime.client, &secret, &[account.id])
                    .await;
            runtime.note_session(account.id, &own);
            if let Some(detail) = own.ok().and_then(|own| own.into_values().next()) {
                states.insert(account.id, detail);
            }
        }
        let unnamed: BTreeSet<_> = states
            .values()
            .filter(|detail| detail.in_game() && detail.location.is_none())
            .filter_map(|detail| detail.universe_id)
            .collect();
        game_names = crate::roblox::fetch_game_names(&runtime.client, &unnamed).await;
    }
    accounts
        .iter()
        .map(|account| {
            let detail = states.as_ref().and_then(|states| states.get(&account.id));
            let presence = match detail.map(|detail| &detail.state) {
                Some(PresenceState::Offline) => FrontendPresence::Offline,
                Some(PresenceState::InGame | PresenceState::InStudio) => FrontendPresence::Playing,
                Some(PresenceState::Online | PresenceState::Unknown) | None => {
                    FrontendPresence::Warning
                }
            };
            let in_studio = detail.is_some_and(|detail| detail.state == PresenceState::InStudio);
            let detail = detail.filter(|detail| detail.in_game());
            AccountView {
                account: AccountDto::from(account),
                presence,
                in_studio,
                game_name: detail.and_then(|detail| {
                    detail.activity(detail.location.clone().or_else(|| {
                        detail
                            .universe_id
                            .and_then(|id| game_names.get(&id).cloned())
                    }))
                }),
                game_place_id: detail.and_then(|detail| detail.place_id),
                session_expired: runtime.session_expired(account.id),
            }
        })
        .collect()
}

/// Looks up names for recent places that don't have one yet and drops places Roblox doesn't
/// know. Network failures leave the name unset so the next refresh tries again.
pub(crate) async fn name_recent_places(runtime: &Runtime, settings: Settings) -> Settings {
    let mut named = BTreeMap::new();
    let mut missing = BTreeSet::new();
    for place in settings
        .recent_places
        .iter()
        .filter(|place| place.name.is_none() && !place.place_id.starts_with('@'))
    {
        let Ok(universe) =
            crate::roblox::fetch_place_universe(&runtime.client, &place.place_id).await
        else {
            continue;
        };
        let Some(universe) = universe else {
            missing.insert(place.place_id.clone());
            continue;
        };
        let ids = BTreeSet::from([universe]);
        let names = crate::roblox::fetch_game_names(&runtime.client, &ids).await;
        if let Some(name) = names.get(&universe) {
            named.insert(place.place_id.clone(), name.clone());
        }
    }
    if named.is_empty() && missing.is_empty() {
        return settings;
    }
    runtime
        .storage
        .update_settings(|saved| {
            saved
                .recent_places
                .retain(|place| !missing.contains(&place.place_id));
            for place in &mut saved.recent_places {
                if let Some(name) = named.get(&place.place_id) {
                    place.name = Some(name.clone());
                }
            }
            Ok(saved.clone())
        })
        .unwrap_or(settings)
}

/// How long saving settings waits for Roblox to confirm a new default place.
const RECENT_PLACE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3);

/// Adds a new default place to the recent list when Roblox confirms it within
/// `RECENT_PLACE_TIMEOUT`. Failures are only logged.
pub(crate) async fn remember_default_place(runtime: &Runtime, place_id: &str) {
    if place_id.is_empty() {
        return;
    }
    match tokio::time::timeout(
        RECENT_PLACE_TIMEOUT,
        remember_verified_place(runtime, place_id),
    )
    .await
    {
        Ok(Ok(())) => {}
        Ok(Err(error)) => {
            log::warn!("The default place wasn't added to recent places: {error}")
        }
        Err(_) => log::warn!(
            "The default place wasn't added to recent places: Roblox didn't answer in time"
        ),
    }
}

/// Adds a place or player to the recent list once Roblox confirms it exists. One that doesn't
/// exist, or can't be checked, isn't added. Players are saved with their username.
async fn remember_verified_place(runtime: &Runtime, place_id: &str) -> Result<(), String> {
    if let Ok(crate::roblox::JoinTarget::User(user_id)) = crate::roblox::parse_join_target(place_id)
    {
        return match crate::roblox::public_profile(&runtime.client, user_id).await {
            Ok(profile) => runtime
                .storage
                .update_settings(|settings| {
                    settings.remember_place(place_id);
                    settings.recent_places[0].name = Some(profile.name.chars().take(100).collect());
                    Ok(())
                })
                .map_err(command_error),
            Err(error) => {
                log::warn!("Player {user_id} wasn't added to recent places: {error}");
                Ok(())
            }
        };
    }
    match crate::roblox::fetch_place_universe(&runtime.client, place_id).await {
        Ok(Some(_)) => runtime
            .storage
            .update_settings(|settings| {
                settings.remember_place(place_id);
                Ok(())
            })
            .map_err(command_error),
        Ok(None) => Ok(()),
        Err(error) => {
            log::warn!("Place {place_id} wasn't added to recent places: {error}");
            Ok(())
        }
    }
}

/// Removes a place from the recent list.
#[tauri::command]
pub fn forget_recent_place(place_id: String, runtime: State<'_, Runtime>) -> Result<(), String> {
    runtime
        .storage
        .update_settings(|settings| {
            settings
                .recent_places
                .retain(|place| place.place_id != place_id);
            Ok(())
        })
        .map_err(command_error)
}

/// Reports whether Roblox knows the place. Network failures are errors, not a missing place.
#[tauri::command]
pub async fn place_exists(place_id: String, runtime: State<'_, Runtime>) -> Result<bool, String> {
    crate::roblox::fetch_place_universe(&runtime.client, &place_id)
        .await
        .map(|universe| universe.is_some())
        .map_err(command_error)
}

/// Returns icon URLs for the recent games, by place ID. Games whose icon can't be loaded are left
/// out.
#[tauri::command]
pub async fn get_recent_place_icons(
    runtime: State<'_, Runtime>,
) -> Result<BTreeMap<String, String>, String> {
    let settings = runtime.storage.load_settings().map_err(command_error)?;
    let lookups: Vec<_> = settings
        .recent_places
        .into_iter()
        .filter(|place| !place.place_id.starts_with('@'))
        .take(crate::models::RECENT_PLACES_LIMIT)
        .map(|place| {
            let client = runtime.client.clone();
            tauri::async_runtime::spawn(async move {
                let universe = crate::roblox::fetch_place_universe(&client, &place.place_id).await;
                Some((place.place_id, universe.ok()??))
            })
        })
        .collect();
    let mut universes = BTreeMap::new();
    for lookup in lookups {
        universes.extend(lookup.await.ok().flatten());
    }
    let ids = universes.values().copied().collect();
    let icons = crate::roblox::fetch_game_icons(&runtime.client, &ids).await;
    Ok(universes
        .into_iter()
        .filter_map(|(place_id, universe)| Some((place_id, icons.get(&universe)?.clone())))
        .collect())
}

/// Searches Roblox for games by name, for the place fields.
#[tauri::command]
pub async fn search_places(
    query: String,
    runtime: State<'_, Runtime>,
) -> Result<Vec<crate::roblox::PlaceMatch>, String> {
    Ok(crate::roblox::search_places(&runtime.client, &query).await)
}

/// Returns an account's online friends, read with that account's session.
#[tauri::command]
pub async fn get_online_friends(
    account_id: u64,
    runtime: State<'_, Runtime>,
) -> Result<Vec<crate::roblox::OnlineFriend>, String> {
    let secret = runtime.session(account_id).map_err(command_error)?;
    let result = crate::roblox::fetch_online_friends(&runtime.client, &secret, account_id).await;
    runtime.note_session(account_id, &result);
    result.map_err(command_error)
}

/// Rejects a game that isn't a place ID.
fn validate_game(game: Option<&str>) -> Result<(), String> {
    match game {
        Some(game) if !crate::models::is_place_id(game) => {
            Err("The game isn't valid. Can you set the destination again?".into())
        }
        _ => Ok(()),
    }
}

/// Sets or clears where a single account joins instead of the default destination, while the game
/// with place ID `game` is the default, or while no game is.
#[tauri::command]
pub async fn set_account_place(
    account_id: u64,
    place_id: Option<String>,
    game: Option<String>,
    runtime: State<'_, Runtime>,
) -> Result<(), String> {
    validate_game(game.as_deref())?;
    let place_id = match place_id.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(input) => Some(
            crate::roblox::parse_join_target(input)
                .map_err(command_error)?
                .to_string(),
        ),
    };
    runtime
        .storage
        .update_accounts(|accounts| {
            let account = accounts
                .iter_mut()
                .find(|account| account.id == account_id)
                .ok_or_else(|| {
                    StorageError::Invalid(
                        "The account wasn't found. Can you refresh the list?".into(),
                    )
                })?;
            match (game, place_id.clone()) {
                (None, place_id) => account.place_id = place_id,
                (Some(game), Some(place_id)) => {
                    account.game_places.insert(game, place_id);
                }
                (Some(game), None) => {
                    account.game_places.remove(&game);
                }
            }
            Ok(())
        })
        .map_err(command_error)?;
    if let Some(place_id) = place_id {
        remember_verified_place(&runtime, &place_id).await?;
    }
    Ok(())
}

/// Replaces an account's notes, up to 10,000 characters: its note for the game at `place_id`
/// when given, otherwise its general note. An empty game note is removed.
#[tauri::command]
pub fn update_account_notes(
    account_id: u64,
    notes: String,
    place_id: Option<String>,
    runtime: State<'_, Runtime>,
) -> Result<(), String> {
    if notes.chars().count() > crate::models::MAX_NOTE_CHARS {
        return Err("The note is too long. Can you shorten it?".into());
    }
    validate_game(place_id.as_deref())?;
    runtime
        .storage
        .update_accounts(|accounts| {
            let account = accounts
                .iter_mut()
                .find(|account| account.id == account_id)
                .ok_or_else(|| {
                    StorageError::Invalid(
                        "The account wasn't found. Can you refresh the list?".into(),
                    )
                })?;
            match place_id {
                Some(place_id) if notes.is_empty() => {
                    account.game_notes.remove(&place_id);
                }
                Some(place_id) => {
                    account.game_notes.insert(place_id, notes);
                }
                None => account.notes = notes,
            }
            Ok(())
        })
        .map_err(command_error)
}

/// Removes an account and its stored session. The account is restored if the session can't be
/// deleted.
#[tauri::command]
pub fn remove_account(account_id: u64, runtime: State<'_, Runtime>) -> Result<(), String> {
    let removed = runtime
        .storage
        .update_accounts(|accounts| {
            let index = accounts
                .iter()
                .position(|account| account.id == account_id)
                .ok_or_else(|| {
                    StorageError::Invalid(
                        "The account wasn't found. Can you refresh the list?".into(),
                    )
                })?;
            Ok((index, accounts.remove(index)))
        })
        .map_err(command_error)?;
    if let Err(error) = runtime.credentials.delete(account_id) {
        log::error!("Session for removed account {account_id} couldn't be deleted: {error}");
        let rollback = runtime.storage.update_accounts(|accounts| {
            if accounts.iter().all(|account| account.id != account_id) {
                accounts.insert(removed.0.min(accounts.len()), removed.1.clone());
            }
            Ok(())
        });
        return match rollback {
            Ok(()) => Err(command_error(error)),
            Err(_) => Err(concat!("The account was removed, but its stored session couldn't be deleted. Can you restart ", app_name!(), ", then add and remove the account again?").into()),
        };
    }
    runtime.set_session_expired(account_id, false);
    if let Err(error) = runtime.storage.update_settings(|settings| {
        for group in &mut settings.groups {
            group.account_ids.retain(|id| *id != account_id);
        }
        for tag in &mut settings.tags {
            tag.account_ids.retain(|id| *id != account_id);
            for ids in tag.games.values_mut() {
                ids.retain(|id| *id != account_id);
            }
        }
        Ok(())
    }) {
        log::warn!(
            "Removed account {account_id} couldn't be removed from its groups and tags: {error}"
        );
    }
    log::info!("Removed account {account_id}");
    Ok(())
}

/// Pins an account to the dashboard, or unpins it, while the game with place ID `game` is the
/// default destination, or while no game is.
#[tauri::command]
pub fn set_account_pinned(
    account_id: u64,
    pinned: bool,
    game: Option<String>,
    runtime: State<'_, Runtime>,
) -> Result<(), String> {
    validate_game(game.as_deref())?;
    runtime
        .storage
        .update_accounts(|accounts| {
            let account = accounts
                .iter_mut()
                .find(|account| account.id == account_id)
                .ok_or_else(|| {
                    StorageError::Invalid(
                        "The account wasn't found. Can you refresh the list?".into(),
                    )
                })?;
            match game {
                None => account.pinned = pinned,
                Some(game) if pinned => {
                    account.pinned_games.insert(game);
                }
                Some(game) => {
                    account.pinned_games.remove(&game);
                }
            }
            Ok(())
        })
        .map_err(command_error)
}

/// Finds players by username or display name.
#[tauri::command]
pub async fn search_players(
    query: String,
    runtime: State<'_, Runtime>,
) -> Result<Vec<crate::roblox::PlayerMatch>, String> {
    Ok(crate::roblox::search_players(&runtime.client, &query).await)
}

/// Rejects a social lookup or change an account would make with itself.
fn other_player(account_id: u64, user_id: u64) -> Result<(), String> {
    if account_id == user_id || user_id == 0 {
        return Err("That's the same account. Can you choose a different player?".into());
    }
    Ok(())
}

/// Returns an account's friend, follow, and block status with a player, read with that
/// account's session.
#[tauri::command]
pub async fn get_relationship(
    account_id: u64,
    user_id: u64,
    runtime: State<'_, Runtime>,
) -> Result<crate::roblox::Relationship, String> {
    other_player(account_id, user_id)?;
    let secret = runtime.session(account_id).map_err(command_error)?;
    let result =
        crate::roblox::fetch_relationship(&runtime.client, &secret, account_id, user_id).await;
    runtime.note_session(account_id, &result);
    result.map_err(command_error)
}

/// Sends a friend request, follows, blocks, or undoes one of these, as an account.
#[tauri::command]
pub async fn change_relationship(
    account_id: u64,
    user_id: u64,
    action: crate::roblox::SocialAction,
    runtime: State<'_, Runtime>,
) -> Result<(), String> {
    other_player(account_id, user_id)?;
    let secret = runtime.session(account_id).map_err(command_error)?;
    let result =
        crate::roblox::change_relationship(&runtime.client, &secret, user_id, action).await;
    runtime.note_session(account_id, &result);
    match result {
        Ok(()) => {
            log::info!("Account {account_id} changed its relationship with {user_id}: {action:?}");
            Ok(())
        }
        Err(crate::roblox::RobloxError::Rejected(status @ (400 | 403 | 429))) => {
            log::warn!(
                "Relationship change {action:?} for account {account_id} was rejected with status {status}"
            );
            Err("Roblox didn't allow the change. Does it work on roblox.com?".into())
        }
        Err(error) => Err(command_error(error)),
    }
}

/// Opens a player's Roblox profile in a window signed in as an account, for friend requests and
/// follows Roblox only allows after its own verification check.
#[tauri::command]
pub async fn open_roblox_profile(
    app: AppHandle,
    account_id: u64,
    user_id: u64,
    runtime: State<'_, Runtime>,
) -> Result<(), String> {
    other_player(account_id, user_id)?;
    let secret = runtime.session(account_id).map_err(command_error)?;
    crate::login::open_roblox_profile(&app, &secret, user_id)
        .map_err(|_| "The Roblox window couldn't open. Would trying again help?".into())
}

/// Joins each account, at `place_id` when given, then minimizes the window if that setting is on.
/// `place_id` may also be `@` and a user ID, which follows that player into their game.
#[tauri::command]
pub async fn join_accounts(
    app: AppHandle,
    account_ids: Vec<u64>,
    place_id: Option<String>,
    runtime: State<'_, Runtime>,
) -> Result<(), String> {
    if account_ids.is_empty() {
        return Err("No accounts were selected. Can you select at least one?".into());
    }
    let place_id = place_id
        .as_deref()
        .map(crate::roblox::parse_join_target)
        .transpose()
        .map_err(command_error)?
        .map(|target| target.to_string());
    let progress = |done: usize, total: usize| {
        let _ = app.emit("join-progress", json!({ "done": done, "total": total }));
    };
    let finished = join_account_ids(
        &runtime,
        &account_ids,
        true,
        place_id.as_deref(),
        Some(&progress),
    )
    .await?;
    if !finished {
        return Ok(());
    }
    let minimize = runtime
        .storage
        .load_settings()
        .is_ok_and(|settings| settings.minimize_on_join);
    if minimize && let Some(window) = app.get_webview_window(crate::lifecycle::MAIN_WINDOW_LABEL) {
        let _ = window.minimize();
    }
    Ok(())
}

/// Opens the Roblox sign-in window and waits for it, then adds or updates the signed-in account.
/// The previous session is restored if saving the account fails.
#[tauri::command]
pub async fn begin_roblox_login(
    app: AppHandle,
    expected_account_id: Option<u64>,
    runtime: State<'_, Runtime>,
) -> Result<AccountView, String> {
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    let client = runtime.client.clone();
    let credentials = Arc::clone(&runtime.credentials);
    let credential_rollback: CredentialRollback = Arc::new(Mutex::new(None));
    let rollback_for_store = Arc::clone(&credential_rollback);
    crate::login::open_roblox_login(
        &app,
        move |cookie| {
            let profile = tauri::async_runtime::block_on(crate::roblox::authenticated_profile(
                &client,
                &crate::credentials::Secret::new(cookie.expose_secret().to_owned()),
            ))
            .map_err(|error| match error {
                crate::roblox::RobloxError::Network => LoginError::Network,
                _ => LoginError::InvalidSession,
            })?;
            if expected_account_id.is_some_and(|expected| expected != profile.id) {
                return Err(LoginError::WrongAccount);
            }
            Ok(AccountIdentity {
                id: profile.id,
                name: profile.name,
                display_name: profile.display_name,
                avatar_url: profile.avatar_url,
            })
        },
        move |identity, cookie| {
            let previous = credentials.get(identity.id).ok();
            credentials
                .set(identity.id, cookie.expose_secret())
                .map_err(|_| LoginError::CredentialStore)?;
            *rollback_for_store
                .lock()
                .map_err(|_| LoginError::CredentialStore)? = Some((identity.id, previous));
            Ok(())
        },
        move |notice| {
            let _ = sender.send(notice);
        },
    )
    .map_err(command_error)?;
    let notice = tauri::async_runtime::spawn_blocking(move || receiver.recv())
        .await
        .map_err(|_| "The Roblox sign-in stopped unexpectedly. Can you try again?".to_string())?
        .map_err(|_| "The Roblox sign-in stopped unexpectedly. Can you try again?".to_string())?;
    let identity = match notice {
        LoginNotice::Complete(identity) => identity,
        LoginNotice::Failed(error) => {
            log::warn!("Roblox sign-in failed: {error}");
            return Err(command_error(error));
        }
        LoginNotice::Cancelled => {
            log::info!("Roblox sign-in was cancelled");
            return Err("The Roblox sign-in was cancelled. Can you try again?".into());
        }
    };
    let account_result = runtime.storage.update_accounts(|accounts| {
        if let Some(account) = accounts
            .iter_mut()
            .find(|account| account.id == identity.id)
        {
            account.name = identity.name.clone();
            account.display_name = identity.display_name.clone();
            account.avatar_url = identity.avatar_url.clone();
            return Ok(account.clone());
        }
        let account = StoredAccount {
            id: identity.id,
            name: identity.name,
            display_name: identity.display_name,
            avatar_url: identity.avatar_url,
            notes: String::new(),
            game_notes: Default::default(),
            added_at: now_seconds(),
            last_played_at: None,
            play_count: 0,
            widget_data: BTreeMap::new(),
            place_id: None,
            game_places: Default::default(),
            last_place_id: None,
            pinned: false,
            pinned_games: Default::default(),
            extra: serde_json::Map::new(),
        };
        accounts.push(account.clone());
        Ok(account)
    });
    let account = match account_result {
        Ok(account) => {
            if let Ok(mut rollback) = credential_rollback.lock() {
                rollback.take();
            }
            log::info!("Signed in account {}", account.id);
            runtime.set_session_expired(account.id, false);
            account
        }
        Err(error) => {
            log::error!(
                "Signed-in account couldn't be saved, restoring its previous session: {error}"
            );
            if let Ok(mut rollback) = credential_rollback.lock()
                && let Some((account_id, previous)) = rollback.take()
            {
                if let Some(secret) = previous {
                    let _ = runtime.credentials.set(account_id, secret.expose());
                } else {
                    let _ = runtime.credentials.delete(account_id);
                }
            }
            return Err(command_error(error));
        }
    };
    Ok(AccountView {
        account: AccountDto::from(&account),
        presence: FrontendPresence::Warning,
        in_studio: false,
        game_name: None,
        game_place_id: None,
        session_expired: false,
    })
}

/// Joins each account at `place_id` when given, otherwise at its own place or the default place.
/// A player target follows that player, and fails for any account that can see they aren't in a
/// game.
///
/// `progress` is called with the number of the account being joined and the total. Returns
/// `false` when `cancel_join` stopped the join before every account was launched.
pub(crate) async fn join_account_ids(
    runtime: &Runtime,
    account_ids: &[u64],
    record_play: bool,
    place_id: Option<&str>,
    progress: Option<&(dyn Fn(usize, usize) + Sync)>,
) -> Result<bool, String> {
    let generation = runtime.join_generation.load(Ordering::SeqCst);
    let cancelled = || runtime.join_generation.load(Ordering::SeqCst) != generation;
    let cancelled_account = |id: u64, take: bool| {
        runtime.cancelled_joins.lock().is_ok_and(|mut set| {
            if take {
                set.remove(&id)
            } else {
                set.contains(&id)
            }
        })
    };
    if let Ok(mut set) = runtime.cancelled_joins.lock() {
        for id in account_ids {
            set.remove(id);
        }
    }
    let settings = runtime.storage.load_settings().map_err(command_error)?;
    let default_place = crate::roblox::parse_join_target(&settings.place_id).ok();
    let accounts = runtime.storage.load_accounts().map_err(command_error)?;
    let mut expired = Vec::new();
    let mut delay = std::time::Duration::ZERO;
    'accounts: for (index, id) in account_ids.iter().enumerate() {
        if cancelled() {
            log::info!(
                "Join stopped before account {} of {}",
                index + 1,
                account_ids.len()
            );
            return Ok(false);
        }
        if cancelled_account(*id, true) {
            log::info!("Join for account {id} was cancelled");
            continue;
        }
        if let Some(progress) = progress {
            progress(index + 1, account_ids.len());
        }
        let Some(account) = accounts.iter().find(|account| account.id == *id) else {
            return Err("An account wasn't found. Can you refresh the widget?".into());
        };
        if runtime.session_expired(*id) {
            expired.push(account.display_name.clone());
            continue;
        }
        let target = match place_id.or(account.destination(settings.current_game())) {
            Some(place_id) => crate::roblox::parse_join_target(place_id).map_err(command_error)?,
            None => default_place.clone().ok_or_else(|| {
                "No place is set to join. Can you set one on the Accounts page?".to_string()
            })?,
        };
        let secret = match runtime.session(*id) {
            Ok(secret) => secret,
            Err(crate::credentials::CredentialError::Missing) => {
                expired.push(account.display_name.clone());
                continue;
            }
            Err(error) => {
                log::warn!("Session for account {id} couldn't be read: {error}");
                return Err(command_error(error));
            }
        };
        let place_id = match &target {
            crate::roblox::JoinTarget::Place(place_id) => Some(place_id.clone()),
            crate::roblox::JoinTarget::User(user_id) => {
                followed_place(runtime, &secret, *id, *user_id).await?
            }
        };
        match &target {
            crate::roblox::JoinTarget::Place(place_id) => {
                log::info!("Joining place {place_id} as account {id}")
            }
            crate::roblox::JoinTarget::User(user_id) => {
                log::info!("Following player {user_id} as account {id}")
            }
        }
        let mut attempt = 0;
        let uri = loop {
            match crate::roblox::build_join_uri(&runtime.client, &secret, &target).await {
                Ok(uri) => break uri,
                Err(error @ crate::roblox::RobloxError::InvalidPlace) => {
                    log::warn!("Target {target} isn't joinable: {error}");
                    return Err(command_error(error));
                }
                Err(error @ crate::roblox::RobloxError::Rejected(401)) => {
                    runtime.note_session(*id, &Err::<(), _>(error));
                    expired.push(account.display_name.clone());
                    continue 'accounts;
                }
                Err(error) => {
                    attempt += 1;
                    if attempt > LAUNCH_RETRIES {
                        log::warn!("Join ticket for account {id} failed after retries: {error}");
                        return Err(command_error(error));
                    }
                    log::info!("Join ticket for account {id} failed, retrying: {error}");
                    delay = next_launch_delay(delay);
                    tokio::time::sleep(delay).await;
                }
            }
        };
        if cancelled() {
            log::info!("Join stopped before account {id} opened Roblox");
            return Ok(false);
        }
        if cancelled_account(*id, true) {
            log::info!("Join for account {id} was cancelled before Roblox opened");
            continue;
        }
        crate::app_commands::prepare_roblox_launch(runtime, settings.multi_instance)?;
        if settings.multi_instance && cfg!(target_os = "macos") {
            crate::multi_instance::open_new_roblox_instance(Some(&uri)).inspect_err(|error| {
                log::warn!("A separate Roblox client couldn't be started: {error}")
            })?;
        } else {
            opener::open(uri).map_err(|error| {
                log::error!("Roblox couldn't be opened: {error}");
                "Roblox couldn't be opened. Is Roblox installed?".to_string()
            })?;
        }
        if record_play {
            runtime
                .storage
                .update_accounts(|accounts| {
                    let account = accounts
                        .iter_mut()
                        .find(|account| account.id == *id)
                        .ok_or_else(|| {
                            StorageError::Invalid(
                                "The launched account wasn't found. Can you refresh the list?"
                                    .into(),
                            )
                        })?;
                    account
                        .record_play(now_seconds(), place_id.as_deref())
                        .map_err(StorageError::Invalid)
                })
                .map_err(command_error)?;
        }
        if index + 1 < account_ids.len() {
            let next = account_ids[index + 1];
            wait_until_in_game(runtime, &secret, *id, || {
                cancelled() || cancelled_account(next, false)
            })
            .await;
        }
    }
    match expired.as_slice() {
        [] => Ok(true),
        [name] => Err(format!(
            "{name} didn't join because its session expired. Can you sign in again from the Accounts page?"
        )),
        names => Err(format!(
            "{} didn't join because their sessions expired. Can you sign them in again from the Accounts page?",
            names.join(", ")
        )),
    }
}

/// Returns a followed player's place when the joining account can see it. Only Roblox Studio stops
/// the join: privacy settings report a player in game as online or offline to accounts that can't
/// see their game, and the Roblox client reports a failed follow itself.
async fn followed_place(
    runtime: &Runtime,
    secret: &Secret,
    account_id: u64,
    user_id: u64,
) -> Result<Option<String>, String> {
    let result = crate::roblox::fetch_presence_details(&runtime.client, secret, &[user_id]).await;
    runtime.note_session(account_id, &result);
    let detail = match result {
        Ok(mut details) => details.remove(&user_id),
        Err(error) => {
            log::info!("Presence of player {user_id} couldn't be checked: {error}");
            None
        }
    };
    match detail.map(|detail| (detail.state, detail.place_id)) {
        Some((crate::models::PresenceState::InStudio, _)) => {
            Err("The player is in Roblox Studio. Can you try again once they're in a game?".into())
        }
        Some((_, place_id)) => Ok(place_id.map(|id| id.to_string())),
        None => Ok(None),
    }
}

/// How often a join waiting between accounts checks whether it was stopped.
const CANCEL_POLL: std::time::Duration = std::time::Duration::from_millis(100);

/// Cancels the joins in progress for `account_ids`, or every join in progress when it's `None`.
/// An account that already opened Roblox stays in game.
#[tauri::command]
pub fn cancel_join(account_ids: Option<Vec<u64>>, runtime: State<'_, Runtime>) {
    match account_ids {
        None => {
            runtime.join_generation.fetch_add(1, Ordering::SeqCst);
            log::info!("Joins in progress were stopped");
        }
        Some(ids) => {
            if let Ok(mut set) = runtime.cancelled_joins.lock() {
                set.extend(ids.iter().copied());
            }
            log::info!("Joins were cancelled for {} accounts", ids.len());
        }
    }
}

/// First wait before a ticket request is retried.
const FIRST_LAUNCH_DELAY: std::time::Duration = std::time::Duration::from_secs(1);
/// Longest gap between launches after failures.
const MAX_LAUNCH_DELAY: std::time::Duration = std::time::Duration::from_secs(5);
/// Ticket requests retried per account before the join fails.
const LAUNCH_RETRIES: u32 = 3;

/// Doubles a retry wait, from one second up to five.
fn next_launch_delay(current: std::time::Duration) -> std::time::Duration {
    (current * 2).clamp(FIRST_LAUNCH_DELAY, MAX_LAUNCH_DELAY)
}

/// How often the queue checks whether the account it launched is in game.
const QUEUE_POLL: std::time::Duration = std::time::Duration::from_secs(2);
/// Longest the queue waits for one account before launching the next, for a client that crashed
/// or never finished loading.
const QUEUE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);

/// Waits until Roblox reports `account_id` in game, `stop` returns `true`, or [`QUEUE_TIMEOUT`]
/// passes. An account that was already in game counts as joined at once, because Roblox keeps
/// reporting its old server until the new client takes over.
async fn wait_until_in_game(
    runtime: &Runtime,
    secret: &Secret,
    account_id: u64,
    stop: impl Fn() -> bool,
) {
    let deadline = tokio::time::Instant::now() + QUEUE_TIMEOUT;
    let mut next_check = tokio::time::Instant::now() + QUEUE_POLL;
    while !stop() && tokio::time::Instant::now() < deadline {
        if tokio::time::Instant::now() >= next_check {
            next_check = tokio::time::Instant::now() + QUEUE_POLL;
            let result =
                crate::roblox::fetch_presence(&runtime.client, secret, &[account_id]).await;
            runtime.note_session(account_id, &result);
            if result.is_ok_and(|states| {
                states.get(&account_id) == Some(&crate::models::PresenceState::InGame)
            }) {
                return;
            }
        }
        tokio::time::sleep(CANCEL_POLL).await;
    }
    if !stop() {
        log::info!(
            "Account {account_id} wasn't in game after {} seconds; launching the next account",
            QUEUE_TIMEOUT.as_secs()
        );
    }
}

/// Returns each account's presence for a widget, read with the first session Roblox accepts.
pub(crate) async fn widget_roblox_status(runtime: &Runtime) -> Result<Value, String> {
    let accounts = runtime.storage.load_accounts().map_err(command_error)?;
    let ids: Vec<_> = accounts.iter().map(|account| account.id).collect();
    for account in &accounts {
        let Ok(secret) = runtime.credentials.get(account.id) else {
            continue;
        };
        match crate::roblox::fetch_presence(&runtime.client, &secret, &ids).await {
            Ok(states) => return Ok(json!(states)),
            Err(crate::roblox::RobloxError::Rejected(_)) => continue,
            Err(error) => return Err(command_error(error)),
        }
    }
    Err("No signed-in account could check Roblox status. Can you sign in again?".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_401_marks_a_session_expired() {
        use crate::roblox::RobloxError;
        assert_eq!(session_verdict(&Ok::<(), RobloxError>(())), Some(false));
        assert_eq!(
            session_verdict::<()>(&Err(RobloxError::Rejected(401))),
            Some(true)
        );
        for error in [
            RobloxError::Rejected(403),
            RobloxError::Rejected(429),
            RobloxError::Rejected(500),
            RobloxError::Network,
            RobloxError::InvalidResponse,
        ] {
            assert_eq!(session_verdict::<()>(&Err(error)), None);
        }
    }

    #[test]
    fn launch_delay_backs_off_from_one_to_five_seconds() {
        let delays: Vec<_> = std::iter::successors(Some(FIRST_LAUNCH_DELAY), |delay| {
            Some(next_launch_delay(*delay))
        })
        .take(5)
        .map(|delay| delay.as_secs())
        .collect();
        assert_eq!(delays, [1, 2, 4, 5, 5]);
    }
}
