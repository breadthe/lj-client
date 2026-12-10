import { openUrl } from "@tauri-apps/plugin-opener";
import { safeUrl } from "../format.js";
import type {
  JobQuery,
  JobRow,
  JobUpdate,
  Profile,
  ProfileInput,
  Settings,
  Status,
} from "../types.js";
import { call } from "./call.js";

export const getStatus = () => call<Status>("get_status");
export const connect = () => call<void>("connect");
export const disconnect = () => call<void>("disconnect");
export const pollNow = (profileId: number | null = null) => call<void>("poll_now", { profileId });

export const listProfiles = () => call<Profile[]>("list_profiles");
export const saveProfile = (input: ProfileInput) => call<Profile>("save_profile", { input });
export const deleteProfile = (id: number) => call<void>("delete_profile", { id });

export const listJobs = (query: JobQuery) => call<JobRow[]>("list_jobs", { query });
export const updateJob = (id: string, update: JobUpdate) => call<JobRow>("update_job", { id, update });

/** Marks new jobs as seen, or takes that back. Resolves to the ones that changed. */
export const setSeen = (ids: string[], seen: boolean) => call<string[]>("set_seen", { ids, seen });

export const getSettings = () => call<Settings>("get_settings");
export const saveSettings = (settings: Settings) => call<Settings>("save_settings", { settings });

/** Opens a job's link in the default browser. Only http(s) links, nothing else. */
export async function openLink(url: string | null | undefined): Promise<void> {
  const safe = safeUrl(url);
  if (safe) await openUrl(safe);
}
