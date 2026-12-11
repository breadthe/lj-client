// The app-wide status (connection, quota, what the poller is doing), kept fresh by a timer and by
// the poller's own "poll-started" and "poll-finished" events. Pages reload their data when `app.cycles` changes.
import { listen } from "@tauri-apps/api/event";
import { getStatus } from "./api/index.js";
import { errorMessage } from "./api/call.js";
import type { CycleSummary, Status } from "./types.js";

export const app = $state<{
  status: Status | null;
  // The last poll that finished, for the banner at the top.
  lastCycle: CycleSummary | null;
  // Counts finished polls. A page that shows jobs reloads when it changes.
  cycles: number;
  error: string | null;
}>({ status: null, lastCycle: null, cycles: 0, error: null });

export async function refreshStatus(): Promise<void> {
  try {
    app.status = await getStatus();
    app.error = null;
  } catch (e) {
    app.error = errorMessage(e);
  }
}

/** Starts keeping the status fresh. Returns the cleanup. */
export function startStatusUpdates(): () => void {
  void refreshStatus();
  const timer = setInterval(refreshStatus, 15_000);
  const unlistenStarted = listen("poll-started", () => void refreshStatus());
  const unlisten = listen<CycleSummary>("poll-finished", (event) => {
    app.lastCycle = event.payload;
    app.cycles += 1;
    void refreshStatus();
  });
  return () => {
    clearInterval(timer);
    void unlistenStarted.then((stop) => stop());
    void unlisten.then((stop) => stop());
  };
}
