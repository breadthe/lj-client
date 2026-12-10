#!/usr/bin/env python3
"""Fills a demo database with made-up jobs, for the screenshots in MANUAL.md.

Every company, job and link here is invented. Never point this at your real database: it empties
the tables first. How to use it is in README.md ("Screenshots").

    python3 scripts/demo-data.py path/to/larajobs.db
"""

import json
import sqlite3
import sys
from datetime import datetime, timedelta, timezone
from pathlib import Path

NOW = datetime.now(timezone.utc)


def ts(**ago):
    return (NOW - timedelta(**ago)).strftime("%Y-%m-%dT%H:%M:%S.000Z")


def day(offset):
    return (datetime.now() + timedelta(days=offset)).strftime("%Y-%m-%d")


# title, company, where [(label, country)] or "world", workplace, employment, seniority,
# salary (min, max, currency) or None, skills, intents, hours since listed, days until expiry,
# profiles, status, notes, follow-up (days from today)
JOBS = [
    ("Senior Laravel Engineer", "Paperplane Studio", "world", "remote", "full_time", "senior",
     (110000, 135000, "USD"), "laravel livewire vue-js tailwind mysql", "saas fullstack", 2, 28,
     (1, 2), "new", "", None),
    ("Laravel Developer, AI Features", "Kestrel Works", [("Berlin, Germany", "DE")], "remote",
     "full_time", "senior", (90000, 105000, "EUR"), "laravel php openai postgresql redis",
     "ai-llm backend api", 5, 27, (1, 3), "new", "", None),
    ("Full-Stack Developer (Laravel + Vue)", "Harborline Logistics",
     [("Rotterdam, Netherlands", "NL")], "hybrid", "full_time", "mid_level",
     (65000, 80000, "EUR"), "laravel vue-js inertia-js tailwind docker", "fullstack saas", 9, 25,
     (3,), "new", "", None),
    ("Filament Specialist", "Quiet Fox Software", [("Lisbon, Portugal", "PT")], "remote",
     "contract", "senior", None, "laravel filament livewire pest", "backend saas", 21, 6,
     (2,), "new", "", None),
    ("Backend Engineer, Payments", "Orbit Ledger", "world", "remote", "full_time", "staff",
     (140000, 170000, "USD"), "laravel php mysql redis stripe amazon-web-services",
     "fintech api backend", 30, 29, (1,), "new", "", None),
    ("PHP Developer", "Maple Stack", [("Toronto, Canada", "CA")], "on_site", "full_time",
     "mid_level", (85000, 95000, "CAD"), "php mysql jquery", "backend", 52, 20,
     (3,), "new", "", None),
    # The same role listed twice more, to show how reposts are grouped.
    ("PHP Developer", "Maple Stack", [("Vancouver, Canada", "CA")], "on_site", "full_time",
     "mid_level", (85000, 95000, "CAD"), "php mysql jquery", "backend", 53, 20,
     (3,), "new", "", None),
    ("PHP Developer", "Maple Stack", [("Montreal, Canada", "CA")], "on_site", "full_time",
     "mid_level", (85000, 95000, "CAD"), "php mysql jquery", "backend", 54, 20,
     (3,), "new", "", None),
    ("Lead Developer, E-commerce", "Tidewater Goods", [("Austin, United States", "US")], "hybrid",
     "full_time", "staff", (150000, 165000, "USD"), "laravel vue-js shopify mysql",
     "e-commerce fullstack", 74, 18, (1,), "saved",
     "Ask whether hybrid is flexible. Mutual contact: Sam.", 3),
    ("Livewire Developer", "Lumen & Pine", "world", "remote", "freelance", "mid_level", None,
     "laravel livewire alpinejs tailwind", "fullstack", 100, 16, (2,), "saved", "", None),
    ("Senior Software Engineer (Laravel)", "Bluefern Health", [("Amsterdam, Netherlands", "NL")],
     "remote", "full_time", "senior", (85000, 100000, "EUR"),
     "laravel inertia-js react postgresql pest", "healthtech fullstack testing", 150, 14,
     (1, 3), "applied", "Sent CV and a link to the portfolio.", -1),
    ("Platform Engineer", "Northgate Analytics", [("London, United Kingdom", "GB")], "remote",
     "full_time", "senior", (90000, 110000, "GBP"), "laravel docker kubernetes terraform",
     "devops ci-cd", 170, 12, (1,), "applied", "", 5),
    ("Laravel Tech Lead", "Juniper Cloud", "world", "remote", "full_time", "staff",
     (130000, 150000, "USD"), "laravel livewire filament redis amazon-web-services",
     "saas backend api", 230, 11, (1, 2), "interview",
     "Second round: system design, 60 minutes.", 0),
    ("Product Engineer", "Sparrow & Co", [("Porto, Portugal", "PT")], "remote", "full_time",
     "senior", (75000, 90000, "EUR"), "laravel vue-js tailwind", "saas fullstack", 330, 8,
     (3,), "offer", "Offer received. Answer by next week.", None),
    ("Web Developer", "Cobalt Agency", [("Madrid, Spain", "ES")], "hybrid", "full_time",
     "mid_level", None, "php laravel bootstrap", "fullstack", 400, 6,
     (3,), "rejected", "Needs Spanish at a native level.", None),
]


def job_row(n, spec):
    (title, company, where, workplace, employment, seniority, pay, skills, intents, hours, left,
     profiles, status, notes, follow) = spec
    worldwide = where == "world"
    salary = None
    if pay:
        rate = {"USD": 1, "EUR": 1.15, "GBP": 1.3, "CAD": 0.72}[pay[2]]
        salary = {"min": pay[0], "max": pay[1], "currency": pay[2], "period": "year",
                  "annual_max_usd": round(pay[1] * rate)}
    listed = ts(hours=hours)
    url = f"https://example.com/jobs/{n}"
    job = {
        "id": f"demo-{n:02}", "title": title, "company": company, "origin": "direct",
        "source": "example.com", "posted_on": listed[:10], "first_public_at": listed,
        "expires_at": ts(days=-left), "application_url": f"{url}/apply", "details_url": url,
        "workplace": [workplace], "employment": [employment], "skills": ["laravel-php" if s == "laravel" else s for s in skills.split()],
        "intents": intents.split(), "seniority": seniority,
        "locations": [] if worldwide else [
            {"label": label, "country": code, "kind": "workplace"} for label, code in where],
        "remote_worldwide": worldwide, "salary": salary,
    }
    follow_up = None if follow is None else day(follow)
    return job, profiles, (
        job["id"], json.dumps(job), title, company, listed, job["expires_at"], 0, status, notes,
        follow_up, ts(hours=max(hours - 1, 0)), ts(hours=1), 0)


def filters(**changed):
    base = {"q": "", "workplace": [], "employment": [], "seniority": [], "skills": [],
            "intents": [], "country": "", "salary": None, "max_age_days": None}
    return json.dumps(base | changed)


PROFILES = [
    (1, "Remote senior Laravel",
     filters(workplace=["remote"], seniority=["senior", "staff"], skills=["laravel-php"]), 1, 60, 2),
    (2, "Livewire & Filament", filters(skills=["livewire"], max_age_days=30), 1, 0, 1),
    (3, "Europe, full-stack", filters(intents=["fullstack"], workplace=["remote", "hybrid"]),
     1, 50, 0),
]

SETTINGS = {
    # Polling stays off so the demo app never calls LaraJobs.
    "polling": False, "interval_minutes": 15, "reserve_calls": 6, "notifications": True,
    "rules": {
        "preferred_skills": ["laravel-php", "livewire", "vue-js", "tailwind", "filament"],
        "preferred_intents": ["saas", "ai-llm"],
        "preferred_countries": ["DE", "NL", "PT"],
        "preferred_seniority": ["senior", "staff"],
        "salary_floor_usd": 100000,
        "prefer_remote": True,
        "preferred_companies": ["Paperplane Studio"],
        "blocked_companies": ["Example Staffing"],
        "exclude_keywords": ["wordpress", "intern"],
        "blocked_countries": [],
        "max_eligible_countries": 20,
    },
}


def main(path):
    if not path.exists():
        sys.exit(f"{path} doesn't exist: start the demo app once so it creates it.")
    db = sqlite3.connect(path)
    with db:
        for table in ("status_history", "job_profiles", "jobs", "profiles", "api_calls", "meta"):
            db.execute(f"DELETE FROM {table}")
        db.executemany(
            "INSERT INTO meta (key, value) VALUES (?, ?)",
            [("signed_in", "1"), ("settings", json.dumps(SETTINGS))])
        db.executemany(
            "INSERT INTO profiles (id, name, filters, enabled, notify, notify_min_score,"
            " checkpoint, last_run_at, last_new) VALUES (?, ?, ?, ?, 1, ?, ?, ?, ?)",
            [(i, name, f, on, score, ts(minutes=12), ts(minutes=12), new)
             for i, name, f, on, score, new in PROFILES])
        for n, spec in enumerate(JOBS, 1):
            job, profiles, row = job_row(n, spec)
            db.execute(
                "INSERT INTO jobs (id, data, title, company, first_public_at, expires_at, score,"
                " status, notes, follow_up, seen_at, updated_at, hidden_by_rules)"
                f" VALUES ({', '.join('?' * len(row))})", row)
            db.executemany("INSERT INTO job_profiles VALUES (?, ?)",
                           [(job["id"], p) for p in profiles])
        db.executemany(
            "INSERT INTO status_history (job_id, status, at) VALUES (?, ?, ?)",
            [("demo-11", "saved", ts(days=14)), ("demo-11", "applied", ts(days=12)),
             ("demo-13", "applied", ts(days=8)), ("demo-13", "interview", ts(days=2))])
        db.executemany("INSERT INTO api_calls VALUES (?, 'search_jobs', 1)",
                       [(ts(minutes=m),) for m in (12, 12, 13, 27, 42, 42, 57)])
    db.close()
    print(f"{len(JOBS)} made-up jobs written. Open Settings and press Save to score them.")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(Path(sys.argv[1]))
