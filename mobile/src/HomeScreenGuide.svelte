<script lang="ts">
  import type { MobileClient } from "./client.svelte";

  // On an iPhone the app is added by hand, and before pairing: a pairing made in Safari does not follow it.
  let { client }: { client: MobileClient } = $props();
</script>

<section class="guide" aria-labelledby="home-screen-title">
  <h2 id="home-screen-title">{client.tr("Put Lume on your Home Screen first", "Primeiro, coloque o Lume na Tela de Início")}</h2>
  <ol>
    <li>
      <span>
        {client.tr("Tap Share", "Toque em Compartilhar")}
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 15V3.5M8 7l4-3.5L16 7M8 10.5H6A1.5 1.5 0 0 0 4.5 12v7A1.5 1.5 0 0 0 6 20.5h12a1.5 1.5 0 0 0 1.5-1.5v-7a1.5 1.5 0 0 0-1.5-1.5h-2" /></svg>
        {client.tr("in Safari. If it is not there, tap ⋯ before.", "no Safari. Se ele não aparecer, toque antes em ⋯.")}
      </span>
    </li>
    <li><span>{client.tr("Choose “Add to Home Screen”.", "Escolha “Adicionar à Tela de Início”.")}</span></li>
    <li><span>{client.tr("Open Lume from its new icon and scan the QR code there.", "Abra o Lume pelo ícone novo e escaneie o QR por lá.")}</span></li>
  </ol>
  <p>{client.tr("The app opens in full screen and stays paired. What is paired in Safari does not carry over to it.", "O app abre em tela cheia e continua pareado. O que for pareado no Safari não passa para ele.")}</p>
  <button type="button" onclick={() => client.dismissHomeScreenGuide()}>{client.tr("Use it in Safari anyway", "Usar no Safari mesmo assim")}</button>
</section>

<style>
  .guide { padding: 18px 16px 8px; display: grid; gap: 12px; border: 1px solid color-mix(in srgb, var(--workspace-accent) 40%, var(--workspace-line)); border-radius: 20px; background: color-mix(in srgb, var(--workspace-accent-soft) 60%, var(--workspace-raised)); }
  h2 { margin: 0; color: var(--workspace-strong); font-size: 17px; font-weight: 740; letter-spacing: -.01em; line-height: 1.3; }
  ol { margin: 0; padding: 0; display: grid; gap: 10px; list-style: none; counter-reset: step; }
  li { display: flex; gap: 11px; color: var(--workspace-strong); font-size: 15px; line-height: 1.45; counter-increment: step; }
  li::before { width: 24px; height: 24px; display: grid; flex: 0 0 auto; place-items: center; border-radius: 50%; color: var(--workspace-on-accent); background: var(--workspace-accent); content: counter(step); font-size: 13px; font-weight: 760; }
  svg { width: 19px; height: 19px; margin: 0 -1px; fill: none; stroke: var(--workspace-accent); stroke-width: 1.9; stroke-linecap: round; stroke-linejoin: round; vertical-align: -4px; }
  p { margin: 0; color: var(--workspace-muted); font-size: 13px; line-height: 1.45; }
  button { height: 44px; border: 0; color: var(--workspace-muted); background: transparent; font-size: 14px; font-weight: 680; }
</style>
