<script lang="ts">
  import "../app.css";
  import { onMount } from "svelte";
  import LumeTooltipHost from "$lib/LumeTooltipHost.svelte";
  import { blockPageZoom } from "$lib/pinchZoom";

  let { children } = $props();

  onMount(() => blockPageZoom());
</script>

{@render children()}
<LumeTooltipHost />
