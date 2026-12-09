// Light, dark or follow the computer. Kept in the window's own storage. `app.html` applies the
// saved choice before the first paint, so the window never flashes the wrong colors; this file
// does the rest.
import { isTauri } from "@tauri-apps/api/core";

export type Appearance = "light" | "dark" | "system";

const KEY = "appearance";

function saved(): Appearance {
  try {
    const value = localStorage.getItem(KEY);
    return value === "light" || value === "dark" ? value : "system";
  } catch {
    return "system";
  }
}

export const appearance = $state<{ choice: Appearance }>({ choice: "system" });

const query = () => window.matchMedia("(prefers-color-scheme: dark)");

/** Puts the `dark` class on the page (the colors in app.css hang on it) to match the choice. */
function apply() {
  const dark = appearance.choice === "dark" || (appearance.choice === "system" && query().matches);
  document.documentElement.classList.toggle("dark", dark);
}

/** Makes the title bar and scroll bars match too (desktop app only). Not worth failing over. */
async function matchWindow() {
  if (!isTauri()) return;
  try {
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    await getCurrentWindow().setTheme(appearance.choice === "system" ? null : appearance.choice);
  } catch {
    // The page is the right color either way.
  }
}

/** Reads the saved choice and follows the computer's setting while it is "system". Returns the cleanup. */
export function initAppearance(): () => void {
  appearance.choice = saved();
  apply();
  if (appearance.choice !== "system") void matchWindow();
  const q = query();
  q.addEventListener("change", apply);
  return () => q.removeEventListener("change", apply);
}

export function setAppearance(choice: Appearance) {
  appearance.choice = choice;
  try {
    localStorage.setItem(KEY, choice);
  } catch {
    // The choice lasts until the app closes.
  }
  apply();
  void matchWindow();
}
