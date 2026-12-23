<script lang="ts">
  /** The model and the reasoning effort of a conversation, chosen as on the computer: a list and the mascot's trail. */
  import { onMount, untrack } from "svelte";
  import { slide } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import type { HubSession } from "$lib/hubProtocol";
  import type { CodexThreadModelSettings } from "$lib/lume";
  import { effortName } from "$lib/interruptNotice";
  import { effortAfterModelChange, effortsFor } from "$lib/modelChoices";
  import BrandIcon from "$lib/BrandIcon.svelte";
  import EffortSlider from "$lib/EffortSlider.svelte";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import Sheet from "./Sheet.svelte";
  import { sessionName, type MobileClient } from "./client.svelte";

  let { client, session, settings = null, lockedNote = "", onChange, onClose }: {
    client: MobileClient;
    session: HubSession;
    /** What is already known, shown while the computer answers. */
    settings?: CodexThreadModelSettings | null;
    /** Why nothing can change now, besides the agent being at work. */
    lockedNote?: string;
    onChange?: (settings: CodexThreadModelSettings) => void;
    onClose: () => void;
  } = $props();

  const tr = (english: string, portuguese: string) => client.tr(english, portuguese);
  let known = $state.raw(untrack(() => settings));
  let model = $state("");
  let effort = $state("");
  let query = $state("");
  let failed = $state(false);
  let saving = $state(false);

  const options = $derived(known?.models ?? []);
  const current = $derived(options.find((option) => option.model === known?.model));
  const currentEffort = $derived(known?.reasoningEffort ?? current?.defaultReasoningEffort ?? "");
  const picked = $derived(options.find((option) => option.model === model));
  const efforts = $derived(effortsFor(options, model));
  const changed = $derived(Boolean(known) && (model !== known?.model || (efforts.length > 0 && effort !== currentEffort)));
  // As on the computer: Claude Code only changes models between tasks.
  const note = $derived(lockedNote || (session.agent === "claude_code" && ["running", "permission_required"].includes(session.status)
    ? tr("Wait for Claude to finish before changing the model or the effort.", "Espere o Claude terminar para mudar o modelo ou o esforço.") : ""));
  // Some agents offer dozens of models.
  const searchable = $derived(options.length > 8);
  const shown = $derived.by(() => {
    const text = searchable ? query.trim().toLowerCase() : "";
    return text ? options.filter((option) => `${option.displayName} ${option.model} ${option.description}`.toLowerCase().includes(text)) : options;
  });

  const effortLabel = (value: string) => (value ? effortName(value, tr) : tr("Default", "Padrão"));
  /** Six steps have to fit side by side. */
  const shortLabel = (value: string) => ({ minimal: tr("Min", "Mín"), xhigh: tr("X-high", "M. alto"), max: tr("Max", "Máx"), ultracode: "Ultra" } as Record<string, string>)[value.toLowerCase()] ?? effortLabel(value);

  function pickCurrent() {
    model = known?.model ?? "";
    effort = currentEffort;
  }

  function pick(next: string) {
    effort = effortAfterModelChange(options, next, effort);
    model = next;
  }

  async function read() {
    failed = false;
    // A change made on the computer shows here, unless something was picked in the meantime.
    const [before, beforeEffort] = [model, effort];
    const value = await client.modelSettings(session.id);
    if (!value?.models?.length) { failed = !known; return; }
    if (saving) return;
    known = value;
    onChange?.(value);
    if (model === before && effort === beforeEffort) pickCurrent();
  }

  async function apply() {
    if (!changed || saving || note) return;
    saving = true;
    const value = await client.setModelSettings(session.id, model, efforts.length ? effort : "");
    saving = false;
    if (!value) return;
    onChange?.(value);
    onClose();
  }

  onMount(() => {
    pickCurrent();
    void read();
  });

  /** Opens the list where the model in use is. */
  function reveal(node: HTMLElement, on: boolean) {
    if (on) node.scrollIntoView({ block: "nearest" });
  }
</script>

<Sheet title={tr("Model and effort", "Modelo e esforço")} subtitle={sessionName(session)} closeLabel={tr("Close", "Fechar")} {onClose}>
  {#snippet lead()}<span class="brand"><BrandIcon name={session.agent} size={20} /></span>{/snippet}

  {#if known}
    {#if searchable}
      <label class="search"><LumeIcon name="search" size={16} /><input type="search" autocapitalize="off" autocomplete="off" spellcheck="false" bind:value={query} placeholder={tr("Search models", "Buscar modelos")} aria-label={tr("Search models", "Buscar modelos")} /></label>
    {/if}
    <div class="models" class:long={searchable} role="radiogroup" aria-label={tr("Model", "Modelo")}>
      {#each shown as option (option.model)}
        <button class:on={model === option.model} type="button" role="radio" aria-checked={model === option.model} disabled={Boolean(note)} use:reveal={model === option.model} onclick={() => pick(option.model)}>
          <span><strong>{option.displayName}</strong>{#if option.description}<small>{option.description}</small>{/if}</span>
          {#if option.model === known.model}<em>{tr("In use", "Em uso")}</em>{:else if option.isDefault}<em class="quiet">{tr("Default", "Padrão")}</em>{/if}
          <i aria-hidden="true">{#if model === option.model}<LumeIcon name="check" size={13} strokeWidth={2.6} />{/if}</i>
        </button>
      {:else}
        <p class="nothing">{tr("No model with that name.", "Nenhum modelo com esse nome.")}</p>
      {/each}
    </div>
  {:else if failed}
    <div class="failed">
      <p>{tr("The computer could not list this agent's models.", "O computador não conseguiu listar os modelos deste agente.")}</p>
      <button type="button" onclick={() => void read()}><LumeIcon name="refresh" size={15} />{tr("Try again", "Tentar de novo")}</button>
    </div>
  {:else}
    <div class="models" aria-busy="true" aria-label={tr("Loading models", "Carregando modelos")}>{#each [0, 1, 2] as item (item)}<span class="skel row-skel"></span>{/each}</div>
  {/if}

  {#snippet footer()}
    {#if efforts.length > 1}
      <div class="effort" transition:slide={{ duration: 200, easing: cubicOut }}>
        <EffortSlider large {efforts} value={effort} language={client.language} label={tr("Reasoning effort", "Esforço de raciocínio")} recommended={picked?.defaultReasoningEffort ?? ""}
          disabled={Boolean(note)} labelFor={effortLabel} shortLabelFor={shortLabel} oninput={(value) => (effort = value)} />
      </div>
    {/if}
    {#if note}<p class="note"><LumeIcon name="clock" size={15} />{note}</p>{/if}
    <button class="apply" type="button" disabled={!changed || saving || Boolean(note)} onclick={() => void apply()}>
      {saving ? tr("Saving…", "Salvando…") : changed && picked ? `${tr("Use", "Usar")} ${picked.displayName}${efforts.length ? ` · ${effortLabel(effort)}` : ""}` : tr("Already in use", "Já está em uso")}
    </button>
  {/snippet}
</Sheet>

<style>
  .brand { width: 40px; height: 40px; display: grid; place-items: center; flex: 0 0 auto; border-radius: 13px; background: var(--workspace-subtle); }
  .search { height: 46px; margin-bottom: 10px; padding: 0 14px; display: flex; align-items: center; gap: 10px; border: 1px solid var(--workspace-line); border-radius: 14px; color: var(--workspace-muted); background: var(--workspace-bg); }
  .search input { min-width: 0; height: 100%; flex: 1; border: 0; outline: 0; color: var(--workspace-strong); background: transparent; font-size: 16px; }
  .models { overflow: hidden; border: 1px solid var(--workspace-line); border-radius: 18px; background: var(--workspace-bg); }
  .models button { width: 100%; min-height: 58px; padding: 9px 14px; display: flex; align-items: center; gap: 11px; border: 0; border-bottom: 1px solid var(--workspace-line); border-radius: 0; color: inherit; background: transparent; text-align: left; }
  .models button:last-child { border-bottom: 0; }
  .models button.on { background: var(--workspace-accent-soft); }
  .models button:disabled { opacity: .6; }
  .models span { min-width: 0; display: grid; flex: 1; gap: 2px; }
  .models strong { overflow: hidden; color: var(--workspace-strong); font-size: 15.5px; font-weight: 700; text-overflow: ellipsis; white-space: nowrap; }
  .models small { display: -webkit-box; overflow: hidden; color: var(--workspace-muted); font-size: 12.5px; line-height: 1.35; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; }
  .models em { flex: 0 0 auto; color: var(--workspace-accent); font-size: 12px; font-style: normal; font-weight: 680; }
  .models em.quiet { color: var(--workspace-muted); }
  .models i { width: 22px; height: 22px; display: grid; place-items: center; flex: 0 0 auto; border: 1.5px solid color-mix(in srgb, var(--workspace-muted) 45%, transparent); border-radius: 50%; color: var(--workspace-on-accent); }
  .models .on i { border-color: var(--workspace-accent); background: var(--workspace-accent); }
  .row-skel { height: 58px; margin: 1px 0; display: block; border-radius: 0; }
  .nothing { margin: 0; padding: 20px; color: var(--workspace-muted); font-size: 14px; text-align: center; }
  .failed { padding: 18px 8px; display: grid; justify-items: center; gap: 12px; color: var(--workspace-muted); font-size: 14px; text-align: center; }
  .failed p { margin: 0; }
  .failed button { height: 44px; padding: 0 18px; display: inline-flex; align-items: center; gap: 8px; border: 1px solid var(--workspace-line); border-radius: 13px; color: var(--workspace-strong); background: transparent; font-size: 14px; font-weight: 700; }
  .effort { margin-bottom: 12px; }
  .note { margin: 0 2px 12px; display: flex; align-items: center; gap: 9px; color: #d39a4c; font-size: 13.5px; line-height: 1.4; }
  .note :global(svg) { flex: 0 0 auto; }
  .apply { width: 100%; min-height: 52px; padding: 8px 16px; border: 0; border-radius: 16px; color: var(--workspace-on-accent); background: var(--workspace-accent); font-size: 16px; font-weight: 720; }
  .apply:disabled { color: var(--workspace-muted); background: var(--workspace-subtle); }
</style>
