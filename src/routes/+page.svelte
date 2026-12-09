<script lang="ts">
  import { onMount } from "svelte";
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
  import { listJobs, listProfiles } from "#lib/api/index.js";
  import { app } from "#lib/app.svelte.js";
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

  // After a change (a new status, say) the job may no longer belong in this list.
  function changed() {
    void load(query);
  }
</script>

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
    {#each rows as row (row.job.id)}
      <JobCard {row} {profiles} onchange={changed} />
    {/each}
  </div>
{/if}
