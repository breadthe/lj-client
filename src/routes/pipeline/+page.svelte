<script lang="ts">
  import KanbanIcon from "@lucide/svelte/icons/kanban";
  import { resolve } from "$app/paths";
  import EmptyState from "#lib/components/empty-state.svelte";
  import JobCard from "#lib/components/job-card.svelte";
  import PageHeader from "#lib/components/page-header.svelte";
  import { Button } from "#lib/components/ui/button/index.js";
  import { errorMessage } from "#lib/api/call.js";
  import { listJobs } from "#lib/api/index.js";
  import { app } from "#lib/app.svelte.js";
  import { today } from "#lib/format.js";
  import type { JobRow, JobStatus } from "#lib/types.js";

  const columns: { status: JobStatus; title: string }[] = [
    { status: "saved", title: "Saved" },
    { status: "applied", title: "Applied" },
    { status: "interview", title: "Interview" },
    { status: "offer", title: "Offer" },
    { status: "rejected", title: "Rejected" },
  ];

  let rows = $state<JobRow[]>([]);
  let loaded = $state(false);
  let error = $state<string | null>(null);

  async function load() {
    try {
      rows = await listJobs({ status: "tracked", sort: "newest", limit: 1000 });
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

  const due = $derived(
    rows.filter((r) => r.follow_up !== null && r.follow_up <= today() && r.status !== "rejected" && r.status !== "offer"),
  );
  const inColumn = (status: JobStatus) => rows.filter((r) => r.status === status);
</script>

<PageHeader title="Pipeline" description="Jobs you've acted on, by stage." />

{#if error}
  <p class="text-destructive text-sm">{error}</p>
{:else if !loaded}
  <!-- Loading takes a few milliseconds; render nothing to avoid a flash. -->
{:else if rows.length === 0}
  <EmptyState
    icon={KanbanIcon}
    title="Nothing in your pipeline yet"
    description="Set a job's status to Saved, Applied or Interview on the Jobs page and it appears here, with your notes and follow-up dates."
  >
    <Button href={resolve("/")}>Go to Jobs</Button>
  </EmptyState>
{:else}
  {#if due.length > 0}
    <section class="mb-6">
      <h2 class="mb-2 text-sm font-medium">Follow-ups due ({due.length})</h2>
      <div class="flex flex-col gap-2">
        {#each due as row (row.job.id)}
          <JobCard {row} compact onchange={load} />
        {/each}
      </div>
    </section>
  {/if}

  <div class="grid auto-cols-[minmax(260px,1fr)] grid-flow-col gap-4 overflow-x-auto pb-2">
    {#each columns as column (column.status)}
      {@const items = inColumn(column.status)}
      <section class="flex min-w-0 flex-col gap-2">
        <h2 class="text-muted-foreground text-sm font-medium">
          {column.title}
          <span class="ml-1 text-xs">{items.length}</span>
        </h2>
        {#each items as row (row.job.id)}
          <JobCard {row} compact onchange={load} />
        {:else}
          <p class="text-muted-foreground rounded-lg border border-dashed px-3 py-6 text-center text-xs">Empty</p>
        {/each}
      </section>
    {/each}
  </div>
{/if}
