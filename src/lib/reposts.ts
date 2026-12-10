// Employers and job boards often list one role several times, usually once per location. The Jobs
// page shows postings with the same company and title as one entry. Nothing is merged in the
// database: each posting keeps its own status, notes and history.
import type { JobRow } from "./types.js";

export type Group = {
  key: string;
  /** The posting on show: the one you've acted on, otherwise the first in the list's order. */
  lead: JobRow;
  others: JobRow[];
};

const fold = (text: string) => text.normalize("NFKC").trim().replace(/\s+/g, " ").toLowerCase();
const actedOn = (row: JobRow) => row.status !== "new" && row.status !== "seen" && row.status !== "hidden";

/** Groups the rows, each group placed where its first posting was. */
export function groupReposts(rows: JobRow[]): Group[] {
  const groups = new Map<string, JobRow[]>();
  for (const row of rows) {
    const company = fold(row.job.company);
    const title = fold(row.job.title);
    // Without both names there's no telling that two postings are the same role.
    const key = company && title ? JSON.stringify([company, title]) : row.job.id;
    const members = groups.get(key);
    if (members) members.push(row);
    else groups.set(key, [row]);
  }
  return [...groups].map(([key, members]) => {
    const lead = members.find(actedOn) ?? members[0];
    return { key, lead, others: members.filter((m) => m !== lead) };
  });
}
