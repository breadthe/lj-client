//! SQLite storage: search profiles, the jobs you've seen, your notes and each job's status
//! history, and a log of API calls (for the hourly quota meter).
//!
//! Retention: jobs you haven't acted on are dropped a day after LaraJobs says they expired, and
//! the call log after a day. Jobs you saved, applied to and so on stay as your own tracker.

use std::path::Path;

use chrono::{DateTime, Duration, NaiveDate, SecondsFormat, Utc};
use rusqlite::{Connection, OptionalExtension, Row, params, params_from_iter, types::Value};

use crate::error::{AppError, AppResult};
use crate::model::{
    Filters, Job, JobQuery, JobRow, JobUpdate, Profile, ProfileInput, Rules, STATUSES, ScorePart,
    Settings, TRACKED,
};
use crate::rules;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS profiles (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    name             TEXT NOT NULL,
    filters          TEXT NOT NULL,
    enabled          INTEGER NOT NULL DEFAULT 1,
    notify           INTEGER NOT NULL DEFAULT 1,
    notify_min_score INTEGER NOT NULL DEFAULT 0,
    checkpoint       TEXT,
    last_run_at      TEXT,
    last_error       TEXT,
    last_new         INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS jobs (
    id              TEXT PRIMARY KEY,
    data            TEXT NOT NULL,
    title           TEXT NOT NULL,
    company         TEXT NOT NULL,
    first_public_at TEXT,
    expires_at      TEXT,
    score           INTEGER NOT NULL DEFAULT 0,
    status          TEXT NOT NULL DEFAULT 'new',
    notes           TEXT NOT NULL DEFAULT '',
    follow_up       TEXT,
    seen_at         TEXT NOT NULL,
    updated_at      TEXT NOT NULL,
    hidden_by_rules INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS jobs_status ON jobs (status);
CREATE TABLE IF NOT EXISTS job_profiles (
    job_id     TEXT NOT NULL REFERENCES jobs (id) ON DELETE CASCADE,
    profile_id INTEGER NOT NULL REFERENCES profiles (id) ON DELETE CASCADE,
    PRIMARY KEY (job_id, profile_id)
);
CREATE TABLE IF NOT EXISTS api_calls (
    at   TEXT NOT NULL,
    tool TEXT NOT NULL,
    ok   INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS api_calls_at ON api_calls (at);
CREATE TABLE IF NOT EXISTS status_history (
    job_id TEXT NOT NULL REFERENCES jobs (id) ON DELETE CASCADE,
    status TEXT NOT NULL,
    at     TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS status_history_job ON status_history (job_id);
";

pub fn ts(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Millis, true)
}

pub fn open(path: &Path) -> AppResult<Connection> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let conn = Connection::open(path)?;
    init(&conn)?;
    Ok(conn)
}

pub fn init(conn: &Connection) -> AppResult<()> {
    conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;")?;
    conn.execute_batch(SCHEMA)?;
    migrate(conn)
}

/// Brings an older database up to date. `user_version` counts the steps already taken, and each
/// step commits together with its number, so a failed one is tried again at the next start.
fn migrate(conn: &Connection) -> AppResult<()> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version < 1 {
        let tx = conn.unchecked_transaction()?;
        rename_laravel_skill(&tx)?;
        tx.execute_batch("PRAGMA user_version = 1")?;
        tx.commit()?;
    }
    if version < 2 {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch("ALTER TABLE jobs ADD COLUMN score_parts TEXT NOT NULL DEFAULT '[]'")?;
        let rules = get_settings(&tx)?.rules;
        write_scores(&tx, &rules, Utc::now())?;
        tx.execute_batch("PRAGMA user_version = 2")?;
        tx.commit()?;
    }
    Ok(())
}

/// LaraJobs renamed the `laravel` skill to `laravel-php` and refuses a search for the old name.
/// Profiles keep their checkpoint, so they catch up on what they missed.
fn rename_laravel_skill(conn: &Connection) -> AppResult<()> {
    fn rename(skills: &mut [String]) {
        for skill in skills.iter_mut().filter(|s| *s == "laravel") {
            *skill = "laravel-php".into();
        }
    }
    for mut profile in list_profiles(conn)? {
        if profile.filters.skills.iter().any(|s| s == "laravel") {
            rename(&mut profile.filters.skills);
            conn.execute(
                "UPDATE profiles SET filters = ?2 WHERE id = ?1",
                params![profile.id, serde_json::to_string(&profile.filters)?],
            )?;
        }
    }
    if meta_get(conn, "settings")?.is_some() {
        let mut settings = get_settings(conn)?;
        rename(&mut settings.rules.preferred_skills);
        set_settings(conn, &settings)?;
    }
    for (id, mut job) in stored_jobs(conn)? {
        if job.skills.iter().any(|s| s == "laravel") {
            rename(&mut job.skills);
            conn.execute(
                "UPDATE jobs SET data = ?2 WHERE id = ?1",
                params![id, serde_json::to_string(&job)?],
            )?;
        }
    }
    Ok(())
}

// ---- meta and settings ----

pub fn meta_get(conn: &Connection, key: &str) -> AppResult<Option<String>> {
    Ok(conn
        .query_row("SELECT value FROM meta WHERE key = ?1", params![key], |r| {
            r.get(0)
        })
        .optional()?)
}

pub fn meta_set(conn: &Connection, key: &str, value: &str) -> AppResult<()> {
    conn.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

pub fn get_settings(conn: &Connection) -> AppResult<Settings> {
    let stored = meta_get(conn, "settings")?;
    let settings = stored
        .and_then(|s| serde_json::from_str::<Settings>(&s).ok())
        .unwrap_or_default();
    Ok(settings.cleaned())
}

pub fn set_settings(conn: &Connection, settings: &Settings) -> AppResult<()> {
    meta_set(conn, "settings", &serde_json::to_string(settings)?)
}

// ---- profiles ----

const PROFILE_COLUMNS: &str = "id, name, filters, enabled, notify, notify_min_score, checkpoint, last_run_at, last_error, last_new";

fn profile_from_row(r: &Row) -> rusqlite::Result<Profile> {
    let filters: String = r.get(2)?;
    Ok(Profile {
        id: r.get(0)?,
        name: r.get(1)?,
        filters: serde_json::from_str::<Filters>(&filters).unwrap_or_default(),
        enabled: r.get::<_, i64>(3)? != 0,
        notify: r.get::<_, i64>(4)? != 0,
        notify_min_score: r.get(5)?,
        checkpoint: r.get(6)?,
        last_run_at: r.get(7)?,
        last_error: r.get(8)?,
        last_new: r.get(9)?,
    })
}

pub fn list_profiles(conn: &Connection) -> AppResult<Vec<Profile>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {PROFILE_COLUMNS} FROM profiles ORDER BY id"
    ))?;
    let rows = stmt.query_map([], profile_from_row)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn get_profile(conn: &Connection, id: i64) -> AppResult<Profile> {
    conn.query_row(
        &format!("SELECT {PROFILE_COLUMNS} FROM profiles WHERE id = ?1"),
        params![id],
        profile_from_row,
    )
    .optional()?
    .ok_or_else(|| AppError::Invalid("That profile no longer exists.".into()))
}

fn check_profile(input: &ProfileInput) -> AppResult<String> {
    let name = input.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::Invalid("Give the profile a name.".into()));
    }
    input.filters.validate().map_err(AppError::Invalid)?;
    Ok(name)
}

/// Creates or updates a profile. Changing the search resets its checkpoint, so the next run is a
/// fresh (silent) inventory for the new search instead of an increment on the old one.
pub fn save_profile(conn: &Connection, input: &ProfileInput) -> AppResult<Profile> {
    let name = check_profile(input)?;
    let filters = serde_json::to_string(&input.filters)?;
    let min_score = input.notify_min_score.clamp(0, 100);
    let id = match input.id {
        Some(id) => {
            let before = get_profile(conn, id)?;
            let reset = before.filters != input.filters;
            conn.execute(
                "UPDATE profiles SET name = ?2, filters = ?3, enabled = ?4, notify = ?5, notify_min_score = ?6,
                     checkpoint = CASE WHEN ?7 THEN NULL ELSE checkpoint END
                 WHERE id = ?1",
                params![id, name, filters, input.enabled, input.notify, min_score, reset],
            )?;
            id
        }
        None => {
            conn.execute(
                "INSERT INTO profiles (name, filters, enabled, notify, notify_min_score) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![name, filters, input.enabled, input.notify, min_score],
            )?;
            conn.last_insert_rowid()
        }
    };
    get_profile(conn, id)
}

pub fn delete_profile(conn: &Connection, id: i64) -> AppResult<()> {
    conn.execute("DELETE FROM profiles WHERE id = ?1", params![id])?;
    Ok(())
}

/// Records the outcome of a run. `checkpoint` is only written when given.
pub fn set_profile_run(
    conn: &Connection,
    id: i64,
    checkpoint: Option<&str>,
    now: DateTime<Utc>,
    error: Option<&str>,
    new_jobs: i64,
) -> AppResult<()> {
    conn.execute(
        "UPDATE profiles SET checkpoint = COALESCE(?2, checkpoint), last_run_at = ?3, last_error = ?4, last_new = ?5
         WHERE id = ?1",
        params![id, checkpoint, ts(now), error, new_jobs],
    )?;
    Ok(())
}

// ---- jobs ----

pub struct Stored {
    pub is_new: bool,
    /// False when your rules hide the job.
    pub visible: bool,
    pub score: i64,
}

/// A job's score, its parts as JSON, and whether your rules hide it.
fn scored(job: &Job, rules: &Rules, now: DateTime<Utc>) -> AppResult<(i64, String, bool)> {
    let parts = rules::evaluate(job, rules, now);
    let hidden = parts.is_none();
    let parts: Vec<ScorePart> = parts.unwrap_or_default();
    Ok((rules::total(&parts), serde_json::to_string(&parts)?, hidden))
}

/// Saves a job (or refreshes one already saved), scored with your rules. Your status, notes and
/// follow-up date on an existing job are kept.
pub fn upsert_job(
    conn: &Connection,
    job: &Job,
    profile_id: i64,
    rules: &Rules,
    now: DateTime<Utc>,
) -> AppResult<Stored> {
    let (score, parts, hidden) = scored(job, rules, now)?;
    let data = serde_json::to_string(job)?;
    let stamp = ts(now);
    let existing: Option<i64> = conn
        .query_row("SELECT 1 FROM jobs WHERE id = ?1", params![job.id], |r| {
            r.get(0)
        })
        .optional()?;
    if existing.is_none() {
        conn.execute(
            "INSERT INTO jobs (id, data, title, company, first_public_at, expires_at, score, status, seen_at, updated_at, hidden_by_rules, score_parts)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'new', ?8, ?8, ?9, ?10)",
            params![job.id, data, job.title, job.company, job.first_public_at, job.expires_at, score, stamp, hidden, parts],
        )?;
    } else {
        conn.execute(
            "UPDATE jobs SET data = ?2, title = ?3, company = ?4, first_public_at = ?5, expires_at = ?6,
                 score = ?7, hidden_by_rules = ?9, score_parts = ?10, updated_at = ?8
             WHERE id = ?1",
            params![job.id, data, job.title, job.company, job.first_public_at, job.expires_at, score, stamp, hidden, parts],
        )?;
    }
    conn.execute(
        "INSERT OR IGNORE INTO job_profiles (job_id, profile_id) VALUES (?1, ?2)",
        params![job.id, profile_id],
    )?;
    Ok(Stored {
        is_new: existing.is_none(),
        visible: !hidden,
        score,
    })
}

/// Every saved job by id, leaving out any whose data can't be read.
fn stored_jobs(conn: &Connection) -> AppResult<Vec<(String, Job)>> {
    let mut stmt = conn.prepare("SELECT id, data FROM jobs")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let rows = rows.collect::<Result<Vec<_>, _>>()?;
    Ok(rows
        .into_iter()
        .filter_map(|(id, data)| Some((id, serde_json::from_str(&data).ok()?)))
        .collect())
}

/// Scores every saved job again, after your rules changed.
pub fn rescore_all(conn: &Connection, rules: &Rules, now: DateTime<Utc>) -> AppResult<()> {
    let tx = conn.unchecked_transaction()?;
    write_scores(&tx, rules, now)?;
    tx.commit()?;
    Ok(())
}

/// The caller holds the transaction.
fn write_scores(conn: &Connection, rules: &Rules, now: DateTime<Utc>) -> AppResult<()> {
    for (id, job) in stored_jobs(conn)? {
        let (score, parts, hidden) = scored(&job, rules, now)?;
        conn.execute(
            "UPDATE jobs SET score = ?2, hidden_by_rules = ?3, score_parts = ?4 WHERE id = ?1",
            params![id, score, hidden, parts],
        )?;
    }
    Ok(())
}

const JOB_COLUMNS: &str = "j.data, j.score, j.status, j.notes, j.follow_up, j.seen_at,
    (SELECT group_concat(jp.profile_id) FROM job_profiles jp WHERE jp.job_id = j.id),
    j.score_parts,
    (SELECT json_group_array(json_object('status', h.status, 'at', h.at) ORDER BY h.rowid)
     FROM status_history h WHERE h.job_id = j.id)";

fn job_row_from_row(r: &Row) -> rusqlite::Result<JobRow> {
    let data: String = r.get(0)?;
    let profiles: Option<String> = r.get(6)?;
    let parts: String = r.get(7)?;
    let history: String = r.get(8)?;
    Ok(JobRow {
        job: serde_json::from_str::<Job>(&data).unwrap_or_default(),
        score: r.get(1)?,
        score_parts: serde_json::from_str(&parts).unwrap_or_default(),
        status: r.get(2)?,
        history: serde_json::from_str(&history).unwrap_or_default(),
        notes: r.get(3)?,
        follow_up: r.get(4)?,
        seen_at: r.get(5)?,
        profile_ids: profiles
            .unwrap_or_default()
            .split(',')
            .filter_map(|s| s.parse::<i64>().ok())
            .collect(),
    })
}

fn quoted_list(values: &[&str]) -> String {
    values
        .iter()
        .map(|v| format!("'{v}'"))
        .collect::<Vec<_>>()
        .join(",")
}

pub fn list_jobs(conn: &Connection, q: &JobQuery) -> AppResult<Vec<JobRow>> {
    // Your rules filter what comes in; they don't take away a job you've already acted on.
    let mut sql = format!(
        "SELECT {JOB_COLUMNS} FROM jobs j WHERE (j.hidden_by_rules = 0 OR j.status IN ({}))",
        quoted_list(TRACKED)
    );
    let mut args: Vec<Value> = Vec::new();

    match q.status.as_deref().unwrap_or("active") {
        "all" => {}
        "active" => sql.push_str(" AND j.status NOT IN ('hidden', 'rejected')"),
        "tracked" => sql.push_str(&format!(" AND j.status IN ({})", quoted_list(TRACKED))),
        one if STATUSES.contains(&one) => {
            sql.push_str(" AND j.status = ?");
            args.push(Value::Text(one.to_string()));
        }
        other => return Err(AppError::Invalid(format!("Unknown status \"{other}\"."))),
    }
    if let Some(id) = q.profile_id {
        sql.push_str(" AND EXISTS (SELECT 1 FROM job_profiles jp WHERE jp.job_id = j.id AND jp.profile_id = ?)");
        args.push(Value::Integer(id));
    }
    if let Some(min) = q.min_score {
        sql.push_str(" AND j.score >= ?");
        args.push(Value::Integer(min));
    }
    if let Some(term) = q.search.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        sql.push_str(" AND (j.title LIKE ? ESCAPE '\\' OR j.company LIKE ? ESCAPE '\\')");
        let escaped = term
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        let pattern = format!("%{escaped}%");
        args.push(Value::Text(pattern.clone()));
        args.push(Value::Text(pattern));
    }
    match q.sort.as_deref() {
        Some("newest") => sql.push_str(" ORDER BY j.first_public_at DESC, j.score DESC"),
        _ => sql.push_str(" ORDER BY j.score DESC, j.first_public_at DESC"),
    }
    sql.push_str(" LIMIT ?");
    args.push(Value::Integer(q.limit.unwrap_or(500).clamp(1, 2000)));

    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params_from_iter(args.iter()), job_row_from_row)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn get_job(conn: &Connection, id: &str) -> AppResult<JobRow> {
    conn.query_row(
        &format!("SELECT {JOB_COLUMNS} FROM jobs j WHERE j.id = ?1"),
        params![id],
        job_row_from_row,
    )
    .optional()?
    .ok_or_else(|| AppError::Invalid("That job is no longer in the list.".into()))
}

pub fn update_job(
    conn: &Connection,
    id: &str,
    update: &JobUpdate,
    now: DateTime<Utc>,
) -> AppResult<JobRow> {
    get_job(conn, id)?;
    let stamp = ts(now);
    if let Some(status) = &update.status {
        if !STATUSES.contains(&status.as_str()) {
            return Err(AppError::Invalid(format!("Unknown status \"{status}\".")));
        }
        let tx = conn.unchecked_transaction()?;
        change_status(&tx, id, status, &stamp)?;
        tx.commit()?;
    }
    if let Some(notes) = &update.notes {
        if notes.chars().count() > 5000 {
            return Err(AppError::Invalid(
                "Notes can be at most 5000 characters.".into(),
            ));
        }
        conn.execute(
            "UPDATE jobs SET notes = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, notes, stamp],
        )?;
    }
    if let Some(day) = &update.follow_up {
        let day = day.trim();
        let value: Option<String> = if day.is_empty() {
            None
        } else {
            NaiveDate::parse_from_str(day, "%Y-%m-%d").map_err(|_| {
                AppError::Invalid("Follow-up must be a date like 2026-12-31.".into())
            })?;
            Some(day.to_string())
        };
        conn.execute(
            "UPDATE jobs SET follow_up = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, value, stamp],
        )?;
    }
    get_job(conn, id)
}

/// Sets a job's status and notes when it changed. The caller holds the transaction.
fn change_status(conn: &Connection, id: &str, status: &str, stamp: &str) -> AppResult<()> {
    conn.execute(
        "INSERT INTO status_history (job_id, status, at)
         SELECT id, ?2, ?3 FROM jobs WHERE id = ?1 AND status <> ?2",
        params![id, status, stamp],
    )?;
    conn.execute(
        "UPDATE jobs SET status = ?2, updated_at = ?3 WHERE id = ?1 AND status <> ?2",
        params![id, status, stamp],
    )?;
    Ok(())
}

/// Marks the new jobs among `ids` as seen, or with `seen` false takes that back. Returns the ones
/// it changed.
pub fn set_seen(
    conn: &Connection,
    ids: &[String],
    seen: bool,
    now: DateTime<Utc>,
) -> AppResult<Vec<String>> {
    let (from, to) = if seen {
        ("new", "seen")
    } else {
        ("seen", "new")
    };
    let stamp = ts(now);
    let tx = conn.unchecked_transaction()?;
    let mut changed = Vec::new();
    for id in ids {
        let matches: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM jobs WHERE id = ?1 AND status = ?2)",
            params![id, from],
            |r| r.get(0),
        )?;
        if matches {
            change_status(&tx, id, to, &stamp)?;
            changed.push(id.clone());
        }
    }
    tx.commit()?;
    Ok(changed)
}

/// (jobs shown in the list, how many of them are still "new").
pub fn counts(conn: &Connection) -> AppResult<(i64, i64)> {
    Ok(conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(status = 'new'), 0) FROM jobs WHERE hidden_by_rules = 0",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?)
}

/// Drops what retention says to drop: untouched jobs a day after they expired, old call log rows.
pub fn prune(conn: &Connection, now: DateTime<Utc>) -> AppResult<()> {
    let cutoff = ts(now - Duration::days(1));
    conn.execute(
        "DELETE FROM jobs WHERE status IN ('new', 'seen', 'hidden') AND expires_at IS NOT NULL AND expires_at < ?1",
        params![cutoff],
    )?;
    conn.execute(
        "DELETE FROM api_calls WHERE at < ?1",
        params![ts(now - Duration::days(1))],
    )?;
    Ok(())
}

// ---- API call log ----

pub fn record_call(conn: &Connection, now: DateTime<Utc>, tool: &str, ok: bool) -> AppResult<()> {
    conn.execute(
        "INSERT INTO api_calls (at, tool, ok) VALUES (?1, ?2, ?3)",
        params![ts(now), tool, ok],
    )?;
    Ok(())
}

/// Calls this app made since `since`. LaraJobs counts every client together, so the real number
/// can only be higher.
pub fn calls_since(conn: &Connection, since: DateTime<Utc>) -> AppResult<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM api_calls WHERE at >= ?1",
        params![ts(since)],
        |r| r.get(0),
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn conn() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        init(&conn).unwrap();
        conn
    }

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 8, 12, 0, 0).unwrap()
    }

    fn input(name: &str) -> ProfileInput {
        ProfileInput {
            id: None,
            name: name.into(),
            filters: Filters {
                skills: vec!["laravel".into()],
                ..Filters::default()
            },
            enabled: true,
            notify: true,
            notify_min_score: 0,
        }
    }

    fn job(id: &str, company: &str) -> Job {
        Job {
            id: id.into(),
            title: format!("Engineer at {company}"),
            company: company.into(),
            skills: vec!["laravel".into()],
            expires_at: Some("2026-12-30T00:00:00.000000Z".into()),
            first_public_at: Some("2026-12-08T09:00:00.000000Z".into()),
            ..Job::default()
        }
    }

    #[test]
    fn an_old_database_gets_the_renamed_laravel_skill() {
        let conn = conn();
        let p = save_profile(&conn, &input("A")).unwrap();
        set_profile_run(&conn, p.id, Some("2026-12-08T11:00:00Z"), now(), None, 0).unwrap();
        let mut settings = Settings::default();
        settings.rules.preferred_skills = vec!["laravel".into(), "livewire".into()];
        set_settings(&conn, &settings).unwrap();
        upsert_job(&conn, &job("j1", "Acme"), p.id, &settings.rules, now()).unwrap();
        // The shape 1.0.0 left behind.
        conn.execute_batch("ALTER TABLE jobs DROP COLUMN score_parts; PRAGMA user_version = 0")
            .unwrap();

        init(&conn).unwrap();

        let profile = get_profile(&conn, p.id).unwrap();
        assert_eq!(profile.filters.skills, vec!["laravel-php"]);
        assert!(profile.checkpoint.is_some(), "it catches up from here");
        assert_eq!(
            get_settings(&conn).unwrap().rules.preferred_skills,
            vec!["laravel-php", "livewire"]
        );
        assert_eq!(
            get_job(&conn, "j1").unwrap().job.skills,
            vec!["laravel-php"]
        );
    }

    #[test]
    fn settings_round_trip_with_defaults() {
        let conn = conn();
        assert_eq!(get_settings(&conn).unwrap(), Settings::default());
        let s = Settings {
            interval_minutes: 30,
            rules: Rules {
                blocked_companies: vec!["Acme".into()],
                ..Rules::default()
            },
            ..Settings::default()
        };
        set_settings(&conn, &s).unwrap();
        assert_eq!(get_settings(&conn).unwrap(), s);
    }

    #[test]
    fn profile_changes_reset_the_checkpoint_only_when_the_search_changes() {
        let conn = conn();
        let p = save_profile(&conn, &input("Remote Laravel")).unwrap();
        set_profile_run(
            &conn,
            p.id,
            Some("2026-12-08T11:00:00.000000Z"),
            now(),
            None,
            3,
        )
        .unwrap();
        assert_eq!(
            get_profile(&conn, p.id).unwrap().checkpoint.as_deref(),
            Some("2026-12-08T11:00:00.000000Z")
        );

        let mut rename = input("Renamed");
        rename.id = Some(p.id);
        save_profile(&conn, &rename).unwrap();
        assert!(get_profile(&conn, p.id).unwrap().checkpoint.is_some());

        let mut change = input("Renamed");
        change.id = Some(p.id);
        change.filters.skills = vec!["react".into()];
        save_profile(&conn, &change).unwrap();
        assert!(get_profile(&conn, p.id).unwrap().checkpoint.is_none());
    }

    #[test]
    fn upsert_keeps_your_status_and_dedupes() {
        let conn = conn();
        let p = save_profile(&conn, &input("A")).unwrap();
        let rules = Rules::default();
        let first = upsert_job(&conn, &job("j1", "Acme"), p.id, &rules, now()).unwrap();
        assert!(first.is_new && first.visible);

        update_job(
            &conn,
            "j1",
            &JobUpdate {
                status: Some("applied".into()),
                notes: Some("sent CV".into()),
                follow_up: None,
            },
            now(),
        )
        .unwrap();
        let again = upsert_job(&conn, &job("j1", "Acme"), p.id, &rules, now()).unwrap();
        assert!(!again.is_new);

        let rows = list_jobs(
            &conn,
            &JobQuery {
                status: Some("all".into()),
                ..JobQuery::default()
            },
        )
        .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].status, "applied");
        assert_eq!(rows[0].notes, "sent CV");
        assert_eq!(rows[0].profile_ids, vec![p.id]);
    }

    #[test]
    fn rules_hide_jobs_and_rescoring_brings_them_back() {
        let conn = conn();
        let p = save_profile(&conn, &input("A")).unwrap();
        let blocking = Rules {
            blocked_companies: vec!["acme".into()],
            ..Rules::default()
        };
        let stored = upsert_job(&conn, &job("j1", "Acme"), p.id, &blocking, now()).unwrap();
        assert!(!stored.visible);
        assert_eq!(counts(&conn).unwrap(), (0, 0));

        rescore_all(&conn, &Rules::default(), now()).unwrap();
        assert_eq!(counts(&conn).unwrap(), (1, 1));
    }

    #[test]
    fn list_filters_by_status_profile_and_text() {
        let conn = conn();
        let a = save_profile(&conn, &input("A")).unwrap();
        let b = save_profile(&conn, &input("B")).unwrap();
        let rules = Rules::default();
        upsert_job(&conn, &job("j1", "Acme"), a.id, &rules, now()).unwrap();
        upsert_job(&conn, &job("j2", "Globex"), b.id, &rules, now()).unwrap();
        update_job(
            &conn,
            "j2",
            &JobUpdate {
                status: Some("saved".into()),
                ..JobUpdate::default()
            },
            now(),
        )
        .unwrap();

        let q = |f: &dyn Fn(&mut JobQuery)| {
            let mut query = JobQuery::default();
            f(&mut query);
            list_jobs(&conn, &query).unwrap().len()
        };
        assert_eq!(q(&|_| {}), 2);
        assert_eq!(q(&|x| x.profile_id = Some(a.id)), 1);
        assert_eq!(q(&|x| x.status = Some("tracked".into())), 1);
        assert_eq!(q(&|x| x.status = Some("new".into())), 1);
        assert_eq!(q(&|x| x.search = Some("glob".into())), 1);
        assert_eq!(q(&|x| x.search = Some("100%".into())), 0);
        assert!(
            list_jobs(
                &conn,
                &JobQuery {
                    status: Some("bogus".into()),
                    ..JobQuery::default()
                }
            )
            .is_err()
        );
    }

    #[test]
    fn prune_drops_only_untouched_expired_jobs() {
        let conn = conn();
        let p = save_profile(&conn, &input("A")).unwrap();
        let rules = Rules::default();
        let mut old = job("old", "Acme");
        old.expires_at = Some("2026-12-01T00:00:00.000000Z".into());
        let mut kept = job("kept", "Acme");
        kept.expires_at = Some("2026-12-01T00:00:00.000000Z".into());
        upsert_job(&conn, &old, p.id, &rules, now()).unwrap();
        upsert_job(&conn, &kept, p.id, &rules, now()).unwrap();
        update_job(
            &conn,
            "kept",
            &JobUpdate {
                status: Some("applied".into()),
                ..JobUpdate::default()
            },
            now(),
        )
        .unwrap();

        prune(&conn, now()).unwrap();
        let rows = list_jobs(
            &conn,
            &JobQuery {
                status: Some("all".into()),
                ..JobQuery::default()
            },
        )
        .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].job.id, "kept");
    }

    #[test]
    fn call_log_counts_the_last_hour() {
        let conn = conn();
        record_call(&conn, now() - Duration::minutes(90), "search_jobs", true).unwrap();
        record_call(&conn, now() - Duration::minutes(10), "search_jobs", true).unwrap();
        record_call(&conn, now(), "search_jobs", false).unwrap();
        assert_eq!(calls_since(&conn, now() - Duration::hours(1)).unwrap(), 2);
    }

    fn set_status(conn: &Connection, id: &str, status: &str) -> JobRow {
        let update = JobUpdate {
            status: Some(status.into()),
            ..JobUpdate::default()
        };
        update_job(conn, id, &update, now()).unwrap()
    }

    #[test]
    fn history_records_each_change_of_status() {
        let conn = conn();
        let p = save_profile(&conn, &input("A")).unwrap();
        upsert_job(&conn, &job("j1", "Acme"), p.id, &Rules::default(), now()).unwrap();
        assert!(get_job(&conn, "j1").unwrap().history.is_empty());

        set_status(&conn, "j1", "saved");
        set_status(&conn, "j1", "saved");
        let row = set_status(&conn, "j1", "applied");
        let statuses: Vec<&str> = row.history.iter().map(|h| h.status.as_str()).collect();
        assert_eq!(statuses, ["saved", "applied"]);
        assert_eq!(row.history[1].at, ts(now()));
    }

    #[test]
    fn marking_seen_only_touches_new_jobs_and_can_be_undone() {
        let conn = conn();
        let p = save_profile(&conn, &input("A")).unwrap();
        for id in ["j1", "j2"] {
            upsert_job(&conn, &job(id, "Acme"), p.id, &Rules::default(), now()).unwrap();
        }
        set_status(&conn, "j2", "applied");
        let ids = vec!["j1".to_string(), "j2".to_string(), "gone".to_string()];

        assert_eq!(set_seen(&conn, &ids, true, now()).unwrap(), ["j1"]);
        assert_eq!(counts(&conn).unwrap(), (2, 0));
        assert_eq!(set_seen(&conn, &ids, false, now()).unwrap(), ["j1"]);
        assert_eq!(get_job(&conn, "j1").unwrap().status, "new");
        assert_eq!(get_job(&conn, "j2").unwrap().status, "applied");
    }

    #[test]
    fn rules_never_hide_a_job_you_have_acted_on() {
        let conn = conn();
        let p = save_profile(&conn, &input("A")).unwrap();
        for id in ["j1", "j2"] {
            upsert_job(&conn, &job(id, "Acme"), p.id, &Rules::default(), now()).unwrap();
        }
        set_status(&conn, "j2", "applied");
        let blocking = Rules {
            blocked_companies: vec!["Acme".into()],
            ..Rules::default()
        };
        rescore_all(&conn, &blocking, now()).unwrap();

        let rows = list_jobs(&conn, &JobQuery::default()).unwrap();
        let ids: Vec<&str> = rows.iter().map(|r| r.job.id.as_str()).collect();
        assert_eq!(ids, ["j2"]);
    }

    #[test]
    fn follow_up_must_be_a_date() {
        let conn = conn();
        let p = save_profile(&conn, &input("A")).unwrap();
        upsert_job(&conn, &job("j1", "Acme"), p.id, &Rules::default(), now()).unwrap();
        let bad = JobUpdate {
            follow_up: Some("next week".into()),
            ..JobUpdate::default()
        };
        assert!(update_job(&conn, "j1", &bad, now()).is_err());
        let good = JobUpdate {
            follow_up: Some("2026-12-15".into()),
            ..JobUpdate::default()
        };
        assert_eq!(
            update_job(&conn, "j1", &good, now())
                .unwrap()
                .follow_up
                .as_deref(),
            Some("2026-12-15")
        );
        let clear = JobUpdate {
            follow_up: Some("".into()),
            ..JobUpdate::default()
        };
        assert_eq!(
            update_job(&conn, "j1", &clear, now()).unwrap().follow_up,
            None
        );
    }
}
