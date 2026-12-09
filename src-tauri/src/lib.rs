mod db;
mod error;
mod mcp;
mod model;
mod oauth;
mod poller;
mod rules;
mod state;

use std::sync::atomic::Ordering;
use std::time::Duration as StdDuration;

use chrono::{Duration, Utc};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;

use error::AppResult;
use model::{JobQuery, JobRow, JobUpdate, Profile, ProfileInput, Settings, Status};
use state::AppState;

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
fn disconnect(state: State<AppState>) {
    oauth::disconnect();
    state.set_connected(false);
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
fn update_job(state: State<AppState>, id: String, update: JobUpdate) -> AppResult<JobRow> {
    db::update_job(&state.db(), &id, &update, Utc::now())
}

// ---- settings ----

#[tauri::command]
fn get_settings(state: State<AppState>) -> AppResult<Settings> {
    db::get_settings(&state.db())
}

/// Saves the settings and scores every saved job again with the new rules.
#[tauri::command]
fn save_settings(state: State<AppState>, settings: Settings) -> AppResult<Settings> {
    let settings = settings.cleaned();
    {
        let conn = state.db();
        db::set_settings(&conn, &settings)?;
        db::rescore_all(&conn, &settings.rules, Utc::now())?;
    }
    // Lets the scheduler pick up a new interval now.
    state.wake.notify_one();
    Ok(settings)
}

// ---- the background poller ----

async fn run_and_report(app: &AppHandle, only: Option<i64>, manual: bool) {
    let state = app.state::<AppState>();
    if state.running.swap(true, Ordering::SeqCst) {
        return;
    }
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

fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn build_tray(app: &tauri::App) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open LaraJobs Client", true, None::<&str>)?;
    let poll = MenuItem::with_id(app, "poll", "Poll now", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &poll, &quit])?;
    let mut tray = TrayIconBuilder::new()
        .menu(&menu)
        .tooltip("LaraJobs Client")
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main(app),
            "poll" => app.state::<AppState>().request_poll(None),
            "quit" => app.exit(0),
            _ => {}
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            let conn = db::open(&dir.join("larajobs.db"))?;
            let state = AppState::new(conn);
            // The keychain is only touched here for a sign-in saved by an older version.
            let signed_in = db::meta_get(&state.db(), "signed_in")?.as_deref() == Some("1")
                || oauth::has_env_token()
                || oauth::migrate_legacy();
            state.set_connected(signed_in);
            app.manage(state);

            build_tray(app)?;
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
