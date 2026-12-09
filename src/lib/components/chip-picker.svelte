<script lang="ts">
  import XIcon from "@lucide/svelte/icons/x";
  import { Input } from "#lib/components/ui/input/index.js";
  import type { Option } from "#lib/vocab.js";

  let {
    options,
    selected = $bindable([]),
    searchable = false,
    max,
    placeholder = "Search…",
  }: {
    options: Option[];
    selected: string[];
    /** For long lists: show what's picked, and a search box that lists the rest. */
    searchable?: boolean;
    max?: number;
    placeholder?: string;
  } = $props();

  let term = $state("");

  const full = $derived(max !== undefined && selected.length >= max);
  const labelOf = (value: string) => options.find((o) => o.value === value)?.label ?? value;
  const matches = $derived(
    searchable
      ? options
          .filter((o) => !selected.includes(o.value))
          .filter((o) => {
            const t = term.trim().toLowerCase();
            return t === "" || o.label.toLowerCase().includes(t) || o.value.includes(t);
          })
          .slice(0, 24)
      : [],
  );

  function toggle(value: string) {
    selected = selected.includes(value) ? selected.filter((v) => v !== value) : [...selected, value];
  }
  function add(value: string) {
    if (!full && !selected.includes(value)) selected = [...selected, value];
  }

  const chip =
    "inline-flex items-center gap-1 rounded-full border px-2.5 py-0.5 text-xs transition-colors select-none";
</script>

{#if !searchable}
  <div class="flex flex-wrap gap-1.5">
    {#each options as option (option.value)}
      {@const on = selected.includes(option.value)}
      <button
        type="button"
        aria-pressed={on}
        onclick={() => toggle(option.value)}
        class="{chip} {on
          ? 'bg-primary text-primary-foreground border-primary'
          : 'hover:bg-muted text-muted-foreground'}"
      >
        {option.label}
      </button>
    {/each}
  </div>
{:else}
  <div class="flex flex-col gap-2">
    {#if selected.length > 0}
      <div class="flex flex-wrap gap-1.5">
        {#each selected as value (value)}
          <button
            type="button"
            onclick={() => toggle(value)}
            class="{chip} bg-primary text-primary-foreground border-primary"
            title="Remove"
          >
            {labelOf(value)}
            <XIcon class="size-3" />
          </button>
        {/each}
      </div>
    {/if}
    <Input bind:value={term} {placeholder} disabled={full} class="max-w-xs" />
    {#if full}
      <p class="text-muted-foreground text-xs">That's the most LaraJobs allows ({max}).</p>
    {:else if matches.length > 0}
      <div class="flex flex-wrap gap-1.5">
        {#each matches as option (option.value)}
          <button
            type="button"
            onclick={() => add(option.value)}
            class="{chip} hover:bg-muted text-muted-foreground"
          >
            {option.label}
          </button>
        {/each}
      </div>
    {/if}
  </div>
{/if}
