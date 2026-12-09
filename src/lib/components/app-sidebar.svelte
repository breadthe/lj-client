<script lang="ts">
  import { page } from "$app/state";
  import { resolve } from "$app/paths";
  import RefreshCwIcon from "@lucide/svelte/icons/refresh-cw";
  import { Button } from "#lib/components/ui/button/index.js";
  import { mainNav, footerNav, isActive, type NavItem } from "#lib/nav.js";
  import { app } from "#lib/app.svelte.js";
  import { pollNow } from "#lib/api/index.js";
  import { timeUntil } from "#lib/format.js";

  const status = $derived(app.status);
  const used = $derived(status ? Math.min(status.calls_last_hour, status.call_limit) : 0);
  const share = $derived(status ? (used / status.call_limit) * 100 : 0);

  async function poll() {
    await pollNow();
  }
</script>

{#snippet navLink(item: NavItem)}
  {@const active = isActive(item.href, page.url.pathname)}
  <a
    href={resolve(item.href)}
    aria-current={active ? "page" : undefined}
    class={[
      "flex items-center gap-2.5 rounded-md px-2.5 py-1.5 text-sm transition-colors",
      active
        ? "bg-sidebar-accent text-sidebar-accent-foreground font-medium"
        : "text-muted-foreground hover:bg-sidebar-accent/60 hover:text-sidebar-foreground",
    ]}
  >
    <item.icon class="size-4 shrink-0" />
    {item.label}
    {#if item.href === "/" && status && status.new_count > 0}
      <span class="bg-primary text-primary-foreground ml-auto rounded-full px-1.5 text-[11px] leading-5 font-medium">
        {status.new_count}
      </span>
    {/if}
  </a>
{/snippet}

<aside
  class="bg-sidebar text-sidebar-foreground border-sidebar-border flex w-56 shrink-0 flex-col border-r select-none"
>
  <div class="px-4 pt-4 pb-3">
    <p class="text-sm font-semibold">LaraJobs Client</p>
    <p class="text-muted-foreground text-xs">
      {#if !status}
        Starting…
      {:else if !status.connected}
        Not connected
      {:else if status.running}
        Checking for new jobs…
      {:else if status.paused_until}
        Paused by LaraJobs
      {:else}
        Next check {timeUntil(status.next_poll_at) || "soon"}
      {/if}
    </p>
  </div>

  <nav aria-label="Main" class="flex flex-col gap-0.5 px-2">
    {#each mainNav as item (item.href)}
      {@render navLink(item)}
    {/each}
  </nav>

  <div class="mt-auto flex flex-col gap-3 px-2 pb-3">
    {#if status}
      <div class="px-2.5" title="This app's calls in the last hour. LaraJobs counts every client of your account together, so Claude and other tools use the same {status.call_limit}.">
        <div class="text-muted-foreground flex justify-between text-xs">
          <span>Calls this hour</span>
          <span>{used} / {status.call_limit}</span>
        </div>
        <div class="bg-muted mt-1 h-1.5 overflow-hidden rounded-full">
          <div class="bg-primary h-full rounded-full transition-all" style="width: {share}%"></div>
        </div>
      </div>
    {/if}
    <div class="px-2">
      <Button
        variant="outline"
        size="sm"
        class="w-full"
        onclick={poll}
        disabled={!status?.connected || status?.running}
      >
        <RefreshCwIcon class={status?.running ? "animate-spin" : ""} />
        Check now
      </Button>
    </div>
    <nav aria-label="Settings" class="flex flex-col gap-0.5">
      {#each footerNav as item (item.href)}
        {@render navLink(item)}
      {/each}
    </nav>
  </div>
</aside>
