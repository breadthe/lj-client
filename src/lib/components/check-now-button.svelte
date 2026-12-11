<script lang="ts">
  import RefreshCwIcon from "@lucide/svelte/icons/refresh-cw";
  import { Button } from "#lib/components/ui/button/index.js";
  import { pollNow } from "#lib/api/index.js";
  import { app } from "#lib/app.svelte.js";

  // Without a profileId it checks every profile, and spins for any check, including timed ones.
  let { profileId, disabled, class: className }: { profileId?: number; disabled?: boolean; class?: string } = $props();

  let spinning = $state(false);
  $effect(() => {
    if (profileId === undefined && app.status?.running) spinning = true;
  });

  function check() {
    spinning = true;
    void pollNow(profileId);
  }

  // A check can finish in a few milliseconds, so the icon only stops at the end of a full turn.
  function onanimationiteration() {
    if (!app.status?.running) spinning = false;
  }
</script>

<Button variant="outline" size="sm" class={className} {disabled} onclick={check} {onanimationiteration}>
  <RefreshCwIcon class={spinning ? "animate-spin" : ""} />
  Check now
</Button>
