<script lang="ts">
  import "../app.css";
  import { onMount } from "svelte";
  import { afterNavigate, goto } from "$app/navigation";
  import { resolve } from "$app/paths";
  import { listen } from "@tauri-apps/api/event";
  import InfoIcon from "@lucide/svelte/icons/info";
  import AppSidebar from "#lib/components/app-sidebar.svelte";
  import { initAppearance } from "#lib/appearance.svelte.js";
  import { app, startStatusUpdates } from "#lib/app.svelte.js";

  let { children } = $props();

  // The pages scroll inside <main>, not the window, so SvelteKit can't reset the position itself.
  let main: HTMLElement;
  afterNavigate(() => main.scrollTo(0, 0));

  onMount(() => {
    const stopAppearance = initAppearance();
    const stopStatus = startStatusUpdates();
    // The macOS menu's "Settings…" item (⌘,).
    const unlistenSettings = listen("open-settings", () => void goto(resolve("/settings")));
    return () => {
      stopAppearance();
      stopStatus();
      void unlistenSettings.then((stop) => stop());
    };
  });

  const status = $derived(app.status);
  const problem = $derived(app.lastCycle?.error ?? null);
</script>

<div class="flex h-screen overflow-hidden">
  <AppSidebar />
  <main bind:this={main} class="min-w-0 flex-1 overflow-y-auto">
    <div class="mx-auto max-w-5xl px-8 py-7">
      {#if app.error}
        <div class="bg-destructive/10 text-destructive mb-5 flex items-start gap-2 rounded-lg border px-3 py-2 text-sm">
          <InfoIcon class="mt-0.5 size-4 shrink-0" />
          {app.error}
        </div>
      {:else if status && !status.connected}
        <div class="bg-muted mb-5 flex items-start gap-2 rounded-lg border px-3 py-2 text-sm">
          <InfoIcon class="mt-0.5 size-4 shrink-0" />
          <span>
            You're not connected to LaraJobs yet.
            <a href={resolve("/settings")} class="font-medium underline underline-offset-4">Connect your account</a>
            to start watching for jobs.
          </span>
        </div>
      {:else if problem}
        <div class="bg-muted mb-5 flex items-start gap-2 rounded-lg border px-3 py-2 text-sm">
          <InfoIcon class="mt-0.5 size-4 shrink-0" />
          <span>The last check didn't finish: {problem}</span>
        </div>
      {/if}
      {@render children()}
    </div>
  </main>
</div>
