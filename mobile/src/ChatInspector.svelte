<script lang="ts">
  /** The chat's Inspector on the phone: the account limits, what the conversation holds and what the last prompt changed. */
  import FileFolder from "$lib/FileFolder.svelte";
  import FileTypeIcon from "$lib/FileTypeIcon.svelte";
  import TokenMetrics from "$lib/TokenMetrics.svelte";
  import { groupFilesByFolder, normalizeFileChangePath } from "$lib/fileChanges";
  import { buildLatestReviewTurn } from "$lib/reviewDiffs";
  import { rateWindowLabel, usageGaugeGroups } from "$lib/usageGauges";
  import { sessionName, type MobileClient } from "./client.svelte";
  import type { MobileSession } from "./multiComputer";
  import Sheet from "./Sheet.svelte";

  let { client, session, onClose }: { client: MobileClient; session: MobileSession; onClose: () => void } = $props();

  let now = $state(Date.now());
  $effect(() => {
    const timer = setInterval(() => (now = Date.now()), 10_000);
    return () => clearInterval(timer);
  });

  const tr = (english: string, portuguese: string) => client.tr(english, portuguese);

  const groups = $derived(usageGaugeGroups(session.rateLimits ?? [], client.language));
  const resetTimes = $derived(new Map((session.rateLimits ?? []).map((limit) => [limit.id, limit.resetsAt])));
  const files = $derived(buildLatestReviewTurn(session.activities ?? [], session.results ?? [], session.workingDirectory)?.files ?? []);
  const samples = $derived(session.promptTokenUsage ?? []);
  const reviewer = $derived(session.permissionProfile?.approvalsReviewer?.replaceAll("-", "_") ?? "");
  const access = $derived(session.permissionProfile?.mode === "full_access"
    ? tr("Full access", "Acesso total")
    : ["auto_review", "approve_for_me"].includes(reviewer) ? tr("Approve for me", "Aprovar por mim") : tr("Asks for permission", "Pede permissão"));

  function resetText(resetsAt: number | undefined) {
    if (!resetsAt) return "";
    const minutes = Math.round((resetsAt - now) / 60_000);
    if (minutes < 1) return tr("resets now", "redefine agora");
    const days = Math.floor(minutes / 1_440);
    const hours = Math.floor((minutes % 1_440) / 60);
    const span = days ? `${days}d ${hours}h` : hours ? `${hours}h ${minutes % 60}min` : `${minutes}min`;
    return tr(`resets in ${span}`, `redefine em ${span}`);
  }
</script>

<Sheet title={tr("Inspector", "Inspector")} subtitle={sessionName(session)} closeLabel={tr("Close", "Fechar")} {onClose}>
  <div class="inspector">
    <section class="limits">
      <h3>{tr("Usage limits", "Limites de uso")}</h3>
      {#each groups as group (group.label)}
        {#if group.label}<h4>{group.label}</h4>{/if}
        {#each group.gauges as gauge (gauge.id)}
          {@const reset = resetText(resetTimes.get(gauge.id))}
          <div class="limit" class:mid={gauge.remaining <= 50} class:low={gauge.remaining <= 20}>
            <span class="limit-head">
              <strong>{rateWindowLabel(undefined, gauge.window)}</strong>
              <b>{gauge.remaining === 0 ? tr("Limit reached", "Limite atingido") : tr(`${gauge.remaining}% left`, `${gauge.remaining}% restante`)}</b>
            </span>
            <span class="meter" aria-hidden="true"><i style:width={`${gauge.remaining}%`}></i></span>
            {#if reset}<small>{reset}</small>{/if}
          </div>
        {/each}
      {:else}
        <p class="note">{session.rateLimitsError || tr("This agent has not reported its limits.", "Este agente não informou os limites.")}</p>
      {/each}
      {#if groups.length && session.rateLimitsError}<p class="note">{session.rateLimitsError}</p>{/if}
    </section>

    {#if samples.length}
      <section class="tokens">
        <h3>{tr("Tokens and context", "Tokens e contexto")}</h3>
        <TokenMetrics {samples} agent={session.agent} language={client.language} />
      </section>
    {/if}

    {#if files.length}
      <section>
        <h3>{tr("Changed in the last prompt", "Alterado no último prompt")}<span>{files.length}</span></h3>
        <div class="files">
          {#each groupFilesByFolder(files, (file) => normalizeFileChangePath(file.path, session.workingDirectory), session.workingDirectory ? [session.workingDirectory] : []) as group (group.key)}
            <FileFolder label={group.folder}>
              {#each group.files as { file, name } (file.path)}
                <span class="file" title={file.path}>
                  <FileTypeIcon path={file.path} />
                  <span>{name}</span>
                  {#if file.added || file.removed}<b class="added">+{file.added}</b><b class="removed">−{file.removed}</b>{/if}
                </span>
              {/each}
            </FileFolder>
          {/each}
        </div>
      </section>
    {/if}

    <section>
      <h3>{tr("Session", "Sessão")}</h3>
      <dl>
        <div><dt>{tr("Agent", "Agente")}</dt><dd>{session.agentLabel}</dd></div>
        <div><dt>{tr("Permissions", "Permissões")}</dt><dd>{access}</dd></div>
        {#if session.workingDirectory}<div><dt>{tr("Folder", "Pasta")}</dt><dd class="path">{session.workingDirectory}</dd></div>{/if}
      </dl>
    </section>
  </div>
</Sheet>

<style>
  .inspector { display: grid; gap: 20px; }
  section { min-width: 0; display: grid; gap: 9px; }
  h3 { margin: 0; display: flex; align-items: center; justify-content: space-between; color: var(--workspace-muted); font-size: 12px; font-weight: 740; letter-spacing: .05em; text-transform: uppercase; }
  h4 { margin: 4px 0 0; color: var(--workspace-strong); font-size: 13px; font-weight: 700; }
  .limit { --tone: #57b380; display: grid; gap: 5px; }
  .limit.mid { --tone: #d6a24d; }
  .limit.low { --tone: #d0645c; }
  .limit-head { display: flex; justify-content: space-between; gap: 10px; color: var(--workspace-strong); font-size: 14px; }
  .limit.low .limit-head b { color: var(--tone); }
  .meter { height: 7px; overflow: hidden; border-radius: 999px; background: color-mix(in srgb, var(--tone) 22%, transparent); }
  .meter i { height: 100%; display: block; border-radius: inherit; background: var(--tone); }
  small, .note { margin: 0; color: var(--workspace-muted); font-size: 12.5px; }
  .files { display: grid; gap: 4px; }
  .file { min-width: 0; min-height: 30px; display: flex; align-items: center; gap: 8px; color: var(--workspace-text); font-size: 13.5px; }
  .file > span { min-width: 0; flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .added { color: #57b380; font-size: 12px; }
  .removed { color: #d0645c; font-size: 12px; }
  dl { margin: 0; display: grid; gap: 7px; }
  dl div { display: flex; justify-content: space-between; gap: 14px; font-size: 13.5px; }
  dt { flex: 0 0 auto; color: var(--workspace-muted); }
  dd { min-width: 0; margin: 0; color: var(--workspace-strong); text-align: right; }
  dd.path { overflow-wrap: anywhere; }
  .tokens :global(.mode-toggle button) { min-height: 32px; padding-inline: 12px; font-size: 12px; }
</style>
