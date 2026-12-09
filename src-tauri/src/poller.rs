//! One polling cycle: for each enabled profile, ask LaraJobs for what's new, keep what's
//! new to you, and say what deserves a notification.
//!
//! This follows LaraJobs' guidance for polling clients:
//! - the checkpoint is the `poll_until` of a run that finished every page, never earlier;
//! - each run rewinds the checkpoint by 5 minutes and dedupes on the job `id`;
//! - a 429 stops everything until `Retry-After` (plus a little jitter) has passed;
//! - the first run of a profile is an inventory of what's open now, and stays silent.
//!
//! The hourly allowance of 30 calls is shared with every other client of the account, so the
//! timer keeps `reserve_calls` of it unused, and counts its own calls to stay within the rest.

use chrono::{DateTime, Duration, Utc};
use serde::Serialize;

use crate::db;
use crate::error::{AppError, AppResult};
use crate::mcp::Session;
use crate::model::{Job, JobPage, Profile, Settings};
use crate::oauth;
use crate::state::AppState;

pub const HOURLY_LIMIT: i64 = 30;
/// Pages per profile per run (200 jobs each). A first inventory larger than this is cut short.
const MAX_PAGES: usize = 5;
const REWIND_MINUTES: i64 = 5;

#[derive(Serialize, Clone, Debug)]
pub struct Notice {
    pub title: String,
    pub body: String,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct CycleSummary {
    pub profiles_run: usize,
    pub new_jobs: usize,
    pub calls: usize,
    /// Profiles skipped because the hour's call budget was used up.
    pub deferred: usize,
    pub error: Option<String>,
    pub notices: Vec<Notice>,
}

/// `since` for an incremental run: the checkpoint, 5 minutes earlier. LaraJobs accepts at most 30
/// days back, so it's held to 29.
pub fn since_for(checkpoint: &str, now: DateTime<Utc>) -> Option<String> {
    let parsed = DateTime::parse_from_rfc3339(checkpoint)
        .ok()?
        .with_timezone(&Utc);
    let since = (parsed - Duration::minutes(REWIND_MINUTES)).max(now - Duration::days(29));
    Some(since.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string())
}

/// When a 429 says wait `seconds`, wait that long plus 1 to 11 seconds so that clients don't all return together.
pub fn pause_until(now: DateTime<Utc>, seconds: u64) -> DateTime<Utc> {
    let mut jitter = [0u8; 1];
    let extra = if getrandom::fill(&mut jitter).is_ok() {
        1 + (jitter[0] % 11) as i64
    } else {
        6
    };
    now + Duration::seconds(seconds as i64 + extra)
}

/// The pause that's still in force, if any.
pub fn paused_until(state: &AppState, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    let stored = db::meta_get(&state.db(), "paused_until").ok().flatten()?;
    let until = DateTime::parse_from_rfc3339(&stored)
        .ok()?
        .with_timezone(&Utc);
    (until > now).then_some(until)
}

fn calls_left(state: &AppState, now: DateTime<Utc>, reserve: i64) -> bool {
    let used = db::calls_since(&state.db(), now - Duration::hours(1)).unwrap_or(HOURLY_LIMIT);
    used + reserve < HOURLY_LIMIT
}

async fn open_session(state: &AppState) -> AppResult<Session> {
    let token = oauth::access_token(&state.http, false).await?;
    match Session::open(&state.http, &token).await {
        Err(AppError::Unauthorized) => {
            let token = oauth::access_token(&state.http, true).await?;
            Session::open(&state.http, &token).await
        }
        other => other,
    }
}

struct RunInfo {
    new_jobs: usize,
    calls: usize,
    deferred: bool,
    notice: Option<Notice>,
}

async fn run_profile(
    state: &AppState,
    session: &mut Session,
    profile: &Profile,
    settings: &Settings,
    manual: bool,
) -> AppResult<RunInfo> {
    let inventory = profile.checkpoint.is_none();
    let started = Utc::now();
    let since = profile
        .checkpoint
        .as_deref()
        .and_then(|c| since_for(c, started));
    let mut args = profile.filters.to_args(since.as_deref(), started);
    // A run you start yourself may use the reserve too; the 30-an-hour ceiling still holds.
    let reserve = if manual {
        0
    } else {
        settings.reserve_calls as i64
    };

    let mut info = RunInfo {
        new_jobs: 0,
        calls: 0,
        deferred: false,
        notice: None,
    };
    let mut poll_until: Option<String> = None;
    let mut finished = false;
    let mut interesting: Vec<(i64, Job)> = Vec::new();

    for page_number in 0..MAX_PAGES {
        if !calls_left(state, Utc::now(), reserve) {
            if page_number == 0 {
                info.deferred = true;
                return Ok(info);
            }
            break;
        }
        let result = session.call_tool("search_jobs", args.clone()).await;
        db::record_call(&state.db(), Utc::now(), "search_jobs", result.is_ok())?;
        info.calls += 1;
        let page: JobPage = serde_json::from_value(result?)?;

        let now = Utc::now();
        {
            let conn = state.db();
            for job in &page.jobs {
                if job.id.is_empty() {
                    continue;
                }
                let stored = db::upsert_job(&conn, job, profile.id, &settings.rules, now)?;
                if stored.is_new && stored.visible {
                    info.new_jobs += 1;
                    if stored.score >= profile.notify_min_score {
                        interesting.push((stored.score, job.clone()));
                    }
                }
            }
        }
        if page.poll_until.is_some() {
            poll_until = page.poll_until;
        }
        match page.next_cursor.filter(|c| !c.is_empty()) {
            Some(cursor) => args = serde_json::json!({ "cursor": cursor }),
            None => {
                finished = true;
                break;
            }
        }
    }

    // Only a run that saw every page moves the checkpoint. A first inventory that was cut short
    // moves it anyway: older jobs than the cap are left to the next searches.
    let advance = finished || (inventory && poll_until.is_some());
    let checkpoint = if advance { poll_until.as_deref() } else { None };
    db::set_profile_run(
        &state.db(),
        profile.id,
        checkpoint,
        Utc::now(),
        None,
        info.new_jobs as i64,
    )?;

    if !inventory && profile.notify && settings.notifications && !interesting.is_empty() {
        interesting.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        let best = &interesting[0].1;
        let count = interesting.len();
        info.notice = Some(Notice {
            title: format!(
                "{} new {} · {}",
                count,
                if count == 1 { "job" } else { "jobs" },
                profile.name
            ),
            body: if best.company.is_empty() {
                best.title.clone()
            } else {
                format!("{} at {}", best.title, best.company)
            },
        });
    }
    Ok(info)
}

/// Runs one cycle. `only` limits it to one profile; `manual` is a poll the user asked for.
pub async fn run_cycle(state: &AppState, only: Option<i64>, manual: bool) -> CycleSummary {
    let mut summary = CycleSummary::default();
    let now = Utc::now();

    if let Some(until) = paused_until(state, now) {
        summary.error = Some(format!(
            "LaraJobs asked the app to wait. Polling resumes around {}.",
            until.format("%H:%M UTC")
        ));
        return summary;
    }

    let (settings, profiles) = {
        let conn = state.db();
        let settings = db::get_settings(&conn).unwrap_or_default();
        let profiles = db::list_profiles(&conn).unwrap_or_default();
        (settings, profiles)
    };
    let profiles: Vec<Profile> = profiles
        .into_iter()
        .filter(|p| p.enabled && only.is_none_or(|id| id == p.id))
        .collect();
    if profiles.is_empty() {
        return summary;
    }

    let mut session = match open_session(state).await {
        Ok(session) => session,
        Err(e) => {
            if matches!(e, AppError::NotConnected) {
                state
                    .connected
                    .store(false, std::sync::atomic::Ordering::SeqCst);
            }
            if let AppError::RateLimited(seconds) = e {
                let until = pause_until(Utc::now(), seconds);
                let _ = db::meta_set(&state.db(), "paused_until", &db::ts(until));
            }
            summary.error = Some(e.to_string());
            return summary;
        }
    };

    for profile in &profiles {
        match run_profile(state, &mut session, profile, &settings, manual).await {
            Ok(info) => {
                summary.calls += info.calls;
                summary.new_jobs += info.new_jobs;
                if info.deferred {
                    summary.deferred += 1;
                } else {
                    summary.profiles_run += 1;
                }
                summary.notices.extend(info.notice);
            }
            Err(AppError::RateLimited(seconds)) => {
                let until = pause_until(Utc::now(), seconds);
                let _ = db::meta_set(&state.db(), "paused_until", &db::ts(until));
                let message = AppError::RateLimited(seconds).to_string();
                let _ = db::set_profile_run(
                    &state.db(),
                    profile.id,
                    None,
                    Utc::now(),
                    Some(&message),
                    0,
                );
                summary.error = Some(message);
                break;
            }
            Err(e) => {
                let message = e.to_string();
                let _ = db::set_profile_run(
                    &state.db(),
                    profile.id,
                    None,
                    Utc::now(),
                    Some(&message),
                    0,
                );
                summary.error = Some(message);
            }
        }
    }

    let _ = db::prune(&state.db(), Utc::now());
    summary
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 8, 12, 0, 0).unwrap()
    }

    #[test]
    fn since_rewinds_the_checkpoint_by_five_minutes() {
        let s = since_for("2026-12-08T11:30:00.123456Z", now()).unwrap();
        assert_eq!(s, "2026-12-08T11:25:00.123456Z");
    }

    #[test]
    fn since_is_held_within_what_laravel_jobs_accepts() {
        let s = since_for("2026-01-01T00:00:00.000000Z", now()).unwrap();
        assert_eq!(s, "2026-11-09T12:00:00.000000Z");
    }

    #[test]
    fn since_ignores_a_garbled_checkpoint() {
        assert!(since_for("yesterday", now()).is_none());
    }

    #[test]
    fn pauses_last_at_least_as_long_as_asked() {
        let until = pause_until(now(), 60);
        assert!(until >= now() + Duration::seconds(61));
        assert!(until <= now() + Duration::seconds(71));
    }

    // ---- the whole polling loop, against a local stand-in for the MCP server ----

    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    use rusqlite::Connection;
    use serde_json::{Value, json};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use crate::model::{Filters, JobQuery, ProfileInput};

    /// What the stand-in server answers to each `tools/call`: a status (200 or 429), the
    /// `Retry-After` for a 429, and the page for a 200.
    type Script = Vec<(u16, Option<u64>, Value)>;

    struct Stub {
        url: String,
        /// The arguments of every `tools/call` it received.
        calls: Arc<Mutex<Vec<Value>>>,
    }

    fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
        haystack.windows(needle.len()).position(|w| w == needle)
    }

    async fn start_stub(script: Script) -> Stub {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/mcp", listener.local_addr().unwrap());
        let calls = Arc::new(Mutex::new(Vec::new()));
        let seen = calls.clone();
        let script = Arc::new(Mutex::new(VecDeque::from(script)));
        tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                let mut buf: Vec<u8> = Vec::new();
                let mut chunk = [0u8; 4096];
                let mut head_end = None;
                let mut length = 0usize;
                loop {
                    let n = stream.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    if head_end.is_none()
                        && let Some(pos) = find(&buf, b"\r\n\r\n")
                    {
                        let head = String::from_utf8_lossy(&buf[..pos]).to_lowercase();
                        length = head
                            .lines()
                            .find_map(|l| l.strip_prefix("content-length:"))
                            .and_then(|v| v.trim().parse().ok())
                            .unwrap_or(0);
                        head_end = Some(pos + 4);
                    }
                    if let Some(end) = head_end
                        && buf.len() >= end + length
                    {
                        break;
                    }
                }
                let Some(end) = head_end else { continue };
                let body: Value =
                    serde_json::from_slice(&buf[end..end + length]).unwrap_or(Value::Null);
                let id = body["id"].clone();
                let (status, extra, payload) = match body["method"].as_str().unwrap_or("") {
                    "initialize" => (
                        200,
                        String::new(),
                        json!({"jsonrpc": "2.0", "id": id, "result": {
                            "protocolVersion": "2025-06-18", "capabilities": {},
                            "serverInfo": {"name": "stub", "version": "1"}}})
                        .to_string(),
                    ),
                    "tools/call" => {
                        seen.lock()
                            .unwrap()
                            .push(body["params"]["arguments"].clone());
                        let next = script
                            .lock()
                            .unwrap()
                            .pop_front()
                            .expect("the stub ran out of answers");
                        match next {
                            (429, retry, _) => (429, format!("Retry-After: {}\r\n", retry.unwrap_or(0)), String::new()),
                            (_, _, page) => (
                                200,
                                String::new(),
                                json!({"jsonrpc": "2.0", "id": id, "result": {"structuredContent": page}}).to_string(),
                            ),
                        }
                    }
                    _ => (202, String::new(), String::new()),
                };
                let reply = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                    payload.len()
                );
                let _ = stream.write_all(reply.as_bytes()).await;
                let _ = stream.shutdown().await;
            }
        });
        Stub { url, calls }
    }

    fn state_with_profile() -> (AppState, Profile) {
        let conn = Connection::open_in_memory().unwrap();
        db::init(&conn).unwrap();
        let profile = db::save_profile(
            &conn,
            &ProfileInput {
                id: None,
                name: "Remote Laravel".into(),
                filters: Filters {
                    skills: vec!["laravel".into()],
                    ..Filters::default()
                },
                enabled: true,
                notify: true,
                notify_min_score: 0,
            },
        )
        .unwrap();
        (AppState::new(conn), profile)
    }

    fn job(id: &str, title: &str) -> Value {
        json!({
            "id": id, "title": title, "company": "Acme", "skills": ["laravel"],
            "application_url": format!("https://larajobs.com/jobs/{id}/apply"),
            "first_public_at": "2026-12-08T11:00:00.000000Z", "expires_at": "2099-01-01T00:00:00.000000Z"
        })
    }

    fn page(jobs: Vec<Value>, next: Option<&str>, until: &str) -> Value {
        json!({ "jobs": jobs, "next_cursor": next, "poll_until": until })
    }

    async fn run(
        state: &AppState,
        stub: &Stub,
        profile_id: i64,
        manual: bool,
    ) -> AppResult<RunInfo> {
        let mut session = Session::open_at(&state.http, &stub.url, "test-token")
            .await
            .unwrap();
        let profile = db::get_profile(&state.db(), profile_id).unwrap();
        let settings = Settings::default();
        run_profile(state, &mut session, &profile, &settings, manual).await
    }

    #[tokio::test(flavor = "current_thread")]
    async fn first_run_is_a_silent_inventory_and_later_runs_are_incremental() {
        let (state, profile) = state_with_profile();
        let until1 = "2026-12-08T12:00:00.000000Z";
        let until2 = "2026-12-08T12:15:00.000000Z";
        let stub = start_stub(vec![
            (
                200,
                None,
                page(vec![job("j1", "A"), job("j2", "B")], Some("c1"), until1),
            ),
            (200, None, page(vec![job("j3", "C")], None, until1)),
            (
                200,
                None,
                page(vec![job("j3", "C"), job("j4", "Newest")], None, until2),
            ),
        ])
        .await;

        // Inventory: two pages, three jobs, no notification, checkpoint set.
        let first = run(&state, &stub, profile.id, true).await.unwrap();
        assert_eq!((first.new_jobs, first.calls), (3, 2));
        assert!(first.notice.is_none());
        assert_eq!(
            db::get_profile(&state.db(), profile.id)
                .unwrap()
                .checkpoint
                .as_deref(),
            Some(until1)
        );

        // Incremental: asks since the checkpoint minus 5 minutes, sees one new job among a repeat.
        let second = run(&state, &stub, profile.id, true).await.unwrap();
        assert_eq!((second.new_jobs, second.calls), (1, 1));
        let notice = second.notice.expect("a new job should notify");
        assert!(notice.title.starts_with("1 new job"));
        assert_eq!(notice.body, "Newest at Acme");
        let after = db::get_profile(&state.db(), profile.id).unwrap();
        assert_eq!(after.checkpoint.as_deref(), Some(until2));
        assert_eq!(after.last_new, 1);

        let calls = stub.calls.lock().unwrap().clone();
        assert_eq!(calls.len(), 3);
        assert!(
            calls[0].get("since").is_none(),
            "the inventory has no `since`"
        );
        assert_eq!(calls[0]["limit"], json!(200));
        assert_eq!(calls[0]["skills"], json!(["laravel"]));
        assert_eq!(
            calls[1],
            json!({ "cursor": "c1" }),
            "a follow-up page sends only the cursor"
        );
        assert_eq!(calls[2]["since"], json!("2026-12-08T11:55:00.000000Z"));

        // Four distinct jobs are stored, and every call was logged for the quota meter.
        let rows = db::list_jobs(
            &state.db(),
            &JobQuery {
                status: Some("all".into()),
                ..JobQuery::default()
            },
        )
        .unwrap();
        assert_eq!(rows.len(), 4);
        assert_eq!(
            db::calls_since(&state.db(), Utc::now() - Duration::hours(1)).unwrap(),
            3
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_429_stops_the_run_and_keeps_the_checkpoint() {
        let (state, profile) = state_with_profile();
        db::set_profile_run(
            &state.db(),
            profile.id,
            Some("2026-12-08T12:00:00.000000Z"),
            Utc::now(),
            None,
            0,
        )
        .unwrap();
        let stub = start_stub(vec![(429, Some(120), Value::Null)]).await;

        let result = run(&state, &stub, profile.id, false).await;
        assert!(matches!(result, Err(AppError::RateLimited(120))));
        let after = db::get_profile(&state.db(), profile.id).unwrap();
        assert_eq!(
            after.checkpoint.as_deref(),
            Some("2026-12-08T12:00:00.000000Z")
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn an_unfinished_incremental_run_does_not_move_the_checkpoint() {
        let (state, profile) = state_with_profile();
        let before = "2026-12-08T12:00:00.000000Z";
        db::set_profile_run(&state.db(), profile.id, Some(before), Utc::now(), None, 0).unwrap();
        // More pages than a run will fetch: every answer points to another page.
        let script: Script = (0..MAX_PAGES)
            .map(|i| {
                (
                    200,
                    None,
                    page(
                        vec![job(&format!("p{i}"), "More")],
                        Some("next"),
                        "2026-12-08T13:00:00.000000Z",
                    ),
                )
            })
            .collect();
        let stub = start_stub(script).await;

        let info = run(&state, &stub, profile.id, true).await.unwrap();
        assert_eq!(info.calls, MAX_PAGES);
        assert_eq!(
            db::get_profile(&state.db(), profile.id)
                .unwrap()
                .checkpoint
                .as_deref(),
            Some(before)
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn the_timer_leaves_the_reserve_alone_but_a_manual_poll_may_use_it() {
        let (state, profile) = state_with_profile();
        // 25 calls used this hour: the default reserve of 6 leaves no room for the timer.
        for _ in 0..25 {
            db::record_call(&state.db(), Utc::now(), "search_jobs", true).unwrap();
        }
        let stub = start_stub(vec![(
            200,
            None,
            page(vec![job("j1", "A")], None, "2026-12-08T12:00:00.000000Z"),
        )])
        .await;

        let timer = run(&state, &stub, profile.id, false).await.unwrap();
        assert!(timer.deferred);
        assert_eq!(timer.calls, 0);
        assert!(stub.calls.lock().unwrap().is_empty());

        let manual = run(&state, &stub, profile.id, true).await.unwrap();
        assert!(!manual.deferred);
        assert_eq!(manual.calls, 1);
    }
}
