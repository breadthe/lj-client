mod db;
mod error;
mod mcp;
mod model;
mod oauth;
mod poller;
mod rules;
mod state;
mod tray;

use std::sync::atomic::Ordering;
use std::time::Duration as StdDuration;

use chrono::{Duration, Utc};
#[cfg(target_os = "macos")]
use tauri::Wry;
#[cfg(target_os = "macos")]
use tauri::menu::{Menu, MenuItem, MenuItemKind, PredefinedMenuItem};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;

use error::AppResult;
use model::{JobQuery, JobRow, JobUpdate, Profile, ProfileInput, Settings, Status};
use state::AppState;

/// Passed by the start-at-login entry, so the app comes up in the tray without its window.
const HIDDEN_ARG: &str = "--hidden";
#[cfg(target_os = "macos")]
const SETTINGS_ID: &str = "settings";

fn starts_hidden(args: impl IntoIterator<Item = String>) -> bool {
    args.into_iter().any(|a| a == HIDDEN_ARG)
}

// ---- status and sign-in ----

#[tauri::command]
fn get_status(state: State<AppState>) -> AppResult<Status> {
    let now = Utc::now();
    let (calls, (jobs, new)) = {
        let conn = state.db();
        (
            db::calls_since(&conn, now - Duration::hours(1))?,
            db::counts(&conn)?,
        )
    };
    let next_poll_at = state
        .next_poll_at
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    Ok(Status {
        connected: state.connected.load(Ordering::SeqCst),
        running: state.running.load(Ordering::SeqCst),
        calls_last_hour: calls,
        call_limit: poller::HOURLY_LIMIT,
        paused_until: poller::paused_until(&state, now).map(db::ts),
        next_poll_at,
        job_count: jobs,
        new_count: new,
    })
}

/// Signs in through the browser. Resolves once LaraJobs has sent the user back.
#[tauri::command]
async fn connect(app: AppHandle, state: State<'_, AppState>) -> AppResult<()> {
    let opener = app.clone();
    oauth::connect(&state.http, move |url| {
        opener
            .opener()
            .open_url(url, None::<&str>)
            .map_err(|e| e.to_string())
    })
    .await?;
    state.set_connected(true);
    state.request_poll(None);
    Ok(())
}

#[tauri::command]
fn disconnect(app: AppHandle, state: State<AppState>) {
    oauth::disconnect();
    state.set_connected(false);
    tray::refresh(&app);
}

/// Polls now, for one profile or all of them. The result arrives as a `poll-finished` event.
#[tauri::command]
fn poll_now(state: State<AppState>, profile_id: Option<i64>) {
    state.request_poll(profile_id);
}

// ---- profiles ----

#[tauri::command]
fn list_profiles(state: State<AppState>) -> AppResult<Vec<Profile>> {
    db::list_profiles(&state.db())
}

#[tauri::command]
fn save_profile(state: State<AppState>, input: ProfileInput) -> AppResult<Profile> {
    let profile = db::save_profile(&state.db(), &input)?;
    // A new or changed search gets its first look right away.
    if profile.enabled && profile.checkpoint.is_none() && state.connected.load(Ordering::SeqCst) {
        state.request_poll(Some(profile.id));
    }
    Ok(profile)
}

#[tauri::command]
fn delete_profile(state: State<AppState>, id: i64) -> AppResult<()> {
    db::delete_profile(&state.db(), id)
}

// ---- jobs ----

#[tauri::command]
fn list_jobs(state: State<AppState>, query: JobQuery) -> AppResult<Vec<JobRow>> {
    db::list_jobs(&state.db(), &query)
}

#[tauri::command]
fn update_job(
    app: AppHandle,
    state: State<AppState>,
    id: String,
    update: JobUpdate,
) -> AppResult<JobRow> {
    let row = db::update_job(&state.db(), &id, &update, Utc::now())?;
    tray::refresh(&app);
    Ok(row)
}

/// Marks new jobs as seen, or takes that back. Returns the ones that changed.
#[tauri::command]
fn set_seen(
    app: AppHandle,
    state: State<AppState>,
    ids: Vec<String>,
    seen: bool,
) -> AppResult<Vec<String>> {
    let changed = db::set_seen(&state.db(), &ids, seen, Utc::now())?;
    tray::refresh(&app);
    Ok(changed)
}

// ---- settings ----

#[tauri::command]
fn get_settings(state: State<AppState>) -> AppResult<Settings> {
    db::get_settings(&state.db())
}

/// Saves the settings and scores every saved job again with the new rules.
#[tauri::command]
fn save_settings(
    app: AppHandle,
    state: State<AppState>,
    settings: Settings,
) -> AppResult<Settings> {
    let settings = settings.cleaned();
    let before = {
        let conn = state.db();
        let before = db::get_settings(&conn)?;
        db::set_settings(&conn, &settings)?;
        db::rescore_all(&conn, &settings.rules, Utc::now())?;
        before
    };
    // Lets the scheduler pick up a new interval now. Only then: waking it restarts the wait, so
    // a change to your rules would otherwise put off the next check.
    if (before.polling, before.interval_minutes) != (settings.polling, settings.interval_minutes) {
        state.wake.notify_one();
    }
    tray::refresh(&app);
    Ok(settings)
}

// ---- the background poller ----

async fn run_and_report(app: &AppHandle, only: Option<i64>, manual: bool) {
    let state = app.state::<AppState>();
    if state.running.swap(true, Ordering::SeqCst) {
        return;
    }
    let _ = app.emit("poll-started", ());
    let summary = poller::run_cycle(&state, only, manual).await;
    state.running.store(false, Ordering::SeqCst);
    for notice in &summary.notices {
        let _ = app
            .notification()
            .builder()
            .title(&notice.title)
            .body(&notice.body)
            .show();
    }
    tray::refresh(app);
    let _ = app.emit("poll-finished", &summary);
}

/// Polls on a timer and whenever the user asks, for as long as the app runs (also while its
/// window is closed to the tray).
async fn scheduler(app: AppHandle) {
    tokio::time::sleep(StdDuration::from_secs(5)).await;
    let state = app.state::<AppState>();
    if db::get_settings(&state.db()).unwrap_or_default().polling {
        run_and_report(&app, None, false).await;
    }
    loop {
        let interval = db::get_settings(&state.db())
            .unwrap_or_default()
            .interval_minutes;
        let wait = StdDuration::from_secs(u64::from(interval) * 60);
        *state.next_poll_at.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(db::ts(Utc::now() + Duration::minutes(i64::from(interval))));

        let woken = tokio::time::timeout(wait, state.wake.notified())
            .await
            .is_ok();
        if woken {
            let request = state
                .manual
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take();
            if let Some(only) = request {
                run_and_report(&app, only, true).await;
            }
        } else if db::get_settings(&state.db()).unwrap_or_default().polling {
            run_and_report(&app, None, false).await;
        }
    }
}

// ---- window and tray ----

pub(crate) fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// The standard macOS menu, plus "Settings…" (⌘,) where Mac apps keep it.
#[cfg(target_os = "macos")]
fn app_menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let menu = Menu::default(app)?;
    if let Some(MenuItemKind::Submenu(first)) = menu.items()?.into_iter().next() {
        let settings = MenuItem::with_id(app, SETTINGS_ID, "Settings…", true, Some("Cmd+,"))?;
        // After "About" and its separator.
        first.insert_items(&[&settings, &PredefinedMenuItem::separator(app)?], 2)?;
    }
    Ok(menu)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let builder = builder.menu(app_menu).on_menu_event(|app, event| {
        if event.id() == SETTINGS_ID {
            // The window may be closed to the tray while the menu bar is still ours.
            show_main(app);
            let _ = app.emit("open-settings", ());
        }
    });
    let app = builder
        // Must be the first plugin. Opening the app again shows the running one's window instead
        // of starting a second copy that would poll on the same hourly allowance.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if !starts_hidden(args) {
                show_main(app)
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        // Off until you turn it on in Settings; the system's own login list remembers it.
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![HIDDEN_ARG]),
        ))
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            let conn = db::open(&dir.join("larajobs.db"))?;
            let state = AppState::new(conn);
            let signed_in = db::meta_get(&state.db(), "signed_in")?.as_deref() == Some("1")
                || oauth::has_env_token();
            state.set_connected(signed_in);
            app.manage(state);

            tray::build(app)?;
            tray::refresh(app.handle());
            // The window is created invisible, so a start at login never flashes it.
            if !starts_hidden(std::env::args()) {
                show_main(app.handle());
            }
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move { scheduler(handle).await });
            Ok(())
        })
        // Closing the window keeps the app (and its polling) running in the tray.
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_status,
            connect,
            disconnect,
            poll_now,
            list_profiles,
            save_profile,
            delete_profile,
            list_jobs,
            update_job,
            set_seen,
            get_settings,
            save_settings,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|_app, _event| {
        // Clicking the Dock icon brings the window back.
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Reopen { .. } = _event {
            show_main(_app);
        }
    });
}
