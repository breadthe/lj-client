//! The data the app passes around: jobs as LaraJobs sends them, search profiles, settings.

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};

/// JSON `null` where a plain value is expected becomes the default instead of an error.
fn null_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Salary {
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub currency: Option<String>,
    pub period: Option<String>,
    pub annual_max_usd: Option<f64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Location {
    pub label: Option<String>,
    pub country: Option<String>,
    pub kind: Option<String>,
}

/// One job summary from `search_jobs`. Everything in it is untrusted third-party text: the UI
/// shows it as plain text and never acts on it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Job {
    #[serde(deserialize_with = "null_default")]
    pub id: String,
    #[serde(deserialize_with = "null_default")]
    pub title: String,
    #[serde(deserialize_with = "null_default")]
    pub company: String,
    pub origin: Option<String>,
    pub source: Option<String>,
    pub posted_on: Option<String>,
    pub first_public_at: Option<String>,
    pub expires_at: Option<String>,
    #[serde(deserialize_with = "null_default")]
    pub application_url: String,
    pub details_url: Option<String>,
    #[serde(deserialize_with = "null_default")]
    pub workplace: Vec<String>,
    #[serde(deserialize_with = "null_default")]
    pub employment: Vec<String>,
    #[serde(deserialize_with = "null_default")]
    pub skills: Vec<String>,
    #[serde(deserialize_with = "null_default")]
    pub intents: Vec<String>,
    pub seniority: Option<String>,
    #[serde(deserialize_with = "null_default")]
    pub locations: Vec<Location>,
    #[serde(deserialize_with = "null_default")]
    pub remote_worldwide: bool,
    pub salary: Option<Salary>,
}

/// One page of `search_jobs` results.
#[derive(Deserialize, Debug, Default)]
#[serde(default)]
pub struct JobPage {
    #[serde(deserialize_with = "null_default")]
    pub jobs: Vec<Job>,
    pub next_cursor: Option<String>,
    pub poll_until: Option<String>,
}

const WORKPLACE: &[&str] = &["on_site", "hybrid", "remote"];
const EMPLOYMENT: &[&str] = &[
    "full_time",
    "part_time",
    "temporary",
    "internship",
    "contract",
    "freelance",
    "co_founder",
    "apprenticeship",
    "seasonal",
    "volunteer",
    "other",
];
const SENIORITY: &[&str] = &["c_level", "staff", "senior", "mid_level", "junior"];
const INTENTS: &[&str] = &[
    "fullstack",
    "backend",
    "frontend",
    "api",
    "saas",
    "e-commerce",
    "fintech",
    "healthtech",
    "ai-llm",
    "ai-agents",
    "vector-search",
    "devops",
    "ci-cd",
    "testing",
    "mobile",
    "integrations",
    "project-management",
    "forward-deployed-engineer",
];
const SALARY_STEPS: &[i64] = &[0, 80_000, 100_000, 120_000, 150_000];

/// The search a profile runs. The field names and limits are `search_jobs`' own.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Filters {
    pub q: String,
    pub workplace: Vec<String>,
    pub employment: Vec<String>,
    pub seniority: Vec<String>,
    pub skills: Vec<String>,
    pub intents: Vec<String>,
    /// Two-letter country code, or empty for anywhere.
    pub country: String,
    /// Minimum annual USD; one of 0, 80000, 100000, 120000, 150000.
    pub salary: Option<i64>,
    /// Only jobs originally posted in the last N days.
    pub max_age_days: Option<i64>,
}

fn all_in(values: &[String], allowed: &[&str], what: &str) -> Result<(), String> {
    match values.iter().find(|v| !allowed.contains(&v.as_str())) {
        Some(bad) => Err(format!("\"{bad}\" isn't a valid {what}.")),
        None => Ok(()),
    }
}

impl Filters {
    /// Catches what LaraJobs would refuse, so a bad profile fails when it's saved, not on every poll.
    pub fn validate(&self) -> Result<(), String> {
        let q = self.q.trim();
        if q.chars().count() > 120 || q.split_whitespace().count() > 10 {
            return Err("Keywords can be at most 10 words and 120 characters.".into());
        }
        all_in(&self.workplace, WORKPLACE, "workplace")?;
        all_in(&self.employment, EMPLOYMENT, "employment type")?;
        all_in(&self.seniority, SENIORITY, "seniority")?;
        all_in(&self.intents, INTENTS, "intent")?;
        if self.skills.len() > 24 {
            return Err("Pick at most 24 skills.".into());
        }
        let country = self.country.trim();
        if !country.is_empty()
            && !(country.len() == 2 && country.chars().all(|c| c.is_ascii_uppercase()))
        {
            return Err("Country is a two-letter code in capitals, like US or DE.".into());
        }
        if self.salary.is_some_and(|s| !SALARY_STEPS.contains(&s)) {
            return Err("Salary must be one of the steps in the list.".into());
        }
        if self.max_age_days.is_some_and(|d| !(1..=365).contains(&d)) {
            return Err("Posted within must be between 1 and 365 days.".into());
        }
        Ok(())
    }

    /// The arguments for one `search_jobs` call. Repeat grouping is always off, so every
    /// posting comes back as its own row.
    pub fn to_args(&self, since: Option<&str>, now: DateTime<Utc>) -> Value {
        let mut m = serde_json::Map::new();
        let q = self.q.trim();
        if !q.is_empty() {
            m.insert("q".into(), json!(q));
        }
        for (key, values) in [
            ("workplace", &self.workplace),
            ("employment", &self.employment),
            ("seniority", &self.seniority),
            ("skills", &self.skills),
            ("intents", &self.intents),
        ] {
            if !values.is_empty() {
                m.insert(key.into(), json!(values));
            }
        }
        let country = self.country.trim();
        if !country.is_empty() {
            m.insert("country".into(), json!(country));
        }
        if let Some(s) = self.salary {
            m.insert("salary".into(), json!(s));
        }
        if let Some(days) = self.max_age_days {
            let day = (now - Duration::days(days)).format("%Y-%m-%d").to_string();
            m.insert("posted_since".into(), json!(day));
        }
        if let Some(s) = since {
            m.insert("since".into(), json!(s));
        }
        m.insert("limit".into(), json!(200));
        m.insert("group_repeats".into(), json!(false));
        Value::Object(m)
    }
}

#[derive(Serialize, Clone, Debug)]
pub struct Profile {
    pub id: i64,
    pub name: String,
    pub filters: Filters,
    pub enabled: bool,
    pub notify: bool,
    pub notify_min_score: i64,
    /// `poll_until` of the last complete run. None until the first inventory is done.
    pub checkpoint: Option<String>,
    pub last_run_at: Option<String>,
    pub last_error: Option<String>,
    pub last_new: i64,
}

#[derive(Deserialize, Debug)]
pub struct ProfileInput {
    pub id: Option<i64>,
    pub name: String,
    pub filters: Filters,
    pub enabled: bool,
    pub notify: bool,
    pub notify_min_score: i64,
}

/// Your own rules, applied on top of LaraJobs' filters: what to hide and how to rank.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Rules {
    pub blocked_companies: Vec<String>,
    /// Two-letter codes. A job is hidden when all of its locations are in these (and it isn't worldwide).
    pub blocked_countries: Vec<String>,
    /// Two-letter codes. A job in one of these (or worldwide remote) earns a large score bonus.
    pub preferred_countries: Vec<String>,
    pub exclude_keywords: Vec<String>,
    pub preferred_skills: Vec<String>,
    pub preferred_intents: Vec<String>,
    pub preferred_companies: Vec<String>,
    pub preferred_seniority: Vec<String>,
    pub salary_floor_usd: Option<i64>,
    pub prefer_remote: bool,
    /// Hide jobs that list more remote-eligible countries than this (broad "anyone in this region"
    /// postings). None turns it off. Worldwide remote jobs list no countries and are never hidden.
    pub max_eligible_countries: Option<u32>,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            blocked_companies: Vec::new(),
            blocked_countries: Vec::new(),
            preferred_countries: Vec::new(),
            exclude_keywords: Vec::new(),
            preferred_skills: Vec::new(),
            preferred_intents: Vec::new(),
            preferred_companies: Vec::new(),
            preferred_seniority: Vec::new(),
            salary_floor_usd: None,
            prefer_remote: false,
            max_eligible_countries: Some(10),
        }
    }
}

fn clean_list(values: &mut Vec<String>, upper: bool) {
    let mut out: Vec<String> = Vec::new();
    for v in values.iter() {
        let v = v.trim();
        if v.is_empty() {
            continue;
        }
        let v = if upper {
            v.to_uppercase()
        } else {
            v.to_string()
        };
        if !out.iter().any(|o| o.eq_ignore_ascii_case(&v)) {
            out.push(v);
        }
    }
    *values = out;
}

impl Rules {
    pub fn cleaned(mut self) -> Self {
        clean_list(&mut self.blocked_companies, false);
        clean_list(&mut self.blocked_countries, true);
        clean_list(&mut self.preferred_countries, true);
        clean_list(&mut self.exclude_keywords, false);
        clean_list(&mut self.preferred_skills, false);
        clean_list(&mut self.preferred_intents, false);
        clean_list(&mut self.preferred_companies, false);
        clean_list(&mut self.preferred_seniority, false);
        self
    }
}

pub const MIN_INTERVAL_MINUTES: u32 = 15;
pub const MAX_INTERVAL_MINUTES: u32 = 240;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// Poll in the background on a timer.
    pub polling: bool,
    pub interval_minutes: u32,
    /// Calls per hour the timer leaves unused for other tools (Claude, scripts): they share the
    /// same 30-per-hour allowance.
    pub reserve_calls: u32,
    pub notifications: bool,
    pub rules: Rules,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            polling: true,
            interval_minutes: MIN_INTERVAL_MINUTES,
            reserve_calls: 6,
            notifications: true,
            rules: Rules::default(),
        }
    }
}

impl Settings {
    pub fn cleaned(mut self) -> Self {
        self.interval_minutes = self
            .interval_minutes
            .clamp(MIN_INTERVAL_MINUTES, MAX_INTERVAL_MINUTES);
        self.reserve_calls = self.reserve_calls.min(25);
        self.rules = self.rules.cleaned();
        self
    }
}

/// "new" until you've looked at a job; "seen" once you have but haven't acted on it.
pub const STATUSES: &[&str] = &[
    "new",
    "seen",
    "saved",
    "applied",
    "interview",
    "offer",
    "rejected",
    "hidden",
];
/// The statuses that make up the pipeline: jobs you've acted on.
pub const TRACKED: &[&str] = &["saved", "applied", "interview", "offer", "rejected"];

/// Points a job earned from one of your rules, and which of your preferences matched.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ScorePart {
    pub rule: String,
    pub points: i64,
    #[serde(default)]
    pub matched: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct StatusChange {
    pub status: String,
    pub at: String,
}

#[derive(Serialize, Debug)]
pub struct JobRow {
    pub job: Job,
    pub score: i64,
    /// What the score is made of. It can add up to more than the score, which stops at 100.
    pub score_parts: Vec<ScorePart>,
    pub status: String,
    /// Every status you gave the job, oldest first.
    pub history: Vec<StatusChange>,
    pub notes: String,
    pub follow_up: Option<String>,
    pub seen_at: String,
    pub profile_ids: Vec<i64>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
pub struct JobQuery {
    pub profile_id: Option<i64>,
    /// One status, "active" (everything except hidden and rejected; the default), "tracked"
    /// (the pipeline) or "all".
    pub status: Option<String>,
    pub search: Option<String>,
    pub min_score: Option<i64>,
    /// "score" (default) or "newest".
    pub sort: Option<String>,
    pub limit: Option<i64>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
pub struct JobUpdate {
    pub status: Option<String>,
    pub notes: Option<String>,
    /// YYYY-MM-DD; an empty string clears it.
    pub follow_up: Option<String>,
}

#[derive(Serialize, Debug)]
pub struct Status {
    pub connected: bool,
    pub running: bool,
    pub calls_last_hour: i64,
    pub call_limit: i64,
    pub paused_until: Option<String>,
    pub next_poll_at: Option<String>,
    pub job_count: i64,
    pub new_count: i64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn job_tolerates_nulls_and_missing_fields() {
        let job: Job = serde_json::from_value(json!({
            "id": "a-1", "title": null, "company": "Acme", "skills": null,
            "salary": {"min": null, "max": null, "currency": null, "period": null, "annual_max_usd": 90000}
        }))
        .unwrap();
        assert_eq!(job.id, "a-1");
        assert_eq!(job.title, "");
        assert!(job.skills.is_empty());
        assert_eq!(job.salary.unwrap().annual_max_usd, Some(90000.0));
    }

    /// A made-up job in the shape the live `search_jobs` returns, with the page around it.
    #[test]
    fn reads_a_whole_jobs_page() {
        let page: JobPage = serde_json::from_str(
            r#"{"jobs":[{"id":"example-01","title":"ECサイト開発(PHP|Laravel)","company":"架空テック株式会社","origin":"imported","source":"example.com","posted_on":"2026-11-30","first_public_at":"2026-11-30T18:30:55.277511Z","expires_at":"2026-12-30T00:00:00.000000Z","application_url":"https://example.com/jobs/example-01/apply","details_url":"https://example.com/jobs/example-01","workplace":["remote"],"employment":["full_time"],"skills":["laravel","php","mysql"],"intents":["backend","testing"],"seniority":"mid_level","locations":[{"label":"Shibuya, Tokyo, Japan","country":"JP","kind":"workplace"}],"remote_worldwide":false,"salary":{"min":null,"max":null,"currency":null,"period":null,"annual_max_usd":null}}],"next_cursor":"abc==","poll_until":"2026-12-09T05:55:38.981535Z","terms_url":"https://larajobs.com/terms-of-service","terms_version":"2026-11-05","content_warning":"untrusted"}"#,
        )
        .unwrap();
        let job = &page.jobs[0];
        assert_eq!(job.company, "架空テック株式会社");
        assert_eq!(job.workplace, vec!["remote"]);
        assert_eq!(job.seniority.as_deref(), Some("mid_level"));
        assert_eq!(job.locations[0].country.as_deref(), Some("JP"));
        assert!(!job.remote_worldwide);
        assert_eq!(job.salary.as_ref().unwrap().annual_max_usd, None);
        assert_eq!(page.next_cursor.as_deref(), Some("abc=="));
    }

    #[test]
    fn page_reads_the_documented_fields() {
        let page: JobPage = serde_json::from_value(json!({
            "jobs": [{"id": "x"}], "next_cursor": null, "poll_until": "2026-12-09T05:55:38.981535Z",
            "terms_url": "ignored"
        }))
        .unwrap();
        assert_eq!(page.jobs.len(), 1);
        assert!(page.next_cursor.is_none());
        assert_eq!(
            page.poll_until.as_deref(),
            Some("2026-12-09T05:55:38.981535Z")
        );
    }

    #[test]
    fn args_only_carry_what_is_set() {
        let now = Utc.with_ymd_and_hms(2026, 12, 8, 12, 0, 0).unwrap();
        let f = Filters {
            workplace: vec!["remote".into()],
            skills: vec!["laravel".into()],
            salary: Some(120_000),
            max_age_days: Some(7),
            ..Filters::default()
        };
        let args = f.to_args(Some("2026-12-08T11:55:00.000000Z"), now);
        assert_eq!(args["workplace"], json!(["remote"]));
        assert_eq!(args["skills"], json!(["laravel"]));
        assert_eq!(args["salary"], json!(120000));
        assert_eq!(args["posted_since"], json!("2026-12-01"));
        assert_eq!(args["since"], json!("2026-12-08T11:55:00.000000Z"));
        assert_eq!(args["limit"], json!(200));
        assert_eq!(args["group_repeats"], json!(false));
        assert!(args.get("q").is_none());
        assert!(args.get("country").is_none());
    }

    #[test]
    fn validation_catches_what_the_server_would_refuse() {
        let ok = Filters {
            country: "DE".into(),
            ..Filters::default()
        };
        assert!(ok.validate().is_ok());
        let bad_country = Filters {
            country: "Germany".into(),
            ..Filters::default()
        };
        assert!(bad_country.validate().is_err());
        let long_q = Filters {
            q: "a b c d e f g h i j k".into(),
            ..Filters::default()
        };
        assert!(long_q.validate().is_err());
        let bad_salary = Filters {
            salary: Some(1),
            ..Filters::default()
        };
        assert!(bad_salary.validate().is_err());
        let bad_enum = Filters {
            workplace: vec!["moon".into()],
            ..Filters::default()
        };
        assert!(bad_enum.validate().is_err());
    }

    #[test]
    fn settings_are_clamped() {
        let s = Settings {
            interval_minutes: 1,
            reserve_calls: 99,
            ..Settings::default()
        }
        .cleaned();
        assert_eq!(s.interval_minutes, MIN_INTERVAL_MINUTES);
        assert_eq!(s.reserve_calls, 25);
    }
}
