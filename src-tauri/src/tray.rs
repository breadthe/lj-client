//! The menu-bar (tray) icon: how many jobs are new beside it, and a menu of the best few.

use chrono::{DateTime, Local, Utc};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{TrayIcon, TrayIconBuilder};
use tauri::{AppHandle, Manager, Wry};
use tauri_plugin_opener::OpenerExt;
use url::Url;

use crate::model::{JobQuery, JobRow};
use crate::state::AppState;
use crate::{db, poller, show_main};

const ID: &str = "main";
const JOB_PREFIX: &str = "job:";
/// How many of the new jobs the menu lists.
const TOP: i64 = 5;
const LABEL_CHARS: usize = 60;

/// "84 · Senior Laravel Engineer — Acme", cut short so the menu stays narrow.
fn job_label(row: &JobRow) -> String {
    let title = if row.job.title.is_empty() {
        "Untitled job"
    } else {
        &row.job.title
    };
    let mut text = format!("{} · {title}", row.score);
    if !row.job.company.is_empty() {
        text.push_str(" — ");
        text.push_str(&row.job.company);
    }
    if text.chars().count() > LABEL_CHARS {
        text = text.chars().take(LABEL_CHARS - 1).collect::<String>() + "…";
    }
    text
}

fn status_line(
    connected: bool,
    last_run: Option<DateTime<Local>>,
    calls: i64,
    limit: i64,
) -> String {
    if !connected {
        return "Not connected to LaraJobs".into();
    }
    match last_run {
        Some(at) => format!(
            "Checked {} · {calls} of {limit} calls used",
            at.format("%-I:%M %p")
        ),
        None => format!("Not checked yet · {calls} of {limit} calls used"),
    }
}

fn open_label(new_count: i64) -> String {
    if new_count > 0 {
        format!("Open LJ Client ({new_count} new)")
    } else {
        "Open LJ Client".into()
    }
}

fn build_menu(
    app: &AppHandle,
    rows: &[JobRow],
    new_count: i64,
    status: &str,
) -> tauri::Result<Menu<Wry>> {
    let menu = Menu::new(app)?;
    menu.append(&MenuItem::with_id(
        app,
        "open",
        open_label(new_count),
        true,
        None::<&str>,
    )?)?;
    if !rows.is_empty() {
        menu.append(&PredefinedMenuItem::separator(app)?)?;
        for row in rows {
            menu.append(&MenuItem::with_id(
                app,
                format!("{JOB_PREFIX}{}", row.job.id),
                job_label(row),
                true,
                None::<&str>,
            )?)?;
        }
        let more = new_count - rows.len() as i64;
        if more > 0 {
            menu.append(&MenuItem::with_id(
                app,
                "more",
                format!("and {more} more"),
                false,
                None::<&str>,
            )?)?;
        }
    }
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(
        app,
        "status",
        status,
        false,
        None::<&str>,
    )?)?;
    menu.append(&MenuItem::with_id(
        app,
        "poll",
        "Poll now",
        true,
        None::<&str>,
    )?)?;
    menu.append(&MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?)?;
    Ok(menu)
}

pub fn build(app: &tauri::App) -> tauri::Result<TrayIcon> {
    let menu = build_menu(app.handle(), &[], 0, "")?;
    let mut tray = TrayIconBuilder::with_id(ID)
        .menu(&menu)
        .tooltip("LJ Client")
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main(app),
            "poll" => app.state::<AppState>().request_poll(None),
            "quit" => app.exit(0),
            id => {
                if let Some(job_id) = id.strip_prefix(JOB_PREFIX) {
                    open_job(app, job_id);
                }
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)
}

/// Opens a job's posting in the browser, the same as clicking its title in the list. Only http(s).
fn open_job(app: &AppHandle, id: &str) {
    let Ok(row) = db::get_job(&app.state::<AppState>().db(), id) else {
        return;
    };
    let url = row
        .job
        .details_url
        .as_deref()
        .unwrap_or(&row.job.application_url);
    if Url::parse(url).is_ok_and(|u| matches!(u.scheme(), "http" | "https")) {
        let _ = app.opener().open_url(url, None::<&str>);
    }
}

/// Redraws the count and the menu from what's saved. Call it after anything that changes the
/// new jobs, the sign-in or the quota.
pub fn refresh(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(ID) else {
        return;
    };
    let state = app.state::<AppState>();
    let (rows, new_count, calls, last_run) = {
        let conn = state.db();
        let top = JobQuery {
            status: Some("new".into()),
            sort: Some("score".into()),
            limit: Some(TOP),
            ..JobQuery::default()
        };
        let rows = db::list_jobs(&conn, &top).unwrap_or_default();
        let new_count = db::counts(&conn).map(|(_, new)| new).unwrap_or(0);
        let calls = db::calls_since(&conn, Utc::now() - chrono::Duration::hours(1)).unwrap_or(0);
        let last_run = db::list_profiles(&conn)
            .unwrap_or_default()
            .iter()
            .filter_map(|p| p.last_run_at.as_deref())
            .filter_map(|s| DateTime::parse_from_rfc3339(s).ok())
            .max()
            .map(|t| t.with_timezone(&Local));
        (rows, new_count, calls, last_run)
    };
    let connected = state.connected.load(std::sync::atomic::Ordering::SeqCst);
    let status = status_line(connected, last_run, calls, poller::HOURLY_LIMIT);

    if let Ok(menu) = build_menu(app, &rows, new_count, &status) {
        let _ = tray.set_menu(Some(menu));
    }
    // Beside the icon on macOS; other systems that can't show it ignore this.
    let title = (new_count > 0).then(|| new_count.to_string());
    let _ = tray.set_title(title);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Job;
    use chrono::TimeZone;

    fn row(score: i64, title: &str, company: &str) -> JobRow {
        JobRow {
            job: Job {
                title: title.into(),
                company: company.into(),
                ..Job::default()
            },
            score,
            score_parts: vec![],
            status: "new".into(),
            history: vec![],
            notes: String::new(),
            follow_up: None,
            seen_at: String::new(),
            profile_ids: vec![],
        }
    }

    #[test]
    fn labels_show_score_title_and_company() {
        assert_eq!(
            job_label(&row(84, "Senior Laravel Engineer", "Acme")),
            "84 · Senior Laravel Engineer — Acme"
        );
        assert_eq!(job_label(&row(5, "", "")), "5 · Untitled job");
    }

    #[test]
    fn long_labels_are_cut_on_a_character_boundary() {
        let label = job_label(&row(70, &"é".repeat(100), "Acme"));
        assert_eq!(label.chars().count(), LABEL_CHARS);
        assert!(label.ends_with('…'));
    }

    #[test]
    fn status_line_covers_each_state() {
        let at = Local.with_ymd_and_hms(2026, 12, 8, 15, 42, 0).unwrap();
        assert_eq!(
            status_line(true, Some(at), 12, 30),
            "Checked 3:42 PM · 12 of 30 calls used"
        );
        assert_eq!(
            status_line(true, None, 0, 30),
            "Not checked yet · 0 of 30 calls used"
        );
        assert_eq!(
            status_line(false, Some(at), 12, 30),
            "Not connected to LaraJobs"
        );
    }

    #[test]
    fn open_item_names_the_new_count() {
        assert_eq!(open_label(0), "Open LJ Client");
        assert_eq!(open_label(2), "Open LJ Client (2 new)");
    }
}
