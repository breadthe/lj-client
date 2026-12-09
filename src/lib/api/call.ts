import { invoke, type InvokeArgs } from "@tauri-apps/api/core";

/** Calls a Rust command. Rejects with the user-facing error message (a string). */
export async function call<T>(cmd: string, args?: InvokeArgs): Promise<T> {
  return invoke<T>(cmd, args);
}

/** Turns a rejected command into a message for the UI. */
export function errorMessage(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return "Something went wrong.";
}
