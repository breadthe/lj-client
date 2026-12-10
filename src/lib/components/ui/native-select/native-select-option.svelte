<script lang="ts">
	import type { HTMLOptionAttributes } from "svelte/elements";

	let { value, children }: Pick<HTMLOptionAttributes, "value" | "children"> = $props();
</script>

<!-- `value` is set directly, not spread: spread turns an option's null into "", which then never
     matches a null selection ("Any", "No preference") and hands "" back when picked. -->
<option data-slot="native-select-option" {value}>{@render children?.()}</option>
