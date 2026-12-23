<script lang="ts">
  import { appearanceAttributes, appearanceThemes, backdropColors, paintedBackdrop, workspaceCanvas } from "$lib/appearance";
  import { normalizeMascot } from "$lib/effortMood";
  import LiveWallpaper from "$lib/LiveWallpaper.svelte";
  import type { MobileClient } from "./client.svelte";

  /** The live scene of the look in use, behind the screens. It rests while something covers it. */
  let { client, paused }: { client: MobileClient; paused: boolean } = $props();

  const painted = $derived(paintedBackdrop(client.look, client.dark));
  const attributes = $derived(appearanceAttributes(client.look));
  const accent = $derived(attributes.accent ?? appearanceThemes.find(({ value }) => value === attributes.theme)?.accent ?? "#43b47d");
  const working = $derived(client.sessions.filter(({ status }) => status === "running").length);
  const asking = $derived(client.sessions.some(({ status }) => status === "permission_required"));
</script>

{#if painted.live.scene !== "none"}
  <LiveWallpaper settings={painted.live} mascot={normalizeMascot(client.look.mascot)} backdrop={backdropColors(painted, workspaceCanvas(client.look, client.dark).color, accent)}
    look={`${client.dark} ${attributes.theme} ${attributes.accentCss ?? ""} ${attributes.baseCss}`} agents={working} {asking} {paused} />
{/if}
