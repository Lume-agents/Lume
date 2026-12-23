<script lang="ts">
  import type { SessionActivity } from "$lib/domain";
  import type { Language } from "$lib/i18n";
  import { fade, fly, slide } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import ActivityTypeIcon from "$lib/ActivityTypeIcon.svelte";
  import GitEventChips from "$lib/GitEventChips.svelte";
  import GitEventDetails from "$lib/GitEventDetails.svelte";
  import ActivityStatusMark from "$lib/ActivityStatusMark.svelte";
  import McpEventChips from "$lib/McpEventChips.svelte";
  import McpServerIcon from "$lib/McpServerIcon.svelte";
  import McpEventDetails from "$lib/McpEventDetails.svelte";
  import { mcpActivityInfo, mcpRunChips } from "$lib/mcpEvents";
  import { gitActivityInfo } from "$lib/gitEvents";
  import FileTypeIcon from "$lib/FileTypeIcon.svelte";
  import { displayFileChangePath, fileChangeKind, groupFilesByFolder, isPreviewableImage, normalizeFileChangePath } from "$lib/fileChanges";
  import ChangedImagePreview from "$lib/ChangedImagePreview.svelte";
  import { parseReviewDiff } from "$lib/reviewDiffs";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import RollingNumber from "$lib/RollingNumber.svelte";
  import { activityCategory, activityDisplayTitle, activityGroupSummary, activityPreview, activityRunFileDetail, activityRunFiles, activityRunTitle, groupConsecutiveTraceActivities, type ActivityCategory, type ActivityRun } from "$lib/activityPresentation";

  let { activities, language = "en", active = false, plain = false, workingDirectory, onOpenReview } = $props<{
    activities: SessionActivity[];
    language?: Language;
    active?: boolean;
    plain?: boolean;
    /** The agent's folder: files inside it are named relative to it. */
    workingDirectory?: string;
    onOpenReview?: (path: string) => void;
  }>();

  const summary = $derived(activityGroupSummary(activities, language));
  const summaryCategories: (ActivityCategory | "analysis")[] = $derived.by(() => {
    const categories = new Set<ActivityCategory | "analysis">();
    for (const activity of activities) {
      categories.add(activity.kind === "analysis" ? "analysis" : activityCategory(activity));
    }
    return [...categories].slice(0, 3);
  });
  const isWorking = $derived(active || activities.some(
    (activity: SessionActivity) => activity.status === "running",
  ));
  let visibleActivityLimit = $state(40);
  const hiddenActivityCount = $derived(Math.max(0, activities.length - visibleActivityLimit));
  const visibleRuns: ActivityRun[] = $derived.by(() => {
    const runs: ActivityRun[] = plain
      ? groupConsecutiveTraceActivities(activities)
      : activities.map((activity: SessionActivity) => ({ id: activity.id, category: activity.kind === "analysis" ? "analysis" : activityCategory(activity), activities: [activity] }));
    // Cut after grouping: a run that starts among the hidden events keeps its id, so new events do not draw it anew.
    let hidden = hiddenActivityCount;
    return runs.flatMap((run) => {
      const skipped = Math.min(hidden, run.activities.length);
      hidden -= skipped;
      return skipped === run.activities.length ? [] : [skipped ? { ...run, activities: run.activities.slice(skipped) } : run];
    });
  });
  // From the first event on, so the rail is already there when the next one arrives.
  const hasTimeline = $derived(visibleRuns.length > 0);
  let expanded = $state(true);
  let expandedRuns = $state<string[]>([]);
  let collapsedFileRuns = $state<string[]>([]);
  let selectedFileKey = $state("");
  let fileCardAbove = $state(false);
  let fileCardMaxHeight = $state(360);
  let initialized = false;
  let wasActive = false;
  let collapseTimer: ReturnType<typeof setTimeout> | undefined;
  /** Once the person opens or closes the list, new events stop moving it. */
  let userToggled = false;

  $effect(() => {
    const isActive = isWorking;
    clearTimeout(collapseTimer);
    if (!initialized) {
      expanded = isActive;
      initialized = true;
    } else if (userToggled) {
      // Left as the person set it.
    } else if (isActive) {
      expanded = true;
    } else if (wasActive) {
      // Subagents leave the group idle between reports; closing at once would flicker.
      collapseTimer = setTimeout(() => (expanded = false), 1200);
    }
    wasActive = isActive;
    return () => clearTimeout(collapseTimer);
  });

  function tr(english: string, portuguese: string) {
    return language === "pt-BR" ? portuguese : english;
  }

  function toggleRun(id: string) {
    expandedRuns = expandedRuns.includes(id)
      ? expandedRuns.filter((value) => value !== id)
      : [...expandedRuns, id];
  }

  function toggleFileRun(id: string) {
    collapsedFileRuns = collapsedFileRuns.includes(id)
      ? collapsedFileRuns.filter((value) => value !== id)
      : [...collapsedFileRuns, id];
  }

  /**
   * The files of a run as the rows of a tree: a folder, the files it shares, and files on their own. The rows stay
   * in one list so a file already on screen keeps its row when a second one of its folder arrives.
   */
  function fileTreeRows(paths: string[]) {
    const groups = groupFilesByFolder(paths, (path) => normalizeFileChangePath(path, workingDirectory), workingDirectory ? [workingDirectory] : []);
    return groups.flatMap(({ key, folder, files }, index) => {
      /** Another branch follows, so the main rail goes on. */
      const more = index < groups.length - 1;
      return [
        ...(folder ? [{ key, folder, path: "", name: "", nested: false, last: false, more }] : []),
        ...files.map(({ file, name }, position) => ({ key: file, folder: "", path: file, name, nested: Boolean(folder), last: position === files.length - 1, more })),
      ];
    });
  }

  /** What the floating card of an edited file shows: its own diff lines, or the raw detail when it is not a diff. */
  function fileCard(detail: string) {
    const lines = detail && /^(?:diff --git |--- |\*\*\* (?:Update|Add|Delete) File:)/m.test(detail) ? parseReviewDiff(detail).filter((line) => line.kind !== "meta") : [];
    return {
      lines,
      added: lines.filter((line) => line.kind === "added").length,
      removed: lines.filter((line) => line.kind === "removed").length,
    };
  }

  function openFileCard(event: MouseEvent, key: string) {
    if (selectedFileKey === key) {
      selectedFileKey = "";
      return;
    }
    const trigger = event.currentTarget as HTMLElement;
    const anchor = (trigger.closest(".file-node") ?? trigger).getBoundingClientRect();
    const chat = trigger.closest(".conversation")?.getBoundingClientRect();
    const composer = trigger.closest(".session-pane")?.querySelector(".composer")?.getBoundingClientRect();
    // Use the actual visible chat, including a resized composer or its usage banner.
    const top = (chat?.top ?? 0) + 8;
    const bottom = Math.min(chat?.bottom ?? window.innerHeight, composer?.top ?? window.innerHeight) - 8;
    const below = Math.max(0, bottom - anchor.bottom - 3);
    const above = Math.max(0, Math.min(anchor.top, bottom) - top - 3);
    fileCardAbove = below < 360 && above > below;
    fileCardMaxHeight = Math.min(360, fileCardAbove ? above : below);
    selectedFileKey = key;
  }

  function closeFileCard(event: PointerEvent) {
    if (!selectedFileKey) return;
    const node = (event.target as Element | null)?.closest?.("[data-file-key]");
    if (node?.getAttribute("data-file-key") !== selectedFileKey) selectedFileKey = "";
  }

  function motionDuration(duration: number) {
    return typeof window !== "undefined" && window.matchMedia("(prefers-reduced-motion: reduce)").matches ? 0 : duration;
  }

  // A row can be drawn anew when its run grows or the group reopens; only a row seen for the first time
  // in an active trace plays its arrival animation. Completed traces render immediately without blank gaps.
  const firstSeen = new Map<string, number>();
  function settled(id: string) {
    if (!isWorking) return true;
    const at = firstSeen.get(id);
    if (at === undefined) { firstSeen.set(id, Date.now()); return false; }
    return Date.now() - at > 700;
  }

  function runStatus(run: ActivityRun) {
    return run.activities.some((item) => item.status === "failed") ? "failed"
      : run.activities.some((item) => item.status === "running") ? "running"
      : run.activities.at(-1)?.status;
  }
</script>

<svelte:window onpointerdown={closeFileCard} onkeydown={(event) => { if (event.key === "Escape" && selectedFileKey) selectedFileKey = ""; }} />

<section class:active={isWorking} class:open={expanded} class:plain class:has-timeline={hasTimeline} class="activity-cluster">
  <button
    class="cluster-summary"
    type="button"
    aria-expanded={expanded}
    onclick={() => { userToggled = true; expanded = !expanded; }}
  >
    <span class="cluster-mark" aria-hidden="true">
      <span class="cluster-type-stack">
        {#each summaryCategories as category, index (category)}
          <span class="cluster-type-icon" data-category={category} style={`--icon-index:${index}`}>
            <ActivityTypeIcon {category} size={11} />
          </span>
        {/each}
      </span>
    </span>
    <strong>{summary}</strong>
    <small title={tr(`${activities.length} events`, `${activities.length} eventos`)} aria-label={tr(`${activities.length} events`, `${activities.length} eventos`)}>{activities.length}</small>
    <svg class="cluster-chevron" viewBox="0 0 20 20" aria-hidden="true"><path d="m6 8 4 4 4-4" /></svg>
  </button>
  {#if expanded}
    <div class="activity-list" in:slide={{ duration: motionDuration(190), easing: cubicOut }} out:slide={{ duration: motionDuration(140), easing: cubicOut }}>
      {#if hiddenActivityCount > 0}
        <button class="load-earlier-activities" type="button" onclick={() => (visibleActivityLimit += 40)}>
          {tr(`Show ${Math.min(40, hiddenActivityCount)} earlier events`, `Mostrar ${Math.min(40, hiddenActivityCount)} eventos anteriores`)}
        </button>
      {/if}
      {#each visibleRuns as run, index (run.id)}
        {@const activity = run.activities[0]}
        {@const preview = activityPreview(activity)}
        {@const gitInfo = run.category === "git" ? gitActivityInfo(activity) : null}
        {@const mcpInfo = run.category === "mcp" && run.activities.length === 1 ? mcpActivityInfo(activity, language) : null}
        {@const runFiles = plain ? activityRunFiles(run) : []}
        {#if plain && runFiles.length > 0}
          {@const status = runStatus(run)}
          <div
            class:failed={status === "failed"}
            class:interrupted={status === "interrupted"}
            class:running={status === "running"}
            class:waiting={status === "waiting"}
            class:open={!collapsedFileRuns.includes(run.id)}
            class:settled={settled(run.id)} class="activity-row file-tree-row"
            style={`--step-delay: ${Math.min(index, 4) * 22}ms`}
          >
            <button class="event-trigger" type="button" aria-expanded={!collapsedFileRuns.includes(run.id)} onclick={() => toggleFileRun(run.id)}>
              <span class="activity-status" aria-label={status}><ActivityStatusMark status={status} /></span>
              <span class="activity-type"><ActivityTypeIcon category={run.category === "read" ? "files-read" : run.category} /></span>
              <span class="activity-copy"><strong>{activityRunTitle(run, language)}</strong></span>
              <svg class="row-chevron" viewBox="0 0 20 20" aria-hidden="true"><path d="m6 8 4 4 4-4" /></svg>
            </button>
            {#if !collapsedFileRuns.includes(run.id)}
              <div class="file-tree" in:slide={{ duration: motionDuration(190), easing: cubicOut }} out:slide={{ duration: motionDuration(130), easing: cubicOut }}>
                <div class="file-tree-files" role="list">
                  {#each fileTreeRows(runFiles) as row, fileIndex (row.key)}
                    {#if row.folder}
                      <div class:more={row.more} class:settled={settled(`${run.id}:${row.key}`)} class="file-node folder-node" role="listitem" style={`--file-delay: ${Math.min(fileIndex, 6) * 30}ms`}>
                        <span class="folder-node-name" title={row.folder}><LumeIcon name="folder" size={13} /><span><bdi>{row.folder}</bdi></span></span>
                      </div>
                    {:else}
                      {@const path = row.path}
                      {@const detail = activityRunFileDetail(run, path)}
                      {@const fileKey = `${run.id}:${path}`}
                      {@const editRun = run.category === "edit"}
                      {@const card = editRun ? fileCard(detail) : { lines: [], added: 0, removed: 0 }}
                      {@const shownPath = normalizeFileChangePath(path, workingDirectory)}
                      {@const changeKind = editRun ? fileChangeKind(detail) : "edited"}
                      {@const image = editRun && isPreviewableImage(path)}
                      {@const opens = image || Boolean(detail) || (editRun && Boolean(onOpenReview))}
                      <div class:selected={selectedFileKey === fileKey} class:nested={row.nested} class:last={row.last} class:more={row.more} class:settled={settled(fileKey)} class="file-node" role="listitem" data-file-key={fileKey} style={`--file-delay: ${Math.min(fileIndex, 6) * 30}ms`}>
                        {#if row.nested}<i class="outer-rail" aria-hidden="true"></i>{/if}
                        <button class="file-node-trigger" type="button" title={shownPath} disabled={!opens} aria-expanded={opens ? selectedFileKey === fileKey : undefined} onclick={(event) => openFileCard(event, fileKey)}>
                          <span class="file-node-action">{run.category === "read" ? tr("Read", "Leu") : changeKind === "created" ? tr("Created", "Criou") : changeKind === "deleted" ? tr("Removed", "Removeu") : tr("Edited", "Editou")}</span>
                          <FileTypeIcon {path} />
                          <span class="file-node-name">{row.name}</span>
                          {#if card.added || card.removed}
                            {@const arriving = !settled(`${fileKey}:stats`)}
                            <span class:arriving class="file-node-stats"><b class="added"><RollingNumber value={card.added} prefix="+" {arriving} /></b><b class="removed"><RollingNumber value={card.removed} prefix="−" {arriving} /></b></span>
                          {/if}
                        </button>
                        {#if opens && selectedFileKey === fileKey}
                          <div class:above={fileCardAbove} class="file-card" style:--file-card-max-height={`${fileCardMaxHeight}px`} role="dialog" aria-label={path} in:fly={{ y: -4, duration: motionDuration(150), easing: cubicOut }} out:fade={{ duration: motionDuration(90) }}>
                            <header>
                              <FileTypeIcon {path} />
                              <strong title={path}>{shownPath}</strong>
                              {#if card.added || card.removed}<span class="file-card-stats"><b class="added"><RollingNumber value={card.added} prefix="+" /></b><b class="removed"><RollingNumber value={card.removed} prefix="−" /></b></span>{/if}
                              <button class="file-card-close" type="button" aria-label={tr("Close", "Fechar")} onclick={() => (selectedFileKey = "")}><LumeIcon name="close" size={12} /></button>
                            </header>
                            {#if image}
                              <ChangedImagePreview {path} name={displayFileChangePath(shownPath, workingDirectory ? [workingDirectory] : [])} kind={changeKind} {language} />
                            {:else if card.lines.length}
                              <div class="file-card-diff">
                                {#each card.lines as line, lineIndex (lineIndex)}
                                  <div class="diff-line kind-{line.kind}"><span class="num">{line.kind === "hunk" ? "" : line.newLine ?? line.oldLine ?? ""}</span><code>{line.kind === "hunk" ? line.content : `${line.kind === "added" ? "+" : line.kind === "removed" ? "−" : " "}${line.content}`}</code></div>
                                {/each}
                              </div>
                            {:else if detail}
                              <pre>{detail}</pre>
                            {:else}
                              <p class="file-card-empty">{tr("No diff was recorded for this change.", "Nenhum diff foi registrado para esta alteração.")}</p>
                            {/if}
                            {#if editRun && onOpenReview && !image}
                              <footer><button type="button" onclick={() => { selectedFileKey = ""; onOpenReview?.(path); }}><LumeIcon name="diff" size={13} />{tr("Open in review center", "Abrir na central de revisão")}</button></footer>
                            {/if}
                          </div>
                        {/if}
                      </div>
                    {/if}
                  {/each}
                </div>
              </div>
            {/if}
          </div>
        {:else if run.activities.length > 1}
          {@const status = runStatus(run)}
          {@const runMcp = run.category === "mcp" ? mcpActivityInfo(activity, language) : null}
          <div
            class:failed={status === "failed"}
            class:interrupted={status === "interrupted"}
            class:running={status === "running"}
            class:waiting={status === "waiting"}
            class:open={expandedRuns.includes(run.id)}
            class:settled={settled(run.id)} class="activity-row grouped-row"
            style={`--step-delay: ${Math.min(index, 4) * 22}ms`}
          >
            <button class="event-trigger" type="button" aria-expanded={expandedRuns.includes(run.id)} onclick={() => toggleRun(run.id)}>
              <span class="activity-status" aria-label={status}><ActivityStatusMark status={status} /></span>
              <span class="activity-type" class:mcp-type={run.category === "mcp"}>{#if runMcp}<McpServerIcon server={runMcp.server} label={runMcp.serverLabel} />{:else}<ActivityTypeIcon category={run.category} />{/if}</span>
              <span class="activity-copy">
                <strong>{activityRunTitle(run, language)}</strong>
                {#if run.category === "mcp"}<McpEventChips chips={mcpRunChips(run.activities, language)} serverLabel={runMcp?.serverLabel} {language} />{/if}
              </span>
              <svg class="row-chevron" viewBox="0 0 20 20" aria-hidden="true"><path d="m6 8 4 4 4-4" /></svg>
            </button>
            {#if expandedRuns.includes(run.id)}
            <div class="grouped-activity-details" in:slide={{ duration: motionDuration(180), easing: cubicOut }} out:slide={{ duration: motionDuration(120), easing: cubicOut }}>
              {#each run.activities as grouped, detailIndex (grouped.id)}
                {@const groupedMcp = run.category === "mcp" ? mcpActivityInfo(grouped, language) : null}
                <div class="grouped-activity-detail" class:mcp-line={Boolean(groupedMcp)}>
                  <span aria-hidden="true">{detailIndex + 1}</span>
                  {#if groupedMcp}
                    <details class="mcp-line-details">
                      <summary class="mcp-line-copy"><strong>{groupedMcp.presenter === "jira:transition" && groupedMcp.facts.key ? groupedMcp.facts.key : activityDisplayTitle(grouped, language)}</strong><McpEventChips chips={[...groupedMcp.chips, ...(groupedMcp.failed ? [{ label: language === "pt-BR" ? "Falhou" : "Failed", tone: "bad" as const }] : [])]} {language} /></summary>
                      <McpEventDetails info={groupedMcp} {language} />
                    </details>
                  {:else}
                    <pre>{grouped.detail || activityDisplayTitle(grouped, language)}</pre>
                  {/if}
                </div>
              {/each}
            </div>
            {/if}
          </div>
        {:else if activity.kind === "analysis"}
          <div
            class:failed={activity.status === "failed"}
            class:interrupted={activity.status === "interrupted"}
            class:running={activity.status === "running"}
            class:waiting={activity.status === "waiting"}
            class:settled={settled(run.id)} class="activity-row reasoning-row"
            style={`--step-delay: ${Math.min(index, 4) * 22}ms`}
          >
            <div class="reasoning-summary">
              <span class="activity-status" aria-label={activity.status}><ActivityStatusMark status={activity.status} /></span>
              <span class="activity-type"><ActivityTypeIcon category="analysis" /></span>
              <span class="activity-copy"><strong>{activityDisplayTitle(activity, language)}</strong></span>
            </div>
            {#if activity.detail}<p class="reasoning-text">{activity.detail}</p>{/if}
          </div>
        {:else if gitInfo}
          <details
            class:failed={activity.status === "failed" || gitInfo.result === "failed" || gitInfo.result === "conflict"}
            class:interrupted={activity.status === "interrupted"}
            class:running={activity.status === "running"}
            class:waiting={activity.status === "waiting"}
            class:settled={settled(run.id)} class="activity-row git-row"
            style={`--step-delay: ${Math.min(index, 4) * 22}ms`}
          >
            <summary>
              <span class="activity-status" aria-label={activity.status}><ActivityStatusMark status={activity.status} /></span>
              <span class="activity-type git-type"><ActivityTypeIcon category="git" /></span>
              <span class="activity-copy">
                <strong>{activityDisplayTitle(activity, language)}</strong>
                <GitEventChips info={gitInfo} {language} />
              </span>
              <svg class="row-chevron" viewBox="0 0 20 20" aria-hidden="true"><path d="m6 8 4 4 4-4" /></svg>
            </summary>
            <GitEventDetails info={gitInfo} {language} />
          </details>
        {:else if mcpInfo}
          <details
            class:failed={activity.status === "failed" || mcpInfo.failed}
            class:interrupted={activity.status === "interrupted"}
            class:running={activity.status === "running"}
            class:waiting={activity.status === "waiting"}
            class:settled={settled(run.id)} class="activity-row mcp-row"
            style={`--step-delay: ${Math.min(index, 4) * 22}ms`}
          >
            <summary>
              <span class="activity-status" aria-label={activity.status}><ActivityStatusMark status={mcpInfo.failed ? "failed" : activity.status} /></span>
              <span class="activity-type mcp-type"><McpServerIcon server={mcpInfo.server} label={mcpInfo.serverLabel} /></span>
              <span class="activity-copy">
                <strong>{activityDisplayTitle(activity, language)}</strong>
                <McpEventChips info={mcpInfo} {language} />
              </span>
              <svg class="row-chevron" viewBox="0 0 20 20" aria-hidden="true"><path d="m6 8 4 4 4-4" /></svg>
            </summary>
            <McpEventDetails info={mcpInfo} {language} />
          </details>
        {:else}
          <details
            class:failed={activity.status === "failed"}
            class:interrupted={activity.status === "interrupted"}
            class:running={activity.status === "running"}
            class:waiting={activity.status === "waiting"}
            class:settled={settled(run.id)} class="activity-row"
            style={`--step-delay: ${Math.min(index, 4) * 22}ms`}
          >
            <summary>
              <span class="activity-status" aria-label={activity.status}><ActivityStatusMark status={activity.status} /></span>
              <span class="activity-type"><ActivityTypeIcon category={activityCategory(activity)} /></span>
              <span class="activity-copy">
                <strong>{activityDisplayTitle(activity, language)}</strong>
                {#if !plain && preview}<code title={preview}>{preview}</code>{/if}
              </span>
              {#if activity.detail}<svg class="row-chevron" viewBox="0 0 20 20" aria-hidden="true"><path d="m6 8 4 4 4-4" /></svg>{/if}
            </summary>
            {#if activity.detail}<pre>{activity.detail}</pre>{/if}
          </details>
        {/if}
      {/each}
    </div>
  {/if}
</section>

<style>
  svg { width: 14px; height: 14px; fill: none; stroke: currentColor; stroke-width: 1.55; stroke-linecap: round; stroke-linejoin: round; }
  .activity-cluster { --activity-rail-x: 18px; --activity-rail-color: color-mix(in srgb, var(--workspace-accent, #428066) 23%, transparent); box-sizing: border-box; width: 100%; min-width: 0; max-width: 100%; overflow: hidden; border: 1px solid var(--workspace-line, rgba(65, 94, 80, .18)); border-radius: 10px; background: color-mix(in srgb, var(--workspace-subtle, #eef4f0) 62%, transparent); transition: border-color 80ms ease, background 80ms ease; }
  .activity-cluster.active { border-color: color-mix(in srgb, #4e91bf 24%, transparent); }
  .activity-cluster.plain, .activity-cluster.plain.active { border: 0; border-radius: 0; background: transparent; }
  .activity-cluster.plain .cluster-summary { padding-inline: 6px; border-radius: 7px; background: transparent; }
  .activity-cluster.plain .cluster-mark, .activity-cluster.plain .cluster-summary > small { background: transparent; }
  .activity-cluster.plain { --activity-rail-x: 16px; }
  .activity-cluster.plain .activity-row pre { border: 0; border-radius: 0; background: transparent; }
  .cluster-summary { width: 100%; min-height: var(--activity-summary-height, 39px); padding: 6px 8px; display: flex; align-items: center; gap: 8px; border: 0; color: var(--workspace-muted, #65776e); background: transparent; cursor: pointer; text-align: left; }
  .activity-row > summary::-webkit-details-marker { display: none; }
  .cluster-mark { width: max-content; min-width: 24px; height: 24px; display: flex; align-items: center; flex: 0 0 auto; border-radius: 7px; color: var(--workspace-accent, #428066); background: transparent; }
  .cluster-type-stack { display: flex; align-items: center; padding-left: 1px; isolation: isolate; }
  .cluster-type-icon { position: relative; z-index: calc(1 + var(--icon-index)); box-sizing: border-box; width: 18px; height: 18px; margin-left: -5px; display: grid; place-items: center; border: 1px solid color-mix(in srgb, var(--workspace-accent, #428066) 18%, var(--workspace-line, rgba(65, 94, 80, .18))); border-radius: 6px; color: var(--workspace-accent, #428066); background: var(--workspace-raised, #fff); animation: cluster-icon-arrive 220ms cubic-bezier(.16, 1, .3, 1) both; animation-delay: calc(var(--icon-index) * 24ms); }
  .cluster-type-icon:first-child { margin-left: 0; }
  .cluster-summary > strong { min-width: 0; flex: 1; overflow: hidden; font: 730 var(--chat-small-font-size, 10px)/1.35 var(--lume-font-ui, Inter, sans-serif); text-overflow: ellipsis; white-space: nowrap; }
  .cluster-summary > small { min-width: 17px; height: 17px; padding: 0 4px; display: grid; place-items: center; border-radius: 9px; color: #778980; background: rgba(76, 105, 91, .07); font: 700 var(--chat-tiny-font-size, 10px) var(--lume-font-ui, Inter, sans-serif); }
  .cluster-chevron, .row-chevron { flex: 0 0 auto; color: #89968f; transition: transform 140ms ease; }
  .activity-cluster.open .cluster-chevron, .activity-row[open] > summary .row-chevron, .grouped-row.open .row-chevron { transform: rotate(180deg); }
  .activity-list { position: relative; min-height: 0; height: auto; padding: 2px 9px 8px var(--activity-rail-x); display: flex; flex-direction: column; align-items: stretch; overflow: visible; }
  .has-timeline .activity-list::before { position: absolute; left: var(--activity-rail-x); top: calc((18px - var(--activity-summary-height, 39px)) / 2); width: 1px; height: calc((var(--activity-summary-height, 39px) - 18px) / 2 + 2px); background: var(--activity-rail-color); content: ""; pointer-events: none; }
  .load-earlier-activities { min-height: 27px; margin: 2px 4px 3px 0; border: 0; border-bottom: 1px solid rgba(75, 114, 94, .1); color: #778a80; background: transparent; font: 700 var(--chat-tiny-font-size, 10px) var(--lume-font-ui, Inter, sans-serif); cursor: pointer; text-align: left; }
  .load-earlier-activities:hover { color: #3f7f61; }
  .activity-row { position: relative; min-width: 0; min-height: var(--activity-row-height, 34px); height: auto; display: block; flex: 0 0 auto; overflow: visible; }
  .has-timeline .activity-row::before, .has-timeline .load-earlier-activities::before { position: absolute; top: 0; bottom: 0; left: 0; width: 1px; background: var(--activity-rail-color); content: ""; pointer-events: none; }
  /* The rail stops at the last event's mark and descends when the next one appears. */
  .has-timeline .activity-row::before { transform-origin: top; transition: bottom 340ms cubic-bezier(.16, 1, .3, 1); animation: rail-descend 280ms cubic-bezier(.16, 1, .3, 1) both; }
  .has-timeline .activity-row:last-child::before { bottom: calc(100% - var(--activity-row-height, 34px) / 2); }
  .has-timeline .activity-row.settled::before { animation: none; }
  /* Expanded file rows own their rail segments, so the endpoint follows the final file's height. */
  .has-timeline .file-tree-row:has(> .file-tree)::before { bottom: auto; height: calc(var(--activity-row-height, 34px) / 2); }
  .has-timeline .file-tree-row:has(> .file-tree) > .event-trigger { position: relative; }
  .has-timeline .file-tree-row:has(> .file-tree) > .event-trigger::after { position: absolute; top: calc(var(--activity-row-height, 34px) / 2); bottom: 0; left: 0; width: 1px; background: var(--activity-rail-color); content: ""; pointer-events: none; }
  .has-timeline .load-earlier-activities::before { top: -2px; bottom: -3px; }
  .load-earlier-activities { position: relative; padding-left: 16px; }
  .activity-row > summary, .reasoning-summary, .event-trigger { box-sizing: border-box; width: 100%; min-width: 0; min-height: var(--activity-row-height, 34px); height: auto; padding: 4px 2px 4px 16px; display: flex; align-items: center; gap: 8px; color: var(--workspace-muted, #61736a); list-style: none; }
  .activity-row > summary, .event-trigger { cursor: pointer; }
  .event-trigger { border: 0; background: transparent; text-align: left; }
  .activity-type { width: 15px; height: 15px; display: grid; place-items: center; flex: 0 0 auto; color: var(--workspace-accent, #428066); }
  .activity-copy { min-width: 0; flex: 1; display: grid; gap: 2px; }
  .git-row .activity-copy, .mcp-row .activity-copy { gap: 4px; }
  .mcp-type { color: #6b7bd6; }
  :global(.terminal-window.dark) .mcp-type, :global(.workspace.dark) .mcp-type { color: #8d9bf0; }
  .mcp-line { align-items: center; }
  .mcp-line-details { min-width: 0; flex: 1; }
  .mcp-line-copy { min-width: 0; display: flex; flex-wrap: wrap; align-items: center; gap: 4px 8px; list-style: none; cursor: pointer; }
  .mcp-line-copy::-webkit-details-marker { display: none; }
  .mcp-line-copy strong { color: var(--workspace-strong, #52665c); font: 650 var(--activity-detail-size, var(--chat-tiny-font-size, 10px))/1.4 var(--lume-font-code, "SFMono-Regular", Consolas, monospace); }
  .git-type { color: #cf673d; }
  :global(.terminal-window.dark) .git-type, :global(.workspace.dark) .git-type { color: #e48a62; }
  .activity-copy strong { overflow: hidden; color: var(--workspace-strong, #52665c); font: 700 var(--activity-title-size, var(--chat-small-font-size, 10px))/1.25 var(--lume-font-ui, Inter, sans-serif); text-overflow: ellipsis; white-space: nowrap; }
  .activity-copy code { overflow: hidden; color: var(--workspace-faint, #89958f); font: var(--activity-detail-size, var(--chat-tiny-font-size, 10px))/1.3 var(--lume-font-code, "SFMono-Regular", Consolas, monospace); text-overflow: ellipsis; white-space: nowrap; }
  .activity-status { position: absolute; z-index: 1; top: calc((var(--activity-row-height, 34px) - 16px) / 2); left: -8px; width: 16px; height: 16px; display: grid; place-items: center; border-radius: 50%; color: #4a956b; transition: color 320ms ease; background: var(--workspace-pane, #f8fbf9); }
  .activity-row.running .activity-status { color: #4e91bf; border-color: rgba(78, 145, 191, .3); }
  .activity-row.running .activity-copy strong { color: #4e7fa6; }
  .activity-row.failed .activity-status { color: #b85d59; border-color: rgba(184, 93, 89, .28); }
  .activity-row.waiting .activity-status { color: #c2943f; border-color: rgba(194, 148, 63, .28); }
  .activity-row.interrupted .activity-status { color: #839088; border-color: rgba(131, 144, 136, .25); }
  .activity-row pre { min-width: 0; max-width: calc(100% - 20px); max-height: 180px; margin: 0 0 8px 20px; padding: 7px 8px; overflow: auto; border: 1px solid var(--workspace-line, rgba(65, 94, 80, .12)); border-radius: 7px; color: var(--workspace-text, #4f6258); background: var(--workspace-pane, #eaf0ed); font: var(--chat-tiny-font-size, 10px)/1.5 var(--lume-font-code, "SFMono-Regular", Consolas, monospace); overflow-wrap: anywhere; white-space: pre-wrap; word-break: break-word; }
  .grouped-activity-details { min-width: 0; margin: 0 0 8px 17px; display: grid; gap: 5px; }
  .file-tree { min-width: 0; padding: 0 0 7px 17px; display: grid; gap: 1px; }
  .file-tree-files { min-width: 0; display: grid; gap: 1px; }
  .file-node { position: relative; min-width: 0; padding-left: 10px; color: var(--workspace-muted, #61736a); animation: file-node-arrive 280ms cubic-bezier(.16, 1, .3, 1) both; animation-delay: calc(var(--step-delay, 0ms) + 90ms + var(--file-delay, 0ms)); }
  .file-node::before { position: absolute; top: 0; left: -17px; width: 20px; height: 50%; border-bottom: 1px solid color-mix(in srgb, var(--workspace-accent, #428066) 23%, transparent); border-left: 1px solid color-mix(in srgb, var(--workspace-accent, #428066) 23%, transparent); border-bottom-left-radius: 6px; content: ""; }
  .has-timeline .file-node.more::after, .has-timeline .file-tree-row:not(:last-child) .file-node::after, .outer-rail { position: absolute; top: calc(50% - 6px); bottom: -1px; left: -17px; width: 1px; background: var(--activity-rail-color); content: ""; pointer-events: none; }
  /* The files of a folder hang from its icon; the main rail passes beside them when something follows. */
  .file-node.nested { padding-left: 32px; }
  .file-node.nested::before { top: -5px; left: 19px; width: 14px; height: calc(50% + 5px); }
  .has-timeline .file-tree-row .file-node.nested::after { left: 19px; background: color-mix(in srgb, var(--workspace-accent, #428066) 23%, transparent); }
  .has-timeline .file-tree-row .file-node.nested.last::after { content: none; }
  .outer-rail { top: 0; display: none; }
  .has-timeline .file-node.more > .outer-rail, .has-timeline .file-tree-row:not(:last-child) .outer-rail { display: block; }
  .has-timeline .file-tree-row:not(:last-child) .file-node:last-child::after, .file-node:last-child > .outer-rail { bottom: -7px; }
  .folder-node-name { min-width: 0; min-height: 26px; padding: 3px; display: flex; align-items: center; gap: 7px; color: var(--workspace-muted, #61736a); font: 650 var(--activity-detail-size, var(--chat-tiny-font-size, 10px))/1.3 var(--lume-font-code, "SFMono-Regular", Consolas, monospace); }
  .folder-node-name :global(.lume-icon) { flex: 0 0 auto; color: var(--workspace-accent, #428066); }
  /* A long path loses its start: the last folders are the ones that tell the groups apart. */
  .folder-node-name > span { min-width: 0; overflow: hidden; direction: rtl; text-align: left; text-overflow: ellipsis; white-space: nowrap; }
  .file-node-trigger { min-width: 0; min-height: 26px; padding: 3px; display: flex; align-items: center; gap: 7px; border: 0; border-radius: 6px; color: inherit; background: transparent; text-align: left; cursor: pointer; }
  .file-node-trigger:hover:not(:disabled), .file-node-trigger:focus-visible { color: var(--workspace-accent, #428066); background: var(--workspace-subtle, #eef4f0); }
  .file-node-trigger:disabled { cursor: default; }
  .file-node.selected { z-index: 6; }
  /* The group clips its own slide transitions; an open file card has to reach past it. */
  .activity-cluster:has(.file-card) { position: relative; z-index: 8; overflow: visible; }
  .activity-row:has(.file-card) { position: relative; z-index: 8; }
  /* Floats over the conversation under the file it belongs to, so opening it does not push the chat around. */
  .file-card { position: absolute; z-index: 6; top: calc(100% + 3px); left: 8px; max-height: var(--file-card-max-height, 360px); width: min(560px, calc(100cqw - 90px)); display: grid; grid-template-rows: auto minmax(0, 1fr) auto; overflow: hidden; border: 1px solid var(--workspace-menu-line, var(--workspace-line, rgba(65, 94, 80, .14))); border-radius: 11px; color: var(--workspace-text, #4f6258); background: linear-gradient(var(--workspace-raised, #fff), var(--workspace-raised, #fff)), var(--workspace-bg, #fff); box-shadow: 0 14px 36px var(--workspace-menu-shade, rgba(18, 36, 27, .18)), 0 2px 6px rgba(18, 36, 27, .08); }
  .file-card.above { top: auto; bottom: calc(100% + 3px); }
  .file-card header { min-width: 0; padding: 7px 7px 7px 10px; display: flex; align-items: center; gap: 7px; border-bottom: 1px solid var(--workspace-line, rgba(65, 94, 80, .12)); }
  .file-card header strong { min-width: 0; flex: 1; overflow: hidden; color: var(--workspace-strong, #52665c); font: 700 var(--activity-detail-size, var(--chat-tiny-font-size, 10px))/1.3 var(--lume-font-code, "SFMono-Regular", Consolas, monospace); text-overflow: ellipsis; white-space: nowrap; }
  .file-card-stats { display: flex; gap: 5px; font: 700 var(--activity-detail-size, var(--chat-tiny-font-size, 10px))/1 var(--lume-font-code, "SFMono-Regular", Consolas, monospace); }
  .file-card-stats .added, .file-node-stats .added { color: #3e9870; }
  .file-card-stats .removed, .file-node-stats .removed { color: #b36a68; }
  .file-node-stats { flex: 0 0 auto; display: flex; gap: 5px; font: 700 var(--activity-detail-size, var(--chat-tiny-font-size, 10px))/1 var(--lume-font-code, "SFMono-Regular", Consolas, monospace); font-variant-numeric: tabular-nums; }
  /* The file's row comes first, then its line counts, and only then do they roll. */
  .file-node-stats.arriving { animation: file-node-arrive 280ms cubic-bezier(.16, 1, .3, 1) 400ms both; }
  :global(.terminal-window.dark) .file-node-stats .added { color: #7fcca4; }
  :global(.terminal-window.dark) .file-node-stats .removed { color: #e09a98; }
  .file-card-close { width: 22px; height: 22px; padding: 0; display: grid; place-items: center; border: 0; border-radius: 6px; color: var(--workspace-muted, #61736a); background: transparent; cursor: pointer; }
  .file-card-close:hover { color: var(--workspace-strong, #52665c); background: var(--workspace-subtle, #eef4f0); }
  .file-card-diff { max-height: 300px; padding: 4px 0; overflow: auto; font: var(--activity-detail-size, var(--chat-tiny-font-size, 10px))/1.6 var(--lume-font-code, "SFMono-Regular", Consolas, monospace); scrollbar-width: thin; }
  .file-card .diff-line { min-width: max-content; display: grid; grid-template-columns: 34px minmax(0, 1fr); }
  .file-card .diff-line .num { padding-right: 8px; color: var(--workspace-faint, #89958f); text-align: right; user-select: none; }
  .file-card .diff-line code { padding: 0 10px 0 4px; white-space: pre; font: inherit; }
  .file-card .diff-line.kind-added { color: #2f7f5b; background: color-mix(in srgb, #4aa87a 11%, transparent); }
  .file-card .diff-line.kind-removed { color: #a85d5b; background: color-mix(in srgb, #c07170 10%, transparent); }
  .file-card .diff-line.kind-hunk { margin-top: 2px; color: var(--workspace-accent, #428066); background: color-mix(in srgb, var(--workspace-accent, #428066) 6%, transparent); }
  .file-card pre { max-width: none; max-height: 300px; margin: 0; border: 0; border-radius: 0; background: transparent; }
  .file-card-empty { margin: 0; padding: 12px 10px; color: var(--workspace-muted, #61736a); font: 600 var(--activity-detail-size, var(--chat-tiny-font-size, 10px))/1.4 var(--lume-font-ui, Inter, sans-serif); }
  .file-card footer { padding: 6px; display: flex; justify-content: flex-end; border-top: 1px solid var(--workspace-line, rgba(65, 94, 80, .12)); }
  .file-card footer button { height: 26px; padding: 0 10px; display: inline-flex; align-items: center; gap: 6px; border: 0; border-radius: 7px; color: var(--workspace-accent, #428066); background: var(--workspace-accent-soft, color-mix(in srgb, #428066 10%, transparent)); font: 700 var(--activity-detail-size, var(--chat-tiny-font-size, 10px))/1 var(--lume-font-ui, Inter, sans-serif); cursor: pointer; }
  .file-card footer button:hover { background: color-mix(in srgb, var(--workspace-accent, #428066) 16%, transparent); }
  :global(.terminal-window.dark) .file-card { box-shadow: 0 16px 40px rgba(0, 0, 0, .42), 0 2px 6px rgba(0, 0, 0, .2); }
  :global(.terminal-window.dark) .file-card .diff-line.kind-added { color: #7fcca4; }
  :global(.terminal-window.dark) .file-card .diff-line.kind-removed { color: #e09a98; }
  .file-node-action { flex: 0 0 auto; color: var(--workspace-muted, #61736a); font: 600 var(--activity-detail-size, var(--chat-tiny-font-size, 10px))/1.3 var(--lume-font-ui, Inter, sans-serif); }
  .file-node :global(.file-type-icon) { flex: 0 0 auto; }
  .file-node-name { min-width: 0; padding: 3px 6px; overflow: hidden; border-radius: 5px; color: var(--workspace-strong, #52665c); background: color-mix(in srgb, var(--workspace-subtle, #eef4f0) 75%, transparent); font: 650 var(--activity-detail-size, var(--chat-tiny-font-size, 10px))/1.3 var(--lume-font-code, "SFMono-Regular", Consolas, monospace); text-overflow: ellipsis; white-space: nowrap; }
  .grouped-activity-detail { min-width: 0; display: grid; grid-template-columns: 15px minmax(0, 1fr); align-items: start; gap: 5px; }
  .grouped-activity-detail > span { padding-top: 2px; color: var(--workspace-faint, #89958f); font: 650 var(--chat-tiny-font-size, 10px)/1.5 var(--lume-font-code, "SFMono-Regular", Consolas, monospace); font-variant-numeric: tabular-nums; }
  .grouped-activity-detail pre { max-width: 100%; max-height: 120px; margin: 0; padding: 0; border: 0; border-radius: 0; background: transparent; }
  .reasoning-row { padding-bottom: 8px; }
  .reasoning-text { max-width: 72ch; margin: -1px 8px 0 16px; padding: 0 0 0 8px; overflow-wrap: anywhere; color: var(--workspace-text, #4f6258); font: var(--activity-detail-size, var(--chat-small-font-size, 10px))/1.58 var(--lume-font-ui, Inter, sans-serif); white-space: pre-wrap; }
  :global(.terminal-window.dark) .activity-cluster { border-color: rgba(205, 222, 213, .075); background: rgba(218, 234, 226, .018); }
  :global(.terminal-window.dark) .activity-cluster.active { border-color: rgba(114, 184, 230, .18); }
  :global(.terminal-window.dark) .cluster-summary { color: #a1b3aa; }
  :global(.terminal-window.dark) .cluster-mark { color: var(--workspace-accent, #8bc5a8); }
  :global(.terminal-window.dark) .cluster-summary > small { color: #8fa198; background: rgba(205, 222, 213, .055); }
  :global(.terminal-window.dark) .activity-row { border-color: rgba(177, 207, 191, .1); }
  :global(.terminal-window.dark) .activity-row:last-child { border-left-color: transparent; }
  :global(.terminal-window.dark) .activity-status { background: var(--workspace-pane, #141d19); }
  :global(.terminal-window.dark) .activity-copy strong { color: #bccdc4; }
  :global(.terminal-window.dark) .activity-row.running .activity-copy strong { color: #72a9cf; }
  :global(.terminal-window.dark) .activity-copy code { color: #7f9188; }
  :global(.terminal-window.dark) .activity-row pre { color: #adbbb4; background: rgba(4, 12, 8, .18); }
  :global(.terminal-window.dark) .activity-cluster.plain, :global(.terminal-window.dark) .activity-cluster.plain.active { border: 0; background: transparent; }
  :global(.terminal-window.dark) .activity-cluster.plain .cluster-summary { background: transparent; }
  :global(.terminal-window.dark) .activity-cluster.plain .cluster-mark, :global(.terminal-window.dark) .activity-cluster.plain .cluster-summary > small, :global(.terminal-window.dark) .activity-cluster.plain .activity-row pre { background: transparent; }
  :global(.terminal-window.dark) .load-earlier-activities { color: #8fa198; border-color: rgba(177, 207, 191, .08); }
  :global(.terminal-window.dark) .load-earlier-activities:hover { color: #8bc5a8; }
  @keyframes step-arrive { from { opacity: 0; transform: translateY(5px); } }
  @keyframes rail-descend { from { transform: scaleY(0); } }
  @keyframes cluster-icon-arrive { from { opacity: 0; transform: translateX(-4px) scale(.92); } }
  @keyframes file-node-arrive { from { opacity: 0; transform: translateY(3px); } }
  /* The content arrives after the rail has come down to it, so the row's own line is never faded with it. */
  .activity-row > summary, .activity-row > .event-trigger, .activity-row > .reasoning-summary, .activity-row > .reasoning-text { animation: step-arrive 260ms cubic-bezier(.16, 1, .3, 1) both; animation-delay: calc(var(--step-delay) + 90ms); }
  .activity-row.settled > summary, .activity-row.settled > .event-trigger, .activity-row.settled > .reasoning-summary, .activity-row.settled > .reasoning-text, .file-node.settled { animation: none; }
  .activity-copy strong { transition: color 320ms ease; }
  /* Where the engine animates a details element, opening and closing a row glide. */
  .activity-cluster { interpolate-size: allow-keywords; }
  details.activity-row::details-content, .mcp-line-details::details-content { block-size: 0; overflow: clip; opacity: 0; transition: block-size 220ms cubic-bezier(.16, 1, .3, 1), opacity 180ms ease, content-visibility 220ms allow-discrete; }
  details.activity-row[open]::details-content, .mcp-line-details[open]::details-content { block-size: auto; opacity: 1; }
  @media (prefers-reduced-motion: reduce) {
    .activity-cluster, .cluster-chevron, .row-chevron { transition: none; }
    .cluster-type-icon { animation: none; }
    .activity-row > summary, .activity-row > .event-trigger, .activity-row > .reasoning-summary, .activity-row > .reasoning-text { animation: none; }
    .has-timeline .activity-row::before { animation: none; transition: none; }
    details.activity-row::details-content, .mcp-line-details::details-content { transition: none; }
    .file-node, .file-node-stats.arriving { animation: none; }
    .activity-row.running .activity-copy strong { color: #4e7fa6; }
    :global(.terminal-window.dark) .activity-row.running .activity-copy strong { color: #72a9cf; }
  }
</style>
