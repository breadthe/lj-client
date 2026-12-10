//! Your own rules on top of LaraJobs' filters: what to hide, and how to rank what's left.
//!
//! The score is 0 to 100 and only uses the summary fields LaraJobs sends (no descriptions):
//!
//! | Points | When |
//! | --- | --- |
//! | up to 40 | preferred skills the job lists (full marks at 4 or more matches, or all of them if you listed fewer) |
//! | up to 15 | preferred intents (same scale) |
//! | 30 | the job is in a country you prefer (or is worldwide remote) |
//! | 10 | seniority is one you prefer |
//! | 15 | a salary floor is set and the job's top pay reaches it |
//! | 10 | you prefer remote and the job is remote or worldwide |
//! | 10 | the company is one you prefer |
//! | 10 or 5 | first listed in the last 24 hours, or the last 3 days |

use std::collections::HashSet;

use chrono::{DateTime, Duration, Utc};

use crate::model::{Job, Rules, ScorePart};

/// None when the rules hide the job, otherwise what its score is made of.
pub fn evaluate(job: &Job, rules: &Rules, now: DateTime<Utc>) -> Option<Vec<ScorePart>> {
    if is_blocked(job, rules) {
        None
    } else {
        Some(breakdown(job, rules, now))
    }
}

/// The score: the parts added up, at most 100.
pub fn total(parts: &[ScorePart]) -> i64 {
    parts.iter().map(|p| p.points).sum::<i64>().clamp(0, 100)
}

fn lowered(values: &[String]) -> Vec<String> {
    values
        .iter()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

pub fn is_blocked(job: &Job, rules: &Rules) -> bool {
    let company = job.company.to_lowercase();
    let title = job.title.to_lowercase();
    if lowered(&rules.blocked_companies)
        .iter()
        .any(|b| company.contains(b.as_str()))
    {
        return true;
    }
    if lowered(&rules.exclude_keywords)
        .iter()
        .any(|k| title.contains(k.as_str()) || company.contains(k.as_str()))
    {
        return true;
    }
    if let Some(max) = rules.max_eligible_countries {
        let eligible: HashSet<String> = job
            .locations
            .iter()
            .filter(|l| l.kind.as_deref() == Some("remote_eligibility"))
            .filter_map(|l| l.country.as_deref())
            .map(str::to_uppercase)
            .collect();
        if eligible.len() > max as usize {
            return true;
        }
    }
    let blocked: Vec<String> = rules
        .blocked_countries
        .iter()
        .map(|c| c.trim().to_uppercase())
        .filter(|c| !c.is_empty())
        .collect();
    if !blocked.is_empty() && !job.remote_worldwide && !job.locations.is_empty() {
        let all_blocked = job.locations.iter().all(|l| {
            l.country
                .as_deref()
                .map(|c| blocked.contains(&c.to_uppercase()))
                .unwrap_or(false)
        });
        if all_blocked {
            return true;
        }
    }
    false
}

/// Which of `wanted` appear in `have`, ignoring case.
fn overlap(have: &[String], wanted: &[String]) -> Vec<String> {
    let have: Vec<String> = have.iter().map(|s| s.to_lowercase()).collect();
    lowered(wanted)
        .into_iter()
        .filter(|w| have.contains(w))
        .collect()
}

/// Up to `points`, scaling with the share of `wanted` matched (capped at `cap` matches).
fn share(have: &[String], wanted: &[String], points: i64, cap: usize) -> (i64, Vec<String>) {
    let needed = lowered(wanted).len().min(cap).max(1) as f64;
    let matched = overlap(have, wanted);
    let ratio = (matched.len() as f64 / needed).min(1.0);
    ((points as f64 * ratio).round() as i64, matched)
}

/// Second only to skills, so a job in the right country outranks one that merely fits on seniority,
/// pay and company together.
const COUNTRY_POINTS: i64 = 30;

/// True when any of the job's locations is in `preferred`. Worldwide remote jobs can be done from
/// anywhere, so they count too.
fn in_preferred_country(job: &Job, preferred: &[String]) -> bool {
    let preferred: Vec<String> = preferred
        .iter()
        .map(|c| c.trim().to_uppercase())
        .filter(|c| !c.is_empty())
        .collect();
    if preferred.is_empty() {
        return false;
    }
    job.remote_worldwide
        || job.locations.iter().any(|l| {
            l.country
                .as_deref()
                .is_some_and(|c| preferred.contains(&c.to_uppercase()))
        })
}

/// One entry for each rule that gave the job points.
pub fn breakdown(job: &Job, rules: &Rules, now: DateTime<Utc>) -> Vec<ScorePart> {
    let mut parts = Vec::new();
    let mut add = |rule: &str, points: i64, matched: Vec<String>| {
        if points > 0 {
            parts.push(ScorePart {
                rule: rule.into(),
                points,
                matched,
            });
        }
    };

    let (points, matched) = share(&job.skills, &rules.preferred_skills, 40, 4);
    add("skills", points, matched);
    let (points, matched) = share(&job.intents, &rules.preferred_intents, 15, 4);
    add("focus", points, matched);

    if in_preferred_country(job, &rules.preferred_countries) {
        add("country", COUNTRY_POINTS, Vec::new());
    }

    let seniority_match = job
        .seniority
        .as_deref()
        .is_some_and(|level| lowered(&rules.preferred_seniority).contains(&level.to_lowercase()));
    if seniority_match {
        add("seniority", 10, Vec::new());
    }

    if let Some(floor) = rules.salary_floor_usd {
        let top = job.salary.as_ref().and_then(|s| s.annual_max_usd);
        if floor > 0 && top.is_some_and(|t| t >= floor as f64) {
            add("pay", 15, Vec::new());
        }
    }

    if rules.prefer_remote && (job.remote_worldwide || job.workplace.iter().any(|w| w == "remote"))
    {
        add("remote", 10, Vec::new());
    }

    let company = job.company.to_lowercase();
    if lowered(&rules.preferred_companies)
        .iter()
        .any(|c| company.contains(c.as_str()))
    {
        add("company", 10, Vec::new());
    }

    if let Some(first) = job
        .first_public_at
        .as_deref()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
    {
        let age = now.signed_duration_since(first.with_timezone(&Utc));
        if age < Duration::hours(24) {
            add("fresh", 10, Vec::new());
        } else if age < Duration::hours(72) {
            add("fresh", 5, Vec::new());
        }
    }

    parts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Location, Salary};
    use chrono::TimeZone;

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 8, 12, 0, 0).unwrap()
    }

    fn score(job: &Job, rules: &Rules, now: DateTime<Utc>) -> i64 {
        total(&breakdown(job, rules, now))
    }

    fn job() -> Job {
        Job {
            id: "j1".into(),
            title: "Senior Laravel Engineer".into(),
            company: "Acme Corp".into(),
            workplace: vec!["remote".into()],
            skills: vec![
                "laravel".into(),
                "php".into(),
                "mysql".into(),
                "vue-js".into(),
            ],
            intents: vec!["backend".into(), "api".into()],
            seniority: Some("senior".into()),
            locations: vec![Location {
                label: Some("Berlin".into()),
                country: Some("DE".into()),
                kind: Some("workplace".into()),
            }],
            first_public_at: Some("2026-12-08T06:00:00.000000Z".into()),
            salary: Some(Salary {
                annual_max_usd: Some(130_000.0),
                ..Salary::default()
            }),
            ..Job::default()
        }
    }

    #[test]
    fn no_preferences_scores_only_freshness() {
        assert_eq!(score(&job(), &Rules::default(), now()), 10);
    }

    #[test]
    fn preferences_add_up() {
        let rules = Rules {
            preferred_skills: vec![
                "Laravel".into(),
                "PHP".into(),
                "mysql".into(),
                "vue-js".into(),
            ],
            preferred_intents: vec!["backend".into()],
            preferred_seniority: vec!["senior".into()],
            salary_floor_usd: Some(120_000),
            prefer_remote: true,
            preferred_companies: vec!["acme".into()],
            ..Rules::default()
        };
        // 40 + 15 + 10 + 15 + 10 + 10 + 10 = 110, capped at 100
        assert_eq!(score(&job(), &rules, now()), 100);
    }

    #[test]
    fn partial_skill_match_scales() {
        let rules = Rules {
            preferred_skills: vec!["laravel".into(), "rust".into()],
            ..Rules::default()
        };
        // one of two wanted skills: 40 * 1/2, plus 10 for freshness
        assert_eq!(score(&job(), &rules, now()), 30);
        let parts = breakdown(&job(), &rules, now());
        assert_eq!(
            (parts[0].rule.as_str(), parts[0].points, &parts[0].matched),
            ("skills", 20, &vec!["laravel".to_string()])
        );
        assert_eq!((parts[1].rule.as_str(), parts[1].points), ("fresh", 10));
        assert_eq!(parts.len(), 2);
    }

    #[test]
    fn preferred_country_adds_heavy_bonus() {
        let rules = Rules {
            preferred_countries: vec!["de".into()],
            ..Rules::default()
        };
        // 30 for Germany, plus 10 for freshness
        assert_eq!(score(&job(), &rules, now()), 40);

        let elsewhere = Rules {
            preferred_countries: vec!["US".into()],
            ..Rules::default()
        };
        assert_eq!(score(&job(), &elsewhere, now()), 10);

        // Worldwide remote works from any country.
        let mut worldwide = job();
        worldwide.remote_worldwide = true;
        worldwide.locations.clear();
        assert_eq!(score(&worldwide, &elsewhere, now()), 40);
    }

    #[test]
    fn blocks_by_company_keyword_and_country() {
        let mut rules = Rules {
            blocked_companies: vec!["acme".into()],
            ..Rules::default()
        };
        assert!(is_blocked(&job(), &rules));

        rules = Rules {
            exclude_keywords: vec!["laravel".into()],
            ..Rules::default()
        };
        assert!(is_blocked(&job(), &rules));

        rules = Rules {
            blocked_countries: vec!["de".into()],
            ..Rules::default()
        };
        assert!(is_blocked(&job(), &rules));

        // Worldwide jobs aren't tied to one country.
        let mut worldwide = job();
        worldwide.remote_worldwide = true;
        assert!(!is_blocked(&worldwide, &rules));

        rules = Rules {
            blocked_countries: vec!["US".into()],
            ..Rules::default()
        };
        assert!(!is_blocked(&job(), &rules));
    }

    #[test]
    fn hides_jobs_open_to_too_many_countries() {
        let mut broad = job();
        broad.locations = vec![Location {
            label: Some("Saltillo, Mexico".into()),
            country: Some("MX".into()),
            kind: Some("workplace".into()),
        }];
        for i in 0..11u8 {
            broad.locations.push(Location {
                label: None,
                country: Some(format!("A{}", (b'A' + i) as char)),
                kind: Some("remote_eligibility".into()),
            });
        }
        let rules = Rules::default();
        assert_eq!(rules.max_eligible_countries, Some(10));
        assert!(is_blocked(&broad, &rules));

        // Exactly the limit is fine, and the workplace country isn't counted.
        broad.locations.pop();
        assert!(!is_blocked(&broad, &rules));

        // Off when unset.
        broad.locations.push(Location {
            country: Some("ZZ".into()),
            kind: Some("remote_eligibility".into()),
            ..Location::default()
        });
        let off = Rules {
            max_eligible_countries: None,
            ..Rules::default()
        };
        assert!(!is_blocked(&broad, &off));
    }

    #[test]
    fn evaluate_hides_blocked_jobs() {
        let rules = Rules {
            blocked_companies: vec!["acme".into()],
            ..Rules::default()
        };
        assert_eq!(evaluate(&job(), &rules, now()), None);
        let parts = evaluate(&job(), &Rules::default(), now()).unwrap();
        assert_eq!(total(&parts), 10);
    }
}
