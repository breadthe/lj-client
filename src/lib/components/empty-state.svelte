<script lang="ts">
  import type { Component, Snippet } from "svelte";

  let {
    icon: Icon,
    title,
    description,
    children,
  }: { icon: Component; title: string; description: string; children?: Snippet } = $props();
</script>

<div
  class="flex flex-col items-center justify-center rounded-xl border border-dashed px-6 py-16 text-center"
>
  <div class="bg-muted text-muted-foreground mb-4 flex size-10 items-center justify-center rounded-full">
    <Icon class="size-5" />
  </div>
  <h2 class="text-base font-medium">{title}</h2>
  <p class="text-muted-foreground mt-1 max-w-sm text-sm">{description}</p>
  {#if children}
    <div class="mt-5">{@render children()}</div>
  {/if}
</div>
