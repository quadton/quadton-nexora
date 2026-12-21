//! Tauri 2 shell for Quadton Nexora.
//!
//! Every command is an explicit allow-listed function that calls `nexora-core`. The React client
//! never receives generic filesystem, shell, or HTTP access. Local SQLite lives in the platform
//! app-data directory; cloud tokens and the optional Steam Web API key live in the OS keychain.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};
use tauri::{Manager, State};
use tracing_subscriber::EnvFilter;

use nexora_core::adapters::OwnershipCredentials;
use nexora_core::auth::{resolve_cloud_url, CloudContext, CLOUD_URL_ENV};
use nexora_core::error::{NexoraError, Result as CoreResult};
use nexora_core::extensions::Capability;
use nexora_core::http::ReqwestHttp;
use nexora_core::launcher::{watch_process_names, LaunchRequest};
use nexora_core::library::ManualGameInput;
use nexora_core::models::{BacklogStatus, LaunchMethod, Platform};
use nexora_core::monitor::{SessionTracker, SystemProcessProbe, TRACKER_INTERVAL_SECONDS};
use nexora_core::preferences::{DashboardWidget, ProfileImageKind, WishlistInput};
use nexora_core::secrets::{KeyringSecretStore, SteamCredentialVault, SteamCredentials};
use nexora_core::steam_web::{
    keyring_steam_web_session_vault, mark_steam_disconnected, SteamMetadataReport, SteamWebSession,
    SteamWebSessionVault, SteamWebSyncReport, WebviewCookie, STEAM_LOGIN_URL,
};
use nexora_core::sync::SyncEngine;
use nexora_core::token_store::KeyringTokenStore;
use nexora_core::NexoraCore;

const DATA_DIR_ENV: &str = "NEXORA_DATA_DIR";
/// Release builds bake in the https:// API URL supplied as NEXORA_CLOUD_URL at build time.
/// Debug builds fall back to the loopback development default when this is unset.
const BUILD_TIME_CLOUD_URL: Option<&str> = option_env!("NEXORA_CLOUD_URL");
const DEVICE_NAME: &str = "Nexora Desktop";
const STEAM_SECRET_ACCOUNT: &str = "steam-web-api";
/// Label of the separate sign-in webview window. It is closed and cleared after cookie capture.
const STEAM_SIGNIN_LABEL: &str = "steam-signin";
/// The sign-in window waits at most five minutes for the user to finish Steam login or QR scan.
const STEAM_SIGNIN_TIMEOUT: Duration = Duration::from_secs(300);

struct AppState {
    core: NexoraCore,
    tracker: Arc<Mutex<SessionTracker>>,
    /// Wakes the process monitor immediately after a launch; idle polls use the slow interval.
    monitor_tx: Sender<()>,
    cloud: Option<Arc<CloudContext>>,
    sync: Option<Arc<SyncEngine>>,
    steam_vault: SteamCredentialVault,
    steam_session_vault: SteamWebSessionVault,
    cloud_error: Option<String>,
}

impl AppState {
    fn cloud(&self) -> CoreResult<&Arc<CloudContext>> {
        self.cloud.as_ref().ok_or_else(|| {
            NexoraError::Auth(
                self.cloud_error
                    .clone()
                    .unwrap_or_else(|| "Syncing is not set up.".into()),
            )
        })
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LaunchProfileInput {
    game_id: String,
    installation_id: Option<String>,
    name: String,
    launch_method: String,
    arguments: Vec<String>,
    is_default: bool,
}

fn build_cloud_context() -> CoreResult<CloudContext> {
    let runtime_override = std::env::var(CLOUD_URL_ENV).ok();
    let base_url = resolve_cloud_url(
        runtime_override.as_deref(),
        BUILD_TIME_CLOUD_URL,
        cfg!(debug_assertions),
    )?;
    let http = Arc::new(ReqwestHttp::new()?);
    let tokens = Arc::new(KeyringTokenStore);
    CloudContext::new(&base_url, http, tokens)
}

fn device_platform() -> &'static str {
    std::env::consts::OS
}

fn refresh_catalog_with(
    cloud: &CloudContext,
    prefs: &nexora_core::preferences::PreferencesService,
) {
    match cloud.fetch_catalog() {
        Ok(games) => {
            if let Err(error) = prefs.set_catalog_cache(&games, Utc::now()) {
                tracing::warn!("could not store discovery catalog cache: {error}");
            }
        }
        Err(error) => tracing::debug!("discovery catalog not refreshed: {error}"),
    }
}

fn refresh_catalog_best_effort(state: &AppState) {
    if let Some(cloud) = &state.cloud {
        refresh_catalog_with(cloud, &state.core.preferences);
    }
}

/// Background process monitor. It polls only while a launched game is being watched, with an
/// immediate wake-up after launch, and records detected playtime when the process starts/exits.
fn spawn_monitor(tracker: Arc<Mutex<SessionTracker>>, rx: Receiver<()>) {
    let spawned = std::thread::Builder::new()
        .name("nexora-process-monitor".into())
        .spawn(move || loop {
            // An idle timeout with no watches does no process table scan.
            let _ = rx.recv_timeout(Duration::from_secs(TRACKER_INTERVAL_SECONDS));
            while rx.try_recv().is_ok() {}
            let pending = tracker
                .lock()
                .map(|guard| guard.has_pending_work())
                .unwrap_or(false);
            if !pending {
                continue;
            }
            let events = {
                let mut guard = match tracker.lock() {
                    Ok(guard) => guard,
                    Err(_) => return,
                };
                guard.poll(Utc::now())
            };
            match events {
                Ok(events) => {
                    for event in events {
                        tracing::info!(
                            kind = %event.kind,
                            game_id = %event.game_id,
                            session_id = %event.session_id,
                            duration_seconds = ?event.duration_seconds,
                            "detected playtime session event"
                        );
                    }
                }
                Err(error) => tracing::warn!("process monitor poll failed: {error}"),
            }
        });
    if let Err(error) = spawned {
        tracing::error!("could not start process monitor thread: {error}");
    }
}

fn active_session(state: &AppState) -> CoreResult<Option<Value>> {
    let active = state.core.playtime.active_game_ids()?.into_iter().next();
    Ok(active.map(|(_session_id, game_id, started_at)| {
        json!({ "gameId": game_id, "startedAt": started_at, "source": "desktop" })
    }))
}

fn build_snapshot(state: &AppState) -> CoreResult<Value> {
    let now = Utc::now();
    let account = state.core.db.get_account_cache()?;
    let profile = state.core.preferences.profile()?;
    let sync = match &state.sync {
        Some(engine) => serde_json::to_value(engine.status()?)?,
        None => json!({
            "pending": 0,
            "failed": 0,
            "lastPullCursor": 0,
            "lastSyncAt": null,
            "lastError": state.cloud_error,
        }),
    };
    Ok(json!({
        "appVersion": nexora_core::APP_VERSION,
        "mode": "desktop",
        "account": account.map(|a| json!({
            "userId": a.user_id,
            "email": a.email,
            "displayName": a.display_name,
        })),
        "games": state.core.library.list_games(&Default::default())?,
        "collections": state.core.library.list_collections()?,
        "backlog": state.core.backlog.overview()?,
        "playtime": state.core.playtime.report(now)?,
        "themes": state.core.themes.list_themes()?,
        "activeThemeId": state.core.themes.active_id()?,
        "extensions": state.core.extensions.list()?,
        "platforms": state.core.adapters.descriptors(),
        "platformAccounts": state.core.library.platform_accounts()?,
        "sync": sync,
        "profile": profile,
        "dashboard": state.core.preferences.dashboard()?,
        "wishlist": state.core.preferences.wishlist()?,
        "catalog": state.core.preferences.catalog()?,
        "activeSession": active_session(state)?,
        // Social features and achievement providers are not implemented in 0.1. The desktop
        // build reports empty lists instead of bundled sample rows.
        "friends": [],
        "activityFeed": [],
        "achievements": [],
        "appearance": state.core.preferences.appearance()?,
        "featuredGameId": state.core.preferences.featured_game()?,
        "activeTheme": state.core.themes.active_theme()?,
    }))
}

// ---------- Snapshot & library ----------

#[tauri::command]
fn get_bootstrap(state: State<'_, AppState>) -> CoreResult<Value> {
    build_snapshot(&state)
}

#[tauri::command]
fn get_active_session(state: State<'_, AppState>) -> CoreResult<Option<Value>> {
    active_session(&state)
}

#[tauri::command]
fn get_game_detail(state: State<'_, AppState>, game_id: String) -> CoreResult<Value> {
    let game = state.core.library.get_game(&game_id)?;
    let mut detail = serde_json::to_value(game)?;
    detail["platformPlaytime"] =
        serde_json::to_value(state.core.library.platform_playtime(&game_id)?)?;
    Ok(detail)
}

#[tauri::command]
fn set_favorite(state: State<'_, AppState>, game_id: String, favorite: bool) -> CoreResult<()> {
    state
        .core
        .library
        .set_favorite(&game_id, favorite, Utc::now())
}

#[tauri::command]
fn set_backlog(
    state: State<'_, AppState>,
    game_id: String,
    status: Option<BacklogStatus>,
    progress_percent: Option<i64>,
    notes: Option<String>,
) -> CoreResult<()> {
    let now = Utc::now();
    match status {
        Some(status) => {
            state
                .core
                .backlog
                .set_status(&game_id, status, notes.as_deref(), progress_percent, now)
        }
        None => state.core.backlog.remove(&game_id, now),
    }
}

#[tauri::command]
fn set_backlog_progress(
    state: State<'_, AppState>,
    game_id: String,
    progress_percent: i64,
    notes: Option<String>,
) -> CoreResult<()> {
    state
        .core
        .backlog
        .set_progress(&game_id, progress_percent, notes.as_deref(), Utc::now())
}

#[tauri::command]
fn save_launch_profile(state: State<'_, AppState>, input: LaunchProfileInput) -> CoreResult<()> {
    let method: LaunchMethod = input.launch_method.parse()?;
    state.core.library.save_launch_profile(
        &input.game_id,
        input.installation_id.as_deref(),
        &input.name,
        method,
        &input.arguments,
        input.is_default,
        Utc::now(),
    )?;
    Ok(())
}

#[tauri::command(async)]
fn launch_game(
    state: State<'_, AppState>,
    game_id: String,
    installation_id: Option<String>,
    profile_id: Option<String>,
) -> CoreResult<Value> {
    let now = Utc::now();
    let outcome = state.core.launcher.launch(
        &LaunchRequest {
            game_id: game_id.clone(),
            installation_id,
            profile_id,
            extra_arguments: None,
        },
        now,
    )?;
    let detail = state.core.library.get_game(&game_id)?;
    if let Some(installation) = detail
        .installations
        .iter()
        .find(|item| item.id == outcome.installation_id)
    {
        let names = watch_process_names(installation.executable_path.as_deref());
        let watched = state.tracker.lock().map(|mut tracker| {
            tracker.watch_game(
                &game_id,
                Some(&outcome.installation_id),
                names,
                Some(&installation.install_path),
                now,
                chrono::Duration::hours(2),
            );
        });
        match watched {
            Ok(()) => {
                let _ = state.monitor_tx.send(());
            }
            Err(_) => tracing::warn!(
                game_id,
                "process monitor lock unavailable; playtime session not watched"
            ),
        }
    } else {
        tracing::warn!(
            game_id,
            "launch outcome installation was not found for process watch"
        );
    }
    Ok(json!({ "displayCommand": outcome.display_command }))
}

#[tauri::command(async)]
fn scan_platform(
    state: State<'_, AppState>,
    platform: Platform,
) -> CoreResult<nexora_core::models::ScanReport> {
    state.core.scan_platform(platform, Utc::now())
}

#[tauri::command(async)]
fn connect_steam_ownership(
    state: State<'_, AppState>,
    api_key: String,
    steam_id: String,
) -> CoreResult<nexora_core::models::OwnershipReport> {
    let steam_id = steam_id.trim().to_string();
    if steam_id.is_empty() {
        return Err(NexoraError::Validation(
                            "Enter your Steam ID. It is the long number in your Steam profile link.".into(),
        ));
    }
    let credentials = if api_key.trim().is_empty() {
        let stored = state.steam_vault.load()?.ok_or_else(|| {
            NexoraError::Validation(
                "Enter your Steam key to connect owned games. Installed games work without a key.".into(),
            )
        })?;
        if stored.steam_id != steam_id {
            return Err(NexoraError::Validation(
                "This Steam ID does not match the saved Steam details. Enter the Steam key again to verify this account.".into(),
            ));
        }
        stored
    } else {
        SteamCredentials { api_key, steam_id }.normalized()
    };
    credentials.validate()?;
    let report = state.core.sync_platform_ownership(
        Platform::Steam,
        &OwnershipCredentials {
            account_id: credentials.steam_id.clone(),
            api_key: credentials.api_key.clone(),
        },
        "Steam account",
        Utc::now(),
    )?;
    // Only a successful official API check is allowed to persist the key.
    state.steam_vault.save(&credentials)?;
    refresh_catalog_best_effort(&state);
    Ok(report)
}

// ---------- Steam web sign-in (no Web API key, no public profile) ----------
//
// The user signs in inside a separate webview window that loads the real Steam login page
// (QR sign-in or email/password plus Steam Guard). The shell only reads the session cookies
// needed for the two read-only library requests, stores them in the OS credential store, clears
// the webview browsing data, and closes the window. Steam requests run only from the Connect
// and Refresh commands below: there is no background timer and no write action.

fn read_steam_webview_cookies(window: &tauri::WebviewWindow) -> Vec<WebviewCookie> {
    let mut cookies = Vec::new();
    for url in ["https://store.steampowered.com/", "https://steamcommunity.com/"] {
        let Ok(parsed) = url.parse::<tauri::Url>() else {
            continue;
        };
        let Ok(found) = window.cookies_for_url(parsed) else {
            continue;
        };
        for cookie in found {
            cookies.push(WebviewCookie {
                name: cookie.name().to_string(),
                value: cookie.value().to_string(),
                domain: cookie.domain().unwrap_or("").to_string(),
                path: cookie.path().unwrap_or("/").to_string(),
            });
        }
    }
    cookies
}

fn open_steam_signin_window(app: &tauri::AppHandle) -> CoreResult<tauri::WebviewWindow> {
    if let Some(existing) = app.get_webview_window(STEAM_SIGNIN_LABEL) {
        let _ = existing.close();
    }
    let url: tauri::Url = STEAM_LOGIN_URL
        .parse()
        .map_err(|_| NexoraError::Auth("Could not open the Steam sign-in page.".into()))?;
    tauri::webview::WebviewWindowBuilder::new(app, STEAM_SIGNIN_LABEL, tauri::WebviewUrl::External(url))
        .title("Sign in to Steam · Quadton Nexora")
        .inner_size(540.0, 780.0)
        .min_inner_size(420.0, 620.0)
        .center()
        .build()
        .map_err(|error| NexoraError::Auth(format!("Could not open the Steam sign-in window. {error}")))
}

/// Waits on a dedicated thread until Steam login cookies appear, the user closes the window, or
/// the timeout ends. On Windows the cookie API must not run on the main thread or event handler.
fn wait_for_steam_login(app: tauri::AppHandle, window: tauri::WebviewWindow) -> CoreResult<SteamWebSession> {
    let deadline = Instant::now() + STEAM_SIGNIN_TIMEOUT;
    loop {
        if app.get_webview_window(STEAM_SIGNIN_LABEL).is_none() {
            return Err(NexoraError::Auth(
                "Steam sign-in was closed before it finished. Try again.".into(),
            ));
        }
        let cookies = read_steam_webview_cookies(&window);
        if let Ok(session) = SteamWebSession::from_cookies(&cookies) {
            return Ok(session);
        }
        if Instant::now() >= deadline {
            return Err(NexoraError::Auth("Steam sign-in timed out. Try again.".into()));
        }
        std::thread::sleep(Duration::from_millis(600));
    }
}

/// Opens the Steam sign-in window, waits for login, saves the cookies in the OS credential store,
/// and reads the owned Steam library once. Runs only on an explicit user action.
#[tauri::command(async)]
fn connect_steam_web(app: tauri::AppHandle, state: State<'_, AppState>) -> CoreResult<SteamWebSyncReport> {
    let window = open_steam_signin_window(&app)?;
    let (tx, rx) = mpsc::channel();
    let app_for_wait = app.clone();
    let window_for_wait = window.clone();
    std::thread::Builder::new()
        .name("nexora-steam-signin".into())
        .spawn(move || {
            let _ = tx.send(wait_for_steam_login(app_for_wait, window_for_wait));
        })
        .map_err(|error| NexoraError::Internal(format!("Could not start Steam sign-in. {error}")))?;
    let session = rx
        .recv_timeout(STEAM_SIGNIN_TIMEOUT + Duration::from_secs(15))
        .map_err(|_| NexoraError::Auth("Steam sign-in timed out. Try again.".into()))?;
    // Remove Steam cookies from the webview store; from here on they live only in the OS vault.
    let _ = window.clear_all_browsing_data();
    let _ = window.close();
    let session = session?;
    state.steam_session_vault.save(&session)?;
    match state.core.sync_steam_web_session(&session, Utc::now()) {
        Ok(report) => {
            refresh_catalog_best_effort(&state);
            Ok(report)
        }
        Err(error) => {
            if matches!(error, NexoraError::Auth(_)) {
                let _ = state.steam_session_vault.clear();
            }
            Err(error)
        }
    }
}

/// Reads the Steam library again with the saved session. User-triggered only; no timer.
#[tauri::command(async)]
fn refresh_steam_web(state: State<'_, AppState>) -> CoreResult<SteamWebSyncReport> {
    let session = state.steam_session_vault.load()?.ok_or_else(|| {
        NexoraError::Auth("Steam is not connected. Sign in to Steam again.".into())
    })?;
    match state.core.sync_steam_web_session(&session, Utc::now()) {
        Ok(report) => {
            refresh_catalog_best_effort(&state);
            Ok(report)
        }
        Err(error) => {
            if matches!(error, NexoraError::Auth(_)) {
                let _ = state.steam_session_vault.clear();
            }
            Err(error)
        }
    }
}

/// One read-only public lookup for saved Steam games with a placeholder title or no artwork.
/// Runs only when the library loads and Steam is connected. No cookies are sent.
#[tauri::command(async)]
fn repair_steam_metadata(state: State<'_, AppState>) -> CoreResult<SteamMetadataReport> {
    if state.steam_session_vault.load()?.is_none() {
        return Ok(SteamMetadataReport::default());
    }
    state.core.repair_steam_metadata(Utc::now())
}

/// Deletes the Steam session cookies from the OS credential store. Local games stay.
#[tauri::command]
fn disconnect_steam(state: State<'_, AppState>) -> CoreResult<()> {
    state.steam_session_vault.clear()?;
    mark_steam_disconnected(&state.core.library, Utc::now())
}

#[tauri::command]
fn add_manual_game(state: State<'_, AppState>, input: ManualGameInput) -> CoreResult<String> {
    state.core.library.add_manual_game(input, Utc::now())
}

#[tauri::command]
fn create_collection(
    state: State<'_, AppState>,
    name: String,
    description: Option<String>,
    color: Option<String>,
) -> CoreResult<()> {
    state.core.library.create_collection(
        &name,
        description.as_deref(),
        color.as_deref(),
        Utc::now(),
    )?;
    Ok(())
}

#[tauri::command]
fn set_collection_games(
    state: State<'_, AppState>,
    collection_id: String,
    game_ids: Vec<String>,
) -> CoreResult<()> {
    state
        .core
        .library
        .set_collection_games(&collection_id, &game_ids, Utc::now())
}

// ---------- Themes & extensions ----------

#[tauri::command]
fn activate_theme(state: State<'_, AppState>, theme_id: String) -> CoreResult<()> {
    state.core.themes.activate(&theme_id)
}

#[tauri::command]
fn install_theme(state: State<'_, AppState>, json: String) -> CoreResult<()> {
    state.core.themes.install(&json, Utc::now())?;
    Ok(())
}

#[tauri::command]
fn remove_theme(state: State<'_, AppState>, theme_id: String) -> CoreResult<()> {
    state.core.themes.remove(&theme_id)
}

#[tauri::command]
fn set_extension_enabled(
    state: State<'_, AppState>,
    extension_id: String,
    enabled: bool,
) -> CoreResult<()> {
    state
        .core
        .extensions
        .set_enabled(&extension_id, enabled, Utc::now())
}

#[tauri::command]
fn set_extension_permission(
    state: State<'_, AppState>,
    extension_id: String,
    capability: String,
    granted: bool,
) -> CoreResult<()> {
    let capability: Capability = capability.parse()?;
    let now = Utc::now();
    if granted {
        state
            .core
            .extensions
            .grant_permission(&extension_id, capability, now)
    } else {
        state
            .core
            .extensions
            .revoke_permission(&extension_id, capability, now)
    }
}

#[tauri::command(async)]
fn run_extension(state: State<'_, AppState>, extension_id: String) -> CoreResult<Value> {
    let result = state.core.extensions.run(&extension_id, "{}")?;
    serde_json::to_value(result).map_err(NexoraError::from)
}

// ---------- Profile, dashboard, appearance, wishlist ----------

#[tauri::command]
fn update_profile(state: State<'_, AppState>, patch: Value) -> CoreResult<()> {
    state.core.preferences.update_profile(&patch, Utc::now())?;
    Ok(())
}

/// Stores a client-resized profile picture (`avatar`) or `banner` as a PNG/JPEG/WebP data URL.
/// The image is saved in local SQLite, works offline, and queues the profile for sync.
#[tauri::command]
fn set_profile_image(state: State<'_, AppState>, kind: String, data_url: String) -> CoreResult<()> {
    let kind = ProfileImageKind::parse(&kind)?;
    state.core.preferences.set_profile_image(kind, &data_url, Utc::now())?;
    Ok(())
}

/// Removes the uploaded picture or banner so the avatar color fallback applies again.
#[tauri::command]
fn remove_profile_image(state: State<'_, AppState>, kind: String) -> CoreResult<()> {
    let kind = ProfileImageKind::parse(&kind)?;
    state.core.preferences.remove_profile_image(kind, Utc::now())?;
    Ok(())
}

#[tauri::command]
fn set_dashboard(state: State<'_, AppState>, layout: Vec<DashboardWidget>) -> CoreResult<()> {
    state.core.preferences.set_dashboard(&layout, Utc::now())?;
    Ok(())
}

#[tauri::command]
fn set_appearance(state: State<'_, AppState>, patch: Value) -> CoreResult<()> {
    state.core.preferences.set_appearance(&patch, Utc::now())?;
    Ok(())
}

#[tauri::command]
fn set_featured_game(state: State<'_, AppState>, game_id: String) -> CoreResult<()> {
    state
        .core
        .preferences
        .set_featured_game(&game_id, Utc::now())
}

#[tauri::command]
fn add_wishlist(state: State<'_, AppState>, input: WishlistInput) -> CoreResult<()> {
    state.core.preferences.add_wishlist(input, Utc::now())
}

#[tauri::command]
fn remove_wishlist(state: State<'_, AppState>, game_id: String) -> CoreResult<()> {
    state.core.preferences.remove_wishlist(&game_id)
}

// ---------- Auth & sync ----------

#[tauri::command(async)]
fn sync_now(state: State<'_, AppState>) -> CoreResult<Value> {
    let cloud = state.cloud()?;
    if state.core.db.get_account_cache()?.is_none() {
        return Err(NexoraError::Auth("Sign in to sync your library.".into()));
    }
    let engine = state
        .sync
        .as_ref()
        .ok_or_else(|| NexoraError::Sync("Syncing is not set up.".into()))?;
    refresh_catalog_with(cloud, &state.core.preferences);
    let push = engine.push(Utc::now())?;
    let pull = engine.pull(Utc::now())?;
    let rejected = if push.rejected > 0 {
        vec![format!(
            "{} change(s) could not be saved",
            push.rejected
        )]
    } else {
        Vec::new()
    };
    Ok(json!({
        "pushed": push.applied,
        "pulled": pull.applied,
        "rejected": rejected,
    }))
}

#[tauri::command(async)]
fn login(state: State<'_, AppState>, email: String, password: String) -> CoreResult<()> {
    let cloud = state.cloud()?.clone();
    let session = cloud.login(&email, &password, DEVICE_NAME, device_platform())?;
    cloud.cache_account(&state.core.db, &session.user)?;
    state
        .core
        .preferences
        .adopt_account_name(&session.user.display_name, Utc::now())?;
    refresh_catalog_with(&cloud, &state.core.preferences);
    Ok(())
}

#[tauri::command(async)]
fn register(
    state: State<'_, AppState>,
    email: String,
    password: String,
    display_name: String,
) -> CoreResult<()> {
    if display_name.trim().is_empty() {
        return Err(NexoraError::Validation("Enter a display name.".into()));
    }
    let cloud = state.cloud()?.clone();
    let session = cloud.register(
        &email,
        &password,
        display_name.trim(),
        DEVICE_NAME,
        device_platform(),
    )?;
    cloud.cache_account(&state.core.db, &session.user)?;
    state
        .core
        .preferences
        .adopt_account_name(&session.user.display_name, Utc::now())?;
    refresh_catalog_with(&cloud, &state.core.preferences);
    Ok(())
}

#[tauri::command(async)]
fn logout(state: State<'_, AppState>) -> CoreResult<()> {
    // Local sign-out succeeds even when the network or keychain cleanup is unavailable.
    state.core.db.clear_account_cache()?;
    if let Some(cloud) = &state.cloud {
        if let Err(error) = cloud.logout() {
            tracing::warn!("cloud sign-out cleanup failed: {error}");
        }
    }
    Ok(())
}

/// Resolve the local data directory. `NEXORA_DATA_DIR` exists for development and automated
/// checks; normal Windows installs use `%APPDATA%\com.quadton.nexora`.
fn resolve_data_dir<R: tauri::Runtime>(
    app: &tauri::App<R>,
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    if let Some(dir) = std::env::var_os(DATA_DIR_ENV) {
        return Ok(PathBuf::from(dir));
    }
    Ok(app.path().app_data_dir()?)
}

fn initialize<R: tauri::Runtime>(
    app: &mut tauri::App<R>,
) -> Result<(), Box<dyn std::error::Error>> {
    let data_dir = resolve_data_dir(app)?;
    let core = NexoraCore::open(&data_dir)?;
    let (cloud, cloud_error) = match build_cloud_context() {
        Ok(context) => (Some(Arc::new(context)), None),
        Err(error) => {
            tracing::warn!("cloud features are disabled: {error}");
            (None, Some(error.to_string()))
        }
    };
    let steam_vault =
        SteamCredentialVault::new(Arc::new(KeyringSecretStore::new(STEAM_SECRET_ACCOUNT)));
    let steam_session_vault = keyring_steam_web_session_vault();
    let tracker = Arc::new(Mutex::new(SessionTracker::new(
        core.playtime.clone(),
        Arc::new(SystemProcessProbe),
    )));
    let sync = cloud
        .as_ref()
        .map(|context| Arc::new(SyncEngine::new(core.db.clone(), context.clone())));
    let (monitor_tx, monitor_rx) = mpsc::channel::<()>();
    spawn_monitor(tracker.clone(), monitor_rx);

    if let Some(cloud_for_catalog) = cloud.clone() {
        let preferences = core.preferences.clone();
        let _ = std::thread::Builder::new()
            .name("nexora-catalog-refresh".into())
            .spawn(move || refresh_catalog_with(&cloud_for_catalog, &preferences));
    }

    app.manage(AppState {
        core,
        tracker,
        monitor_tx,
        cloud,
        sync,
        steam_vault,
        steam_session_vault,
        cloud_error,
    });
    Ok(())
}

pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .try_init();

    tauri::Builder::default()
        .setup(|app| {
            initialize(app).map_err(|error| {
                tracing::error!("failed to initialize Nexora: {error}");
                error
            })
        })
        .invoke_handler(tauri::generate_handler![
            get_bootstrap,
            get_active_session,
            get_game_detail,
            set_favorite,
            set_backlog,
            set_backlog_progress,
            save_launch_profile,
            launch_game,
            scan_platform,
            connect_steam_ownership,
            connect_steam_web,
            refresh_steam_web,
            repair_steam_metadata,
            disconnect_steam,
            add_manual_game,
            create_collection,
            set_collection_games,
            activate_theme,
            install_theme,
            remove_theme,
            set_extension_enabled,
            set_extension_permission,
            run_extension,
            update_profile,
            set_profile_image,
            remove_profile_image,
            set_dashboard,
            set_appearance,
            set_featured_game,
            add_wishlist,
            remove_wishlist,
            sync_now,
            login,
            register,
            logout
        ])
        .run(tauri::generate_context!())
        .expect("error while running Quadton Nexora");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_profile_input_uses_camel_case_wire_fields() {
        let input: LaunchProfileInput = serde_json::from_value(json!({
            "gameId": "game-1",
            "installationId": null,
            "name": "Default",
            "launchMethod": "platform_uri",
            "arguments": [],
            "isDefault": true
        }))
        .unwrap();
        assert_eq!(input.game_id, "game-1");
        assert_eq!(input.launch_method, "platform_uri");
        assert!(input.is_default);
    }

    #[test]
    fn cloud_url_comes_from_env_or_build_time_and_is_https_in_release() {
        // Runtime env wins; build-time value is the second choice; the loopback default is debug-only.
        assert_eq!(
            resolve_cloud_url(Some("https://runtime.example"), Some("https://build.example"), false).unwrap(),
            "https://runtime.example"
        );
        assert_eq!(
            resolve_cloud_url(None, Some("https://build.example"), false).unwrap(),
            "https://build.example"
        );
        assert!(resolve_cloud_url(None, None, false).is_err());
        assert!(resolve_cloud_url(None, Some("http://build.example"), false).is_err());
        assert_eq!(resolve_cloud_url(None, None, true).unwrap(), "http://127.0.0.1:8000");
    }

    #[test]
    fn manual_game_input_accepts_minimal_bridge_payload() {
        let input: ManualGameInput = serde_json::from_value(json!({
            "title": "Local Game",
            "installPath": "C:\\Games\\Local",
            "executablePath": "C:\\Games\\Local\\game.exe"
        }))
        .unwrap();
        assert!(input.genres.is_empty());
        assert!(input.launch_uri.is_none());
    }
}
