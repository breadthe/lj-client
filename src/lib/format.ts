import type { Job } from "./types.js";

/** "3 minutes ago", "2 days ago". */
export function timeAgo(iso: string | null | undefined, now: Date = new Date()): string {
  if (!iso) return "";
  const then = new Date(iso);
  if (Number.isNaN(then.getTime())) return "";
  const seconds = Math.round((now.getTime() - then.getTime()) / 1000);
  if (seconds < 45) return "just now";
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return `${minutes} min ago`;
  const hours = Math.round(minutes / 60);
  if (hours < 24) return `${hours} h ago`;
  const days = Math.round(hours / 24);
  return days === 1 ? "yesterday" : `${days} days ago`;
}

/** "in 12 min", "in 2 h". */
export function timeUntil(iso: string | null | undefined, now: Date = new Date()): string {
  if (!iso) return "";
  const then = new Date(iso);
  if (Number.isNaN(then.getTime())) return "";
  const minutes = Math.round((then.getTime() - now.getTime()) / 60_000);
  if (minutes <= 0) return "any moment";
  if (minutes < 60) return `in ${minutes} min`;
  return `in ${Math.round(minutes / 60)} h`;
}

/** Whole days from now until `iso` (negative when past). */
export function daysUntil(iso: string | null | undefined, now: Date = new Date()): number | null {
  if (!iso) return null;
  const then = new Date(iso);
  if (Number.isNaN(then.getTime())) return null;
  return Math.ceil((then.getTime() - now.getTime()) / 86_400_000);
}

/** Today as YYYY-MM-DD in local time. */
export function today(now: Date = new Date()): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
}

const thousands = (n: number) => (n >= 1000 ? `${Math.round(n / 100) / 10}k`.replace(".0k", "k") : String(n));

/** The pay as the posting states it, or a USD figure when that's all LaraJobs has; null when unknown. */
export function salaryText(job: Job): string | null {
  const s = job.salary;
  if (!s) return null;
  const currency = s.currency ?? "";
  const period = s.period ? ` / ${s.period}` : "";
  if (s.min != null && s.max != null && s.min !== s.max) return `${currency} ${thousands(s.min)}–${thousands(s.max)}${period}`.trim();
  const one = s.max ?? s.min;
  if (one != null) return `${currency} ${thousands(one)}${period}`.trim();
  if (s.annual_max_usd != null) return `up to $${thousands(s.annual_max_usd)} / year`;
  return null;
}

export function locationText(job: Job): string {
  if (job.remote_worldwide) return "Worldwide";
  const labels = job.locations.map((l) => l.label).filter((l): l is string => !!l);
  if (labels.length === 0) return "";
  return labels.length > 2 ? `${labels.slice(0, 2).join(" · ")} +${labels.length - 2}` : labels.join(" · ");
}

/** Only http(s) links are ever opened from job data. */
export function safeUrl(url: string | null | undefined): string | null {
  if (!url) return null;
  try {
    const parsed = new URL(url);
    return parsed.protocol === "https:" || parsed.protocol === "http:" ? parsed.toString() : null;
  } catch {
    return null;
  }
}
