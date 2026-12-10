// The shapes the Rust side sends and receives (src-tauri/src/model.rs). All text in a Job comes
// from third parties and is only ever shown as plain text.

export type Salary = {
  min: number | null;
  max: number | null;
  currency: string | null;
  period: string | null;
  annual_max_usd: number | null;
};

export type Location = {
  label: string | null;
  country: string | null;
  kind: string | null;
};

export type Job = {
  id: string;
  title: string;
  company: string;
  origin: string | null;
  source: string | null;
  posted_on: string | null;
  first_public_at: string | null;
  expires_at: string | null;
  application_url: string;
  details_url: string | null;
  workplace: string[];
  employment: string[];
  skills: string[];
  intents: string[];
  seniority: string | null;
  locations: Location[];
  remote_worldwide: boolean;
  salary: Salary | null;
};

export type JobStatus = "new" | "seen" | "saved" | "applied" | "interview" | "offer" | "rejected" | "hidden";

export type ScorePart = {
  rule: "skills" | "focus" | "country" | "seniority" | "pay" | "remote" | "company" | "fresh";
  points: number;
  matched: string[];
};

export type JobRow = {
  job: Job;
  score: number;
  score_parts: ScorePart[];
  status: JobStatus;
  /** Every status you gave the job, oldest first. */
  history: { status: JobStatus; at: string }[];
  notes: string;
  follow_up: string | null;
  seen_at: string;
  profile_ids: number[];
};

export type JobQuery = {
  profile_id?: number | null;
  /** One status, "active" (default), "tracked" (the pipeline) or "all". */
  status?: JobStatus | "active" | "tracked" | "all";
  search?: string | null;
  min_score?: number | null;
  sort?: "score" | "newest";
  limit?: number;
};

export type JobUpdate = {
  status?: JobStatus;
  notes?: string;
  /** YYYY-MM-DD; an empty string clears it. */
  follow_up?: string;
};

export type Filters = {
  q: string;
  workplace: string[];
  employment: string[];
  seniority: string[];
  skills: string[];
  intents: string[];
  country: string;
  salary: number | null;
  max_age_days: number | null;
};

export type Profile = {
  id: number;
  name: string;
  filters: Filters;
  enabled: boolean;
  notify: boolean;
  notify_min_score: number;
  checkpoint: string | null;
  last_run_at: string | null;
  last_error: string | null;
  last_new: number;
};

export type ProfileInput = {
  id: number | null;
  name: string;
  filters: Filters;
  enabled: boolean;
  notify: boolean;
  notify_min_score: number;
};

export type Rules = {
  blocked_companies: string[];
  blocked_countries: string[];
  preferred_countries: string[];
  exclude_keywords: string[];
  preferred_skills: string[];
  preferred_intents: string[];
  preferred_companies: string[];
  preferred_seniority: string[];
  salary_floor_usd: number | null;
  prefer_remote: boolean;
  max_eligible_countries: number | null;
};

export type Settings = {
  polling: boolean;
  interval_minutes: number;
  reserve_calls: number;
  notifications: boolean;
  rules: Rules;
};

export type Status = {
  connected: boolean;
  running: boolean;
  calls_last_hour: number;
  call_limit: number;
  paused_until: string | null;
  next_poll_at: string | null;
  job_count: number;
  new_count: number;
};

export type CycleSummary = {
  profiles_run: number;
  new_jobs: number;
  calls: number;
  deferred: number;
  error: string | null;
  notices: { title: string; body: string }[];
};

export function emptyFilters(): Filters {
  return {
    q: "",
    workplace: [],
    employment: [],
    seniority: [],
    skills: [],
    intents: [],
    country: "",
    salary: null,
    max_age_days: null,
  };
}
