<script lang="ts">
  import { onMount } from "svelte";
  import { getVersion } from "@tauri-apps/api/app";
  import { disable, enable, isEnabled } from "@tauri-apps/plugin-autostart";
  import CircleCheckIcon from "@lucide/svelte/icons/circle-check";
  import ChipPicker from "#lib/components/chip-picker.svelte";
  import PageHeader from "#lib/components/page-header.svelte";
  import { Button } from "#lib/components/ui/button/index.js";
  import { Input } from "#lib/components/ui/input/index.js";
  import { NativeSelect, NativeSelectOption } from "#lib/components/ui/native-select/index.js";
  import { Textarea } from "#lib/components/ui/textarea/index.js";
  import { errorMessage } from "#lib/api/call.js";
  import { connect, disconnect, getSettings, openLink, saveSettings } from "#lib/api/index.js";
  import { appearance, setAppearance, type Appearance } from "#lib/appearance.svelte.js";
  import { app, refreshStatus } from "#lib/app.svelte.js";
  import { timeUntil } from "#lib/format.js";
  import type { Settings } from "#lib/types.js";
  import { INTENTS, SALARY_STEPS, SENIORITY, SKILLS } from "#lib/vocab.js";

  let settings = $state<Settings | null>(null);
  // The lists that are typed one per line are edited as text and split on save.
  let blockedCompanies = $state("");
  let excludeKeywords = $state("");
  let preferredCompanies = $state("");
  let blockedCountries = $state("");
  let preferredCountries = $state("");

  let error = $state<string | null>(null);
  let saving = $state(false);
  let savedAt = $state(0);
  let connecting = $state(false);
  let connectError = $state<string | null>(null);
  let version = $state("");
  // The system's login list is the record of this, so it's asked rather than saved with the settings.
  let startAtLogin = $state<boolean | null>(null);
  let startError = $state<string | null>(null);

  async function setStartAtLogin(event: Event) {
    const box = event.currentTarget as HTMLInputElement;
    try {
      await (box.checked ? enable() : disable());
      startError = null;
    } catch (e) {
      startError = errorMessage(e);
    }
    try {
      startAtLogin = await isEnabled();
      box.checked = startAtLogin;
    } catch (e) {
      startError = errorMessage(e);
    }
  }

  const lines = (text: string) => text.split(/\r?\n/).map((l) => l.trim()).filter((l) => l !== "");
  const codes = (text: string) =>
    text
      .split(/[\s,;]+/)
      .map((c) => c.trim().toUpperCase())
      .filter((c) => c !== "");

  onMount(async () => {
    void getVersion().then((v) => (version = v)).catch(() => {});
    void isEnabled()
      .then((on) => (startAtLogin = on))
      .catch((e) => (startError = errorMessage(e)));
    try {
      const loaded = await getSettings();
      blockedCompanies = loaded.rules.blocked_companies.join("\n");
      excludeKeywords = loaded.rules.exclude_keywords.join("\n");
      preferredCompanies = loaded.rules.preferred_companies.join("\n");
      blockedCountries = loaded.rules.blocked_countries.join(", ");
      preferredCountries = loaded.rules.preferred_countries.join(", ");
      settings = loaded;
    } catch (e) {
      error = errorMessage(e);
    }
  });

  async function save() {
    if (!settings) return;
    saving = true;
    try {
      const next: Settings = $state.snapshot(settings);
      next.rules.blocked_companies = lines(blockedCompanies);
      next.rules.exclude_keywords = lines(excludeKeywords);
      next.rules.preferred_companies = lines(preferredCompanies);
      next.rules.blocked_countries = codes(blockedCountries);
      next.rules.preferred_countries = codes(preferredCountries);
      const stored = await saveSettings(next);
      settings = stored;
      blockedCompanies = stored.rules.blocked_companies.join("\n");
      excludeKeywords = stored.rules.exclude_keywords.join("\n");
      preferredCompanies = stored.rules.preferred_companies.join("\n");
      blockedCountries = stored.rules.blocked_countries.join(", ");
      preferredCountries = stored.rules.preferred_countries.join(", ");
      error = null;
      savedAt = Date.now();
      await refreshStatus();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      saving = false;
    }
  }

  async function signIn() {
    connecting = true;
    connectError = null;
    try {
      await connect();
    } catch (e) {
      connectError = errorMessage(e);
    } finally {
      connecting = false;
      await refreshStatus();
    }
  }

  async function signOut() {
    await disconnect();
    await refreshStatus();
  }

  const card = "bg-card rounded-xl border p-5";
</script>

<PageHeader title="Settings" />

<div class="flex flex-col gap-6">
  <section class={card}>
    <h2 class="font-medium">LaraJobs account</h2>
    {#if app.status?.connected}
      <p class="text-muted-foreground mt-1 flex items-center gap-1.5 text-sm">
        <CircleCheckIcon class="size-4" /> Connected. The access token is kept in your computer's keychain.
      </p>
      {#if app.status.paused_until}
        <p class="text-muted-foreground mt-1 text-sm">
          LaraJobs asked the app to slow down; it resumes {timeUntil(app.status.paused_until)}.
        </p>
      {/if}
      <div class="mt-3"><Button variant="outline" onclick={signOut}>Disconnect</Button></div>
    {:else}
      <p class="text-muted-foreground mt-1 text-sm">
        Sign in with your free LaraJobs account (a verified email). Your browser opens to approve access; this app only reads open jobs.
      </p>
      <p class="text-muted-foreground mt-1 text-sm">
        LJ Client is unofficial, and LaraJobs access is for your personal, non-commercial job search only.
      </p>
      <div class="mt-3 flex items-center gap-3">
        <Button onclick={signIn} disabled={connecting}>{connecting ? "Waiting for your browser…" : "Connect to LaraJobs"}</Button>
        {#if connecting}<span class="text-muted-foreground text-sm">Approve access in the browser tab that opened. This waits up to 5 minutes.</span>{/if}
      </div>
      {#if connectError}<p class="text-destructive mt-2 text-sm">{connectError}</p>{/if}
    {/if}
  </section>

  {#if settings}
    <section class={card}>
      <h2 class="font-medium">Checking for jobs</h2>
      <p class="text-muted-foreground mt-1 text-sm">
        LaraJobs allows 30 calls an hour per account, shared by every app and tool you've connected, Claude included. Each check of a profile is one call, or a few when many jobs are new.
      </p>
      <div class="mt-4 flex flex-col gap-4 text-sm">
        <label class="flex items-center gap-2">
          <input type="checkbox" bind:checked={settings.polling} class="accent-primary size-4" />
          Check on a timer while the app runs (closing the window keeps it running in the tray)
        </label>
        <div class="flex flex-wrap items-center gap-x-6 gap-y-3">
          <label class="flex items-center gap-2">
            Every
            <NativeSelect bind:value={settings.interval_minutes}>
              {#each [15, 30, 60, 120, 240] as minutes (minutes)}
                <NativeSelectOption value={minutes}>{minutes < 60 ? `${minutes} minutes` : `${minutes / 60} ${minutes === 60 ? "hour" : "hours"}`}</NativeSelectOption>
              {/each}
            </NativeSelect>
          </label>
          <label class="flex items-center gap-2">
            Leave
            <NativeSelect bind:value={settings.reserve_calls}>
              {#each [0, 3, 6, 10, 15] as n (n)}
                <NativeSelectOption value={n}>{n}</NativeSelectOption>
              {/each}
            </NativeSelect>
            calls an hour for other tools
          </label>
        </div>
        <label class="flex items-center gap-2">
          <input type="checkbox" bind:checked={settings.notifications} class="accent-primary size-4" />
          Show a desktop notification for new matches
        </label>
      </div>
    </section>

    <section class={card}>
      <h2 class="font-medium">Your rules</h2>
      <p class="text-muted-foreground mt-1 text-sm">
        These work on top of each profile's search. Blocked jobs are hidden; preferences raise a job's score (0 to 100), which sorts the list and decides which new jobs notify you. Scores use only what LaraJobs sends (no job descriptions).
      </p>

      <div class="mt-5 flex flex-col gap-5">
        <div class="flex flex-col gap-1.5">
          <span class="text-sm font-medium">Preferred skills <span class="text-muted-foreground font-normal">(up to 40 points)</span></span>
          <ChipPicker options={SKILLS} bind:selected={settings.rules.preferred_skills} searchable placeholder="Search skills…" />
        </div>
        <div class="flex flex-col gap-1.5">
          <span class="text-sm font-medium">Preferred focus <span class="text-muted-foreground font-normal">(up to 15)</span></span>
          <ChipPicker options={INTENTS} bind:selected={settings.rules.preferred_intents} />
        </div>
        <div class="flex flex-col gap-1.5">
          <label for="s-pref-countries" class="text-sm font-medium">Preferred countries <span class="text-muted-foreground font-normal">(up to 30)</span></label>
          <Input id="s-pref-countries" bind:value={preferredCountries} placeholder="Country codes, like DE, NL" />
          <p class="text-muted-foreground text-xs">Jobs located in any of these score higher. Worldwide remote jobs count as a match.</p>
        </div>
        <div class="flex flex-col gap-1.5">
          <span class="text-sm font-medium">Preferred seniority <span class="text-muted-foreground font-normal">(10)</span></span>
          <ChipPicker options={SENIORITY} bind:selected={settings.rules.preferred_seniority} />
        </div>
        <div class="flex flex-wrap items-center gap-x-6 gap-y-3 text-sm">
          <label class="flex items-center gap-2">
            Pay at least <span class="text-muted-foreground">(15)</span>
            <NativeSelect bind:value={settings.rules.salary_floor_usd}>
              <NativeSelectOption value={null}>No preference</NativeSelectOption>
              {#each SALARY_STEPS as step (step)}
                <NativeSelectOption value={step}>${step / 1000}k a year</NativeSelectOption>
              {/each}
            </NativeSelect>
          </label>
          <label class="flex items-center gap-2">
            <input type="checkbox" bind:checked={settings.rules.prefer_remote} class="accent-primary size-4" />
            Prefer remote <span class="text-muted-foreground">(10)</span>
          </label>
        </div>

        <div class="grid gap-4 sm:grid-cols-2">
          <div class="flex flex-col gap-1.5">
            <label for="s-pref-co" class="text-sm font-medium">Companies you like <span class="text-muted-foreground font-normal">(10, one per line)</span></label>
            <Textarea id="s-pref-co" bind:value={preferredCompanies} placeholder="Spatie&#10;Laravel" />
          </div>
          <div class="flex flex-col gap-1.5">
            <label for="s-block-co" class="text-sm font-medium">Hide these companies <span class="text-muted-foreground font-normal">(one per line)</span></label>
            <Textarea id="s-block-co" bind:value={blockedCompanies} placeholder="Name or part of a name" />
          </div>
          <div class="flex flex-col gap-1.5">
            <label for="s-keywords" class="text-sm font-medium">Hide titles containing <span class="text-muted-foreground font-normal">(one per line)</span></label>
            <Textarea id="s-keywords" bind:value={excludeKeywords} placeholder="wordpress&#10;intern" />
          </div>
          <div class="flex flex-col gap-1.5">
            <label for="s-countries" class="text-sm font-medium">Hide jobs only in these countries</label>
            <Input id="s-countries" bind:value={blockedCountries} placeholder="Country codes, like US, IN" />
            <p class="text-muted-foreground text-xs">Worldwide remote jobs are never hidden this way.</p>
          </div>
          <div class="flex flex-col gap-1.5">
            <label for="s-max-eligible" class="text-sm font-medium">Hide jobs open to more than N countries</label>
            <Input id="s-max-eligible" type="number" min="1" bind:value={settings.rules.max_eligible_countries} placeholder="Leave empty to keep them" />
            <p class="text-muted-foreground text-xs">For postings that list dozens of eligible remote countries wherever the office is. Worldwide remote jobs list none and are never hidden.</p>
          </div>
        </div>
      </div>
    </section>

    <div class="flex items-center gap-3">
      <Button onclick={save} disabled={saving}>{saving ? "Saving…" : "Save settings"}</Button>
      {#if savedAt > 0 && !saving && !error}<span class="text-muted-foreground text-sm">Saved. Your jobs were scored again.</span>{/if}
      {#if error}<span class="text-destructive text-sm">{error}</span>{/if}
    </div>
  {:else if error}
    <p class="text-destructive text-sm">{error}</p>
  {/if}

  <section class={card}>
    <h2 class="font-medium">Startup</h2>
    <label class="mt-3 flex items-center gap-2 text-sm">
      <input
        type="checkbox"
        checked={startAtLogin ?? false}
        disabled={startAtLogin === null}
        onchange={setStartAtLogin}
        class="accent-primary size-4"
      />
      Start LJ Client in the tray when I sign in to my computer
    </label>
    {#if startError}<p class="text-destructive mt-2 text-sm">{startError}</p>{/if}
  </section>

  <section class={card}>
    <h2 class="font-medium">Appearance</h2>
    <div class="mt-3">
      <NativeSelect
        value={appearance.choice}
        onchange={(e) => setAppearance(e.currentTarget.value as Appearance)}
        aria-label="Appearance"
      >
        <NativeSelectOption value="system">Match my computer</NativeSelectOption>
        <NativeSelectOption value="light">Light</NativeSelectOption>
        <NativeSelectOption value="dark">Dark</NativeSelectOption>
      </NativeSelect>
    </div>
  </section>

  <section class={card}>
    <h2 class="font-medium">About</h2>
    <p class="mt-1 text-sm">LJ Client {version}: desktop client for LaraJobs.</p>
    <p class="text-muted-foreground mt-2 text-sm">
      Unofficial. Not affiliated with, endorsed by or sanctioned by LaraJobs. For your own personal,
      non-commercial job search only, as
      <button type="button" class="underline underline-offset-4" onclick={() => openLink("https://larajobs.com/terms-of-service")}>LaraJobs' terms</button>
      require.
    </p>
  </section>
</div>
