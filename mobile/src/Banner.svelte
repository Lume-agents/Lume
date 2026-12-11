<script lang="ts">
  import { fly } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import type { MobileClient } from "./client.svelte";

  let { client }: { client: MobileClient } = $props();
</script>

{#if client.banner}
  {@const banner = client.banner}
  <div
    class="banner {banner.kind}"
    role={banner.kind === "error" ? "alert" : "status"}
    aria-live={banner.kind === "error" ? "assertive" : "polite"}
    transition:fly={{ y: -20, duration: 240, easing: cubicOut }}
  >
    <span class="lead" aria-hidden="true">
      <LumeIcon name={banner.kind === "error" ? "warning" : banner.kind === "success" ? "check" : "bolt"} size={15} />
    </span>
    <span class="text">{banner.message}</span>
    <button type="button" aria-label={client.tr("Dismiss", "Fechar")} onclick={() => client.hideBanner()}>
      <LumeIcon name="close" size={14} />
    </button>
  </div>
{/if}

<style>
  .banner {
    position: absolute;
    z-index: 40;
    top: calc(var(--safe-top) + 10px);
    left: 12px;
    right: 12px;
    padding: 10px 8px 10px 12px;
    display: flex;
    align-items: center;
    gap: 10px;
    border: 1px solid color-mix(in srgb, var(--workspace-line) 85%, transparent);
    border-radius: 16px;
    color: var(--workspace-strong);
    background: color-mix(in srgb, var(--workspace-raised) 86%, transparent);
    backdrop-filter: blur(20px) saturate(160%);
    -webkit-backdrop-filter: blur(20px) saturate(160%);
    box-shadow: 0 14px 34px rgba(0, 0, 0, .28), inset 0 1px 0 rgba(255, 255, 255, .06);
    font-size: 13.5px;
    line-height: 1.4;
  }
  .lead {
    width: 28px;
    height: 28px;
    flex: 0 0 auto;
    display: grid;
    place-items: center;
    border-radius: 9px;
    color: var(--workspace-accent);
    background: var(--workspace-accent-soft);
  }
  .text { flex: 1; min-width: 0; }
  .banner.error { border-color: color-mix(in srgb, #d0645c 45%, var(--workspace-line)); }
  .banner.error .lead { color: #e2867f; background: color-mix(in srgb, #d0645c 18%, transparent); }
  .banner.error .text { color: #e2867f; }
  .banner.success .lead { color: #57b380; background: rgba(87, 179, 128, .16); }
  .banner.success .text { color: var(--workspace-strong); }
  button {
    width: 36px;
    height: 36px;
    padding: 0;
    display: grid;
    place-items: center;
    flex: 0 0 auto;
    border: 0;
    border-radius: 10px;
    color: var(--workspace-muted);
    background: transparent;
  }
</style>
