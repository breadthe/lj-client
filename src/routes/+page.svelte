<script lang="ts">
  import { onMount, tick } from "svelte";
  import { SvelteSet } from "svelte/reactivity";
  import ChevronDownIcon from "@lucide/svelte/icons/chevron-down";
  import ChevronUpIcon from "@lucide/svelte/icons/chevron-up";
  import BriefcaseIcon from "@lucide/svelte/icons/briefcase";
  import SearchIcon from "@lucide/svelte/icons/search";
  import { resolve } from "$app/paths";
  import EmptyState from "#lib/components/empty-state.svelte";
  import JobCard from "#lib/components/job-card.svelte";
  import PageHeader from "#lib/components/page-header.svelte";
  import { Button } from "#lib/components/ui/button/index.js";
  import { Input } from "#lib/components/ui/input/index.js";
  import { NativeSelect, NativeSelectOption } from "#lib/components/ui/native-select/index.js";
  import { errorMessage } from "#lib/api/call.js";
  import { getSettings, listJobs, listProfiles, openLink, saveSettings, setSeen, updateJob } from "#lib/api/index.js";
  import { app, refreshStatus } from "#lib/app.svelte.js";
  import { groupReposts } from "#lib/reposts.js";
  import type { JobQuery, JobRow, Profile } from "#lib/types.js";

  let profiles = $state<Profile[]>([]);
  let rows = $state<JobRow[]>([]);
  let loaded = $state(false);
  let error = $state<string | null>(null);

  let profileId = $state("all");
  let status = $state<NonNullable<JobQuery["status"]>>("active");
  let sort = $state<NonNullable<JobQuery["sort"]>>("score");
  let searchInput = $state("");
  let search = $state("");

  let timer: ReturnType<typeof setTimeout> | undefined;
  function typed() {
    clearTimeout(timer);
    timer = setTimeout(() => (search = searchInput), 200);
  }

  async function load(query: JobQuery) {
    try {
      rows = await listJobs(query);
      error = null;
    } catch (e) {
      error = errorMessage(e);
    } finally {
      loaded = true;
    }
  }

  onMount(async () => {
    try {
      profiles = await listProfiles();
    } catch (e) {
      error = errorMessage(e);
    }
  });

  const query = $derived<JobQuery>({
    profile_id: profileId === "all" ? null : Number(profileId),
    status,
    sort,
    search: search.trim() || null,
  });

  // Reloads when a filter changes, and when a poll has finished.
  $effect(() => {
    void app.cycles;
    void load(query);
  });

  // A poll can add profiles' results; keep the profile list (and its last-run info) fresh too.
  $effect(() => {
    void app.cycles;
    void listProfiles().then((p) => (profiles = p)).catch(() => {});
  });

  let selectedId = $state<string | null>(null);
  let undo = $state<{ message: string; run: () => Promise<unknown> } | null>(null);
  let actionError = $state<string | null>(null);
  let busy = false;

  const unseen = $derived(rows.filter((r) => r.status === "new").map((r) => r.job.id));

  const groups = $derived(groupReposts(rows));
  const expanded = new SvelteSet<string>();
  // The cards on the page, top to bottom: what j and k move through.
  const shown = $derived(groups.flatMap((g) => (expanded.has(g.key) ? [g.lead, ...g.others] : [g.lead])));

  function toggle(key: string) {
    if (!expanded.delete(key)) expanded.add(key);
  }

  /** Hiding the posting on show hides its untouched reposts too; one under it goes alone. */
  function hideTargets(row: JobRow): JobRow[] {
    const group = groups.find((g) => g.lead.job.id === row.job.id);
    const reposts = group?.others.filter((r) => r.status === "new" || r.status === "seen") ?? [];
    return [row, ...reposts];
  }

  function select(id: string) {
    selectedId = id;
    void tick().then(() => {
      const card = document.querySelector<HTMLElement>(`[data-job="${CSS.escape(id)}"]`);
      card?.focus({ preventScroll: true });
      card?.scrollIntoView({ block: "nearest" });
    });
  }

  // After a change (a new status, say) the job may no longer belong in this list. If it was the
  // selected one, the selection moves to what took its place.
  async function changed() {
    const at = shown.findIndex((r) => r.job.id === selectedId);
    await load(query);
    if (at >= 0 && shown.length > 0 && !shown.some((r) => r.job.id === selectedId)) {
      select(shown[Math.min(at, shown.length - 1)].job.id);
    }
    void refreshStatus();
  }

  /** Runs one change at a time, so a second keypress can't act on a list that's about to reload. */
  async function act(change: () => Promise<unknown>) {
    if (busy) return;
    busy = true;
    try {
      await change();
      actionError = null;
    } catch (e) {
      actionError = errorMessage(e);
    }
    await changed();
    busy = false;
  }

  const triageable = (row: JobRow) => row.status === "new" || row.status === "seen" || row.status === "saved";

  const actions = {
    toggleSave: (row: JobRow) =>
      act(() => updateJob(row.job.id, { status: row.status === "saved" ? "seen" : "saved" })),
    hide: (row: JobRow) =>
      act(async () => {
        const targets = hideTargets(row);
        const title = row.job.title || "Untitled job";
        // Filled as they're hidden, so Undo covers what was done even if one fails.
        const hidden: JobRow[] = [];
        undo = {
          message: targets.length > 1 ? `Hid ${targets.length} postings of “${title}”.` : `Hid “${title}”.`,
          run: async () => {
            for (const r of hidden) await updateJob(r.job.id, { status: r.status });
          },
        };
        for (const target of targets) {
          await updateJob(target.job.id, { status: "hidden" });
          hidden.push(target);
        }
      }),
    hideCompany: (row: JobRow) =>
      act(async () => {
        const { company } = row.job;
        const settings = await getSettings();
        settings.rules.blocked_companies.push(company);
        await saveSettings(settings);
        undo = {
          message: `Hiding jobs from “${company}”. The list is in Settings.`,
          run: async () => {
            const current = await getSettings();
            current.rules.blocked_companies = current.rules.blocked_companies.filter(
              (c) => c.toLowerCase() !== company.trim().toLowerCase(),
            );
            await saveSettings(current);
          },
        };
      }),
  };

  function markAllSeen() {
    void act(async () => {
      const marked = await setSeen(unseen, true);
      undo = {
        message: `Marked ${marked.length} ${marked.length === 1 ? "job" : "jobs"} as seen.`,
        run: () => setSeen(marked, false),
      };
    });
  }

  function runUndo() {
    const last = undo;
    if (!last) return;
    void act(async () => {
      await last.run();
      undo = null;
    });
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.defaultPrevented || event.ctrlKey || event.metaKey || event.altKey) return;
    // Typing in a field, or picking from a menu, is never a shortcut.
    if (event.target instanceof Element && event.target.closest("input, textarea, select, [contenteditable]")) return;

    const at = shown.findIndex((r) => r.job.id === selectedId);
    const row = shown[at];
    if (event.key === "j" || event.key === "k") {
      if (shown.length === 0) return;
      const next = at < 0 ? 0 : at + (event.key === "j" ? 1 : -1);
      select(shown[Math.max(0, Math.min(next, shown.length - 1))].job.id);
    } else if (!row || event.repeat) {
      return;
    } else if (event.key === "o") {
      void openLink(row.job.details_url ?? row.job.application_url);
    } else if (event.key === "s" && triageable(row)) {
      void actions.toggleSave(row);
    } else if (event.key === "h" && triageable(row)) {
      void actions.hide(row);
    } else {
      return;
    }
    event.preventDefault();
  }
</script>

<svelte:window {onkeydown} />

<PageHeader
  title="Jobs"
  description="New postings from your search profiles, best match first."
/>

<div class="mb-5 flex flex-wrap items-center gap-2">
  <div class="relative">
    <SearchIcon class="text-muted-foreground pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2" />
    <Input bind:value={searchInput} oninput={typed} placeholder="Search title or company" class="w-64 pl-8" />
  </div>
  <NativeSelect bind:value={profileId} aria-label="Search profile">
    <NativeSelectOption value="all">All profiles</NativeSelectOption>
    {#each profiles as p (p.id)}
      <NativeSelectOption value={String(p.id)}>{p.name}</NativeSelectOption>
    {/each}
  </NativeSelect>
  <NativeSelect bind:value={status} aria-label="Status">
    <NativeSelectOption value="active">Open (not hidden or rejected)</NativeSelectOption>
    <NativeSelectOption value="new">New only</NativeSelectOption>
    <NativeSelectOption value="seen">Seen</NativeSelectOption>
    <NativeSelectOption value="saved">Saved</NativeSelectOption>
    <NativeSelectOption value="applied">Applied</NativeSelectOption>
    <NativeSelectOption value="interview">Interview</NativeSelectOption>
    <NativeSelectOption value="offer">Offer</NativeSelectOption>
    <NativeSelectOption value="rejected">Rejected</NativeSelectOption>
    <NativeSelectOption value="hidden">Hidden</NativeSelectOption>
    <NativeSelectOption value="all">Everything</NativeSelectOption>
  </NativeSelect>
  <NativeSelect bind:value={sort} aria-label="Sort">
    <NativeSelectOption value="score">Best match</NativeSelectOption>
    <NativeSelectOption value="newest">Newest</NativeSelectOption>
  </NativeSelect>
  <span class="text-muted-foreground ml-auto text-sm">
    {rows.length} {rows.length === 1 ? "job" : "jobs"}
  </span>
</div>

{#if rows.length > 0}
  <div class="mb-3 flex flex-wrap items-center justify-between gap-2">
    <p class="text-muted-foreground text-xs">
      Keys: <kbd>j</kbd> / <kbd>k</kbd> move · <kbd>s</kbd> save · <kbd>h</kbd> hide · <kbd>o</kbd> open
    </p>
    {#if unseen.length > 0}
      <Button size="sm" variant="outline" onclick={markAllSeen}>Mark all as seen</Button>
    {/if}
  </div>
{/if}
{#if actionError}<p class="text-destructive mb-3 text-sm" role="alert">{actionError}</p>{/if}

{#if error}
  <p class="text-destructive text-sm">{error}</p>
{:else if !loaded}
  <!-- Loading takes a few milliseconds; render nothing to avoid a flash. -->
{:else if rows.length === 0}
  {#if profiles.length === 0}
    <EmptyState
      icon={BriefcaseIcon}
      title="Start with a search profile"
      description="A profile is a saved search, like “remote senior Laravel with AI”. The app checks LaraJobs for it every few minutes and keeps what's new here."
    >
      <Button href={resolve("/profiles")}>Create a profile</Button>
    </EmptyState>
  {:else}
    <EmptyState
      icon={BriefcaseIcon}
      title="Nothing here"
      description="No jobs match these filters yet. New postings show up after the next check, and the first check of a profile only records what's open now."
    />
  {/if}
{:else}
  <div class="flex flex-col gap-3">
    {#each groups as group (group.key)}
      {@const open = expanded.has(group.key)}
      {@const unseenOthers = group.others.filter((r) => r.status === "new").length}
      <div class="flex flex-col gap-2">
        {#key group.lead.job.id}
          <JobCard
            row={group.lead}
            {profiles}
            {actions}
            hideCount={hideTargets(group.lead).length}
            selected={group.lead.job.id === selectedId}
            onchange={changed}
          />
        {/key}
        {#if group.others.length > 0}
          <Button size="sm" variant="ghost" class="text-muted-foreground self-start" aria-expanded={open} onclick={() => toggle(group.key)}>
            {#if open}<ChevronUpIcon />{:else}<ChevronDownIcon />{/if}
            +{group.others.length} more {group.others.length === 1 ? "posting" : "postings"}{unseenOthers > 0
              ? ` · ${unseenOthers} new`
              : ""}
          </Button>
          {#if open}
            <div class="ml-4 flex flex-col gap-2 border-l-2 pl-3">
              {#each group.others as row (row.job.id)}
                <JobCard {row} {profiles} {actions} compact selected={row.job.id === selectedId} onchange={changed} />
              {/each}
            </div>
          {/if}
        {/if}
      </div>
    {/each}
  </div>
{/if}

<!-- Always in the page, so screen readers announce what appears in it. -->
<div role="status" class="pointer-events-none fixed inset-x-0 bottom-4 flex justify-center px-4">
  {#if undo}
    <div class="bg-popover text-popover-foreground pointer-events-auto flex items-center gap-3 rounded-lg border px-4 py-2 text-sm shadow-lg">
      <span>{undo.message}</span>
      <Button size="sm" variant="outline" onclick={runUndo}>Undo</Button>
      <Button size="sm" variant="ghost" onclick={() => (undo = null)}>Dismiss</Button>
    </div>
  {/if}
</div>
