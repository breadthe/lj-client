<script lang="ts">
  import ChevronDownIcon from "@lucide/svelte/icons/chevron-down";
  import BookmarkIcon from "@lucide/svelte/icons/bookmark";
  import ChevronUpIcon from "@lucide/svelte/icons/chevron-up";
  import EyeIcon from "@lucide/svelte/icons/eye";
  import EyeOffIcon from "@lucide/svelte/icons/eye-off";
  import ExternalLinkIcon from "@lucide/svelte/icons/external-link";
  import MapPinIcon from "@lucide/svelte/icons/map-pin";
  import { Button } from "#lib/components/ui/button/index.js";
  import { Input } from "#lib/components/ui/input/index.js";
  import { NativeSelect, NativeSelectOption } from "#lib/components/ui/native-select/index.js";
  import { Textarea } from "#lib/components/ui/textarea/index.js";
  import { errorMessage } from "#lib/api/call.js";
  import { openLink, updateJob } from "#lib/api/index.js";
  import { daysUntil, locationText, salaryText, timeAgo, today } from "#lib/format.js";
  import type { JobRow, JobStatus, JobUpdate, Profile, ScorePart } from "#lib/types.js";
  import { STATUSES, label } from "#lib/vocab.js";

  let {
    row,
    profiles = [],
    compact = false,
    selected = false,
    actions,
    hideCount = 1,
    onchange,
  }: {
    row: JobRow;
    profiles?: Profile[];
    /** Smaller, for the pipeline columns. */
    compact?: boolean;
    /** The job the keyboard shortcuts act on. */
    selected?: boolean;
    /** Quick triage buttons; the page owns what they do, so its shortcuts can do the same. */
    actions?: {
      toggleSave: (row: JobRow) => void;
      hide: (row: JobRow) => void;
      hideCompany: (row: JobRow) => void;
    };
    /** How many postings Hide takes, when this card stands for several. */
    hideCount?: number;
    /** Called with the saved row after a change. */
    onchange?: (row: JobRow) => void;
  } = $props();

  let open = $state(false);
  let explain = $state(false);
  let error = $state<string | null>(null);
  let notes = $state("");
  let followUp = $state("");
  // The draft starts from the saved values and is reset whenever the row is reloaded.
  $effect(() => {
    notes = row.notes;
    followUp = row.follow_up ?? "";
  });

  const job = $derived(row.job);
  const salary = $derived(salaryText(job));
  const where = $derived(locationText(job));
  const left = $derived(daysUntil(job.expires_at));
  const dueNow = $derived(row.follow_up !== null && row.follow_up <= today());
  const matched = $derived(profiles.filter((p) => row.profile_ids.includes(p.id)).map((p) => p.name));
  const detailsUrl = $derived(job.details_url ?? job.application_url);
  const untriaged = $derived(row.status === "new" || row.status === "seen");
  // How long the job has been where it is, once you've acted on it.
  const since = $derived(
    untriaged || row.status === "hidden" ? null : row.history.findLast((h) => h.status === row.status)?.at,
  );
  const past = $derived(row.history.filter((h) => h.status !== "new" && h.status !== "seen"));
  const shortDate = (iso: string) => new Date(iso).toLocaleDateString(undefined, { day: "numeric", month: "short" });

  const RULES: Record<ScorePart["rule"], string> = {
    skills: "Skills",
    focus: "Focus",
    country: "Preferred country",
    seniority: "Preferred seniority",
    pay: "Pay reaches your floor",
    remote: "Remote",
    company: "Company you like",
    fresh: "Recently listed",
  };
  const sum = $derived(row.score_parts.reduce((total, part) => total + part.points, 0));

  async function save(update: JobUpdate) {
    try {
      const saved = await updateJob(job.id, update);
      error = null;
      onchange?.(saved);
    } catch (e) {
      error = errorMessage(e);
    }
  }

  function setStatus(event: Event) {
    void save({ status: (event.currentTarget as HTMLSelectElement).value as JobStatus });
  }

  const tone = $derived(
    row.score >= 70 ? "bg-primary text-primary-foreground" : row.score >= 40 ? "bg-secondary" : "border text-muted-foreground",
  );
</script>

<article
  class="bg-card text-card-foreground @container rounded-xl border outline-none {compact ? 'p-3' : 'p-4'} {selected
    ? 'border-ring ring-ring/50 ring-3'
    : ''}"
  data-job={job.id}
  aria-current={selected ? "true" : undefined}
  tabindex="-1"
>
  <div class="flex items-start gap-3">
    <button
      type="button"
      class="flex size-9 shrink-0 items-center justify-center rounded-lg text-sm font-semibold tabular-nums {tone}"
      title="Match score. Click to see what it's made of."
      aria-label="Match score {row.score}: show what it's made of"
      aria-expanded={explain}
      onclick={() => (explain = !explain)}
    >
      {row.score}
    </button>

    <div class="min-w-0 flex-1">
      <!-- In a narrow card (a pipeline column) the status menu goes under the title, not beside it. -->
      <div class="flex items-start justify-between gap-3 @max-xs:flex-col @max-xs:gap-1.5">
        <div class="min-w-0">
          <button
            type="button"
            class="text-left font-medium hover:underline {compact ? 'text-sm' : ''}"
            onclick={() => openLink(detailsUrl)}
            title="Open the posting in your browser"
          >
            {job.title || "Untitled job"}
          </button>
          {#if row.status === "new"}
            <span class="bg-primary ml-1.5 inline-block size-1.5 rounded-full align-middle" title="New"></span>
          {/if}
          <p class="text-muted-foreground text-sm">
            {job.company || "Unknown company"}
            {#if where}
              <span class="mx-1">·</span><MapPinIcon class="mr-0.5 inline size-3 align-[-1px]" />{where}
            {/if}
          </p>
        </div>
        <NativeSelect size="sm" value={row.status} onchange={setStatus} aria-label="Status" class="shrink-0">
          {#each STATUSES as s (s.value)}
            <NativeSelectOption value={s.value}>{s.label}</NativeSelectOption>
          {/each}
        </NativeSelect>
      </div>

      <div class="text-muted-foreground mt-1.5 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs">
        {#each job.workplace as w (w)}<span>{label(w)}</span>{/each}
        {#each job.employment as e (e)}<span>{label(e)}</span>{/each}
        {#if job.seniority}<span>{label(job.seniority)}</span>{/if}
        {#if salary}<span class="text-foreground font-medium">{salary}</span>{/if}
        <span>listed {timeAgo(job.first_public_at)}</span>
        {#if left !== null && left <= 7}
          <span class="text-destructive">{left <= 0 ? "expires today" : `expires in ${left} d`}</span>
        {/if}
        {#if since}<span class="text-foreground">{row.status} {timeAgo(since)}</span>{/if}
        {#if dueNow}<span class="text-destructive font-medium">follow-up due</span>{/if}
      </div>

      {#if explain}
        <div class="bg-muted mt-2 max-w-sm rounded-lg px-3 py-2 text-xs">
          {#if row.score_parts.length === 0}
            <p>None of your preferences match. Set them in Settings, under Your rules.</p>
          {:else}
            <ul class="flex flex-col gap-0.5">
              {#each row.score_parts as part (part.rule)}
                <li class="flex justify-between gap-4">
                  <span>{RULES[part.rule]}{part.matched.length > 0 ? `: ${part.matched.map(label).join(", ")}` : ""}</span>
                  <span class="tabular-nums">+{part.points}</span>
                </li>
              {/each}
            </ul>
            {#if sum > row.score}<p class="text-muted-foreground mt-1">{sum} in all; the score stops at 100.</p>{/if}
          {/if}
        </div>
      {/if}

      {#if !compact && (job.skills.length > 0 || job.intents.length > 0)}
        <div class="mt-2 flex flex-wrap gap-1">
          {#each job.skills.slice(0, 8) as skill (skill)}
            <span class="bg-muted rounded-md px-1.5 py-0.5 text-xs">{label(skill)}</span>
          {/each}
          {#each job.intents.slice(0, 4) as intent (intent)}
            <span class="text-muted-foreground rounded-md border px-1.5 py-0.5 text-xs">{label(intent)}</span>
          {/each}
        </div>
      {/if}

      <div class="mt-3 flex flex-wrap items-center gap-2">
        <Button size="sm" onclick={() => openLink(job.application_url)}>
          <ExternalLinkIcon /> Apply
        </Button>
        {#if actions && (untriaged || row.status === "saved")}
          <Button
            size="sm"
            variant={row.status === "saved" ? "secondary" : "outline"}
            aria-pressed={row.status === "saved"}
            onclick={() => actions.toggleSave(row)}
          >
            <BookmarkIcon class={row.status === "saved" ? "fill-current" : ""} />
            {row.status === "saved" ? "Saved" : "Save"}
          </Button>
          <Button size="sm" variant="outline" onclick={() => actions.hide(row)}><EyeOffIcon /> {hideCount > 1 ? `Hide all ${hideCount}` : "Hide"}</Button>
        {:else if actions && row.status === "hidden"}
          <Button size="sm" variant="outline" onclick={() => save({ status: "seen" })}><EyeIcon /> Unhide</Button>
        {/if}
        <Button size="sm" variant="ghost" onclick={() => (open = !open)}>
          {#if open}<ChevronUpIcon />{:else}<ChevronDownIcon />{/if}
          Notes{row.notes ? " ·" : ""}
        </Button>
        {#if actions && untriaged && job.company}
          <Button size="sm" variant="ghost" class="text-muted-foreground ml-auto" onclick={() => actions.hideCompany(row)}>
            Hide company
          </Button>
        {/if}
      </div>

      {#if open}
        <div class="mt-3 flex flex-col gap-3 border-t pt-3">
          <Textarea
            bind:value={notes}
            placeholder="Notes: contacts, what to mention, how it went…"
            onblur={() => notes !== row.notes && save({ notes })}
          />
          <div class="flex flex-wrap items-center gap-2 text-sm">
            <label for="follow-{job.id}" class="text-muted-foreground">Follow up on</label>
            <Input
              id="follow-{job.id}"
              type="date"
              bind:value={followUp}
              class="w-40"
              onchange={() => save({ follow_up: followUp })}
            />
          </div>
          {#if past.length > 0}
            <p class="text-muted-foreground text-xs">
              History: {past.map((h) => `${label(h.status)} ${shortDate(h.at)}`).join(" · ")}
            </p>
          {/if}
          <p class="text-muted-foreground text-xs">
            {#if job.source}From {job.source}. {/if}
            Seen {timeAgo(row.seen_at)}.
            {#if matched.length > 0}Matched by {matched.join(", ")}.{/if}
            LaraJobs doesn't confirm the employer is still hiring: check the posting before you apply.
          </p>
        </div>
      {/if}
      {#if error}<p class="text-destructive mt-2 text-sm">{error}</p>{/if}
    </div>
  </div>
</article>
