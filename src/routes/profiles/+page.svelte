<script lang="ts">
  import ListFilterIcon from "@lucide/svelte/icons/list-filter";
  import PlusIcon from "@lucide/svelte/icons/plus";
  import RefreshCwIcon from "@lucide/svelte/icons/refresh-cw";
  import EmptyState from "#lib/components/empty-state.svelte";
  import ChipPicker from "#lib/components/chip-picker.svelte";
  import PageHeader from "#lib/components/page-header.svelte";
  import { Button } from "#lib/components/ui/button/index.js";
  import { Input } from "#lib/components/ui/input/index.js";
  import { NativeSelect, NativeSelectOption } from "#lib/components/ui/native-select/index.js";
  import { errorMessage } from "#lib/api/call.js";
  import { deleteProfile, listProfiles, pollNow, saveProfile } from "#lib/api/index.js";
  import { app } from "#lib/app.svelte.js";
  import { timeAgo } from "#lib/format.js";
  import { emptyFilters, type Filters, type Profile, type ProfileInput } from "#lib/types.js";
  import { EMPLOYMENT, INTENTS, SALARY_STEPS, SENIORITY, SKILLS, WORKPLACE, label } from "#lib/vocab.js";

  let profiles = $state<Profile[]>([]);
  let loaded = $state(false);
  let error = $state<string | null>(null);
  let draft = $state<ProfileInput | null>(null);
  let saving = $state(false);
  let confirmDelete = $state<number | null>(null);

  async function load() {
    try {
      profiles = await listProfiles();
      error = null;
    } catch (e) {
      error = errorMessage(e);
    } finally {
      loaded = true;
    }
  }
  $effect(() => {
    void app.cycles;
    void load();
  });

  function startNew() {
    error = null;
    draft = { id: null, name: "", filters: emptyFilters(), enabled: true, notify: true, notify_min_score: 0 };
  }

  function edit(p: Profile) {
    error = null;
    draft = {
      id: p.id,
      name: p.name,
      filters: structuredClone($state.snapshot(p.filters)),
      enabled: p.enabled,
      notify: p.notify,
      notify_min_score: p.notify_min_score,
    };
  }

  async function save() {
    if (!draft) return;
    saving = true;
    try {
      const input: ProfileInput = $state.snapshot(draft);
      input.filters.country = input.filters.country.trim().toUpperCase();
      await saveProfile(input);
      draft = null;
      error = null;
      await load();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      saving = false;
    }
  }

  async function toggleEnabled(p: Profile) {
    try {
      await saveProfile({
        id: p.id,
        name: p.name,
        filters: $state.snapshot(p.filters),
        enabled: !p.enabled,
        notify: p.notify,
        notify_min_score: p.notify_min_score,
      });
      await load();
    } catch (e) {
      error = errorMessage(e);
    }
  }

  async function remove(id: number) {
    if (confirmDelete !== id) {
      confirmDelete = id;
      return;
    }
    try {
      await deleteProfile(id);
      confirmDelete = null;
      await load();
    } catch (e) {
      error = errorMessage(e);
    }
  }

  /** One line saying what a profile looks for. */
  function summary(f: Filters): string {
    const parts: string[] = [];
    if (f.q) parts.push(`“${f.q}”`);
    if (f.workplace.length) parts.push(f.workplace.map(label).join(" / "));
    if (f.seniority.length) parts.push(f.seniority.map(label).join(" / "));
    if (f.employment.length) parts.push(f.employment.map(label).join(" / "));
    if (f.skills.length) parts.push(f.skills.map(label).join(", "));
    if (f.intents.length) parts.push(f.intents.map(label).join(", "));
    if (f.country) parts.push(f.country);
    if (f.salary) parts.push(`$${f.salary / 1000}k+`);
    if (f.max_age_days) parts.push(`last ${f.max_age_days} days`);
    return parts.length ? parts.join(" · ") : "Every open job";
  }
</script>

<PageHeader
  title="Search profiles"
  description="Each profile is a saved search the app checks on a timer. More profiles use more of your 30 calls an hour."
>
  {#snippet actions()}
    {#if !draft}
      <Button onclick={startNew}><PlusIcon /> New profile</Button>
    {/if}
  {/snippet}
</PageHeader>

{#if error}
  <p class="text-destructive mb-4 text-sm">{error}</p>
{/if}

{#if draft}
  <form
    class="bg-card mb-6 flex flex-col gap-5 rounded-xl border p-5"
    onsubmit={(e) => {
      e.preventDefault();
      void save();
    }}
  >
    <h2 class="font-medium">{draft.id === null ? "New profile" : "Edit profile"}</h2>

    <div class="grid gap-4 sm:grid-cols-2">
      <div class="flex flex-col gap-1.5">
        <label for="p-name" class="text-sm font-medium">Name</label>
        <Input id="p-name" bind:value={draft.name} placeholder="Remote senior Laravel" />
      </div>
      <div class="flex flex-col gap-1.5">
        <label for="p-q" class="text-sm font-medium">Keywords <span class="text-muted-foreground font-normal">(up to 10 words)</span></label>
        <Input id="p-q" bind:value={draft.filters.q} placeholder="title, company, location…" />
      </div>
    </div>

    <div class="flex flex-col gap-1.5">
      <span class="text-sm font-medium">Workplace <span class="text-muted-foreground font-normal">(any of)</span></span>
      <ChipPicker options={WORKPLACE} bind:selected={draft.filters.workplace} />
    </div>
    <div class="flex flex-col gap-1.5">
      <span class="text-sm font-medium">Seniority <span class="text-muted-foreground font-normal">(any of)</span></span>
      <ChipPicker options={SENIORITY} bind:selected={draft.filters.seniority} />
    </div>
    <div class="flex flex-col gap-1.5">
      <span class="text-sm font-medium">Employment <span class="text-muted-foreground font-normal">(any of)</span></span>
      <ChipPicker options={EMPLOYMENT} bind:selected={draft.filters.employment} />
    </div>
    <div class="flex flex-col gap-1.5">
      <span class="text-sm font-medium">Skills <span class="text-muted-foreground font-normal">(the job must list all of them)</span></span>
      <ChipPicker options={SKILLS} bind:selected={draft.filters.skills} searchable max={24} placeholder="Search skills…" />
    </div>
    <div class="flex flex-col gap-1.5">
      <span class="text-sm font-medium">Focus <span class="text-muted-foreground font-normal">(AI-assigned; the job must match all)</span></span>
      <ChipPicker options={INTENTS} bind:selected={draft.filters.intents} />
    </div>

    <div class="grid gap-4 sm:grid-cols-3">
      <div class="flex flex-col gap-1.5">
        <label for="p-country" class="text-sm font-medium">Country</label>
        <Input id="p-country" bind:value={draft.filters.country} placeholder="Any (or a code like DE)" maxlength={2} class="uppercase" />
      </div>
      <div class="flex flex-col gap-1.5">
        <label for="p-salary" class="text-sm font-medium">Pay, at least</label>
        <NativeSelect id="p-salary" bind:value={draft.filters.salary} class="w-full">
          <NativeSelectOption value={null}>Any (or unknown)</NativeSelectOption>
          {#each SALARY_STEPS as step (step)}
            <NativeSelectOption value={step}>${step / 1000}k a year</NativeSelectOption>
          {/each}
        </NativeSelect>
      </div>
      <div class="flex flex-col gap-1.5">
        <label for="p-age" class="text-sm font-medium">Posted within</label>
        <NativeSelect id="p-age" bind:value={draft.filters.max_age_days} class="w-full">
          <NativeSelectOption value={null}>Any time</NativeSelectOption>
          {#each [1, 3, 7, 14, 30] as days (days)}
            <NativeSelectOption value={days}>{days === 1 ? "1 day" : `${days} days`}</NativeSelectOption>
          {/each}
        </NativeSelect>
      </div>
    </div>
    <p class="text-muted-foreground -mt-2 text-xs">
      A salary filter leaves out every job that doesn't state its pay.
    </p>

    <div class="flex flex-wrap items-center gap-x-6 gap-y-3 border-t pt-4 text-sm">
      <label class="flex items-center gap-2">
        <input type="checkbox" bind:checked={draft.enabled} class="accent-primary size-4" />
        Check this profile
      </label>
      <label class="flex items-center gap-2">
        <input type="checkbox" bind:checked={draft.notify} class="accent-primary size-4" />
        Notify me about new matches
      </label>
      {#if draft.notify}
        <label class="flex items-center gap-2">
          only with a score of at least
          <Input type="number" min="0" max="100" bind:value={draft.notify_min_score} class="w-20" />
        </label>
      {/if}
    </div>

    <div class="flex gap-2">
      <Button type="submit" disabled={saving}>{saving ? "Saving…" : "Save profile"}</Button>
      <Button variant="ghost" onclick={() => (draft = null)}>Cancel</Button>
    </div>
  </form>
{/if}

{#if !loaded}
  <!-- Loading takes a few milliseconds; render nothing to avoid a flash. -->
{:else if profiles.length === 0 && !draft}
  <EmptyState
    icon={ListFilterIcon}
    title="No profiles yet"
    description="Make one for the kind of job you want. The first check records what's open now; after that you're told about what's new."
  >
    <Button onclick={startNew}><PlusIcon /> New profile</Button>
  </EmptyState>
{:else}
  <div class="flex flex-col gap-3">
    {#each profiles as p (p.id)}
      <article class="bg-card rounded-xl border p-4 {p.enabled ? '' : 'opacity-60'}">
        <div class="flex items-start justify-between gap-4">
          <div class="min-w-0">
            <h2 class="font-medium">{p.name}</h2>
            <p class="text-muted-foreground mt-0.5 text-sm">{summary(p.filters)}</p>
          </div>
          <div class="flex shrink-0 items-center gap-1.5">
            <Button
              variant="outline"
              size="sm"
              disabled={!app.status?.connected || app.status?.running || !p.enabled}
              onclick={() => pollNow(p.id)}
            >
              <RefreshCwIcon /> Check now
            </Button>
            <Button variant="outline" size="sm" onclick={() => toggleEnabled(p)}>{p.enabled ? "Pause" : "Resume"}</Button>
            <Button variant="outline" size="sm" onclick={() => edit(p)}>Edit</Button>
            <Button variant={confirmDelete === p.id ? "destructive" : "ghost"} size="sm" onclick={() => remove(p.id)}>
              {confirmDelete === p.id ? "Delete for good?" : "Delete"}
            </Button>
          </div>
        </div>
        <p class="text-muted-foreground mt-2 text-xs">
          {#if p.last_error}
            <span class="text-destructive">{p.last_error}</span>
          {:else if p.checkpoint === null}
            Not checked yet: the first check records what's open now.
          {:else}
            Checked {timeAgo(p.last_run_at)}
            · {p.last_new} new
          {/if}
        </p>
      </article>
    {/each}
  </div>
{/if}
