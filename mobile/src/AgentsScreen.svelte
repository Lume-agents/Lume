<script lang="ts">
  import { tick } from "svelte";
  import { flip } from "svelte/animate";
  import { fade, fly, slide } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import LumeMascot from "$lib/LumeMascot.svelte";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import BrandIcon from "$lib/BrandIcon.svelte";
  import ThreadAvatar from "$lib/ThreadAvatar.svelte";
  import { displayText } from "$lib/i18n";
  import { stripInternalAgentMetadata } from "$lib/markdown.js";
  import type { HubSession } from "$lib/hubProtocol";
  import { sessionName, type MobileClient } from "./client.svelte";

  let { client, onOpenChat }: { client: MobileClient; onOpenChat: (id: string) => void } = $props();

  type Filter = "all" | "active" | "attention" | "done";
  type GestureState = {
    sessionId: string;
    pointerId: number;
    startX: number;
    startY: number;
    lastX: number;
    lastY: number;
    baseSwipe: number;
    mode: "pending" | "scroll" | "swipe" | "drag";
    timer: ReturnType<typeof setTimeout> | null;
    crossedCommit: boolean;
  };

  const LONG_PRESS_MS = 320;
  const MOVE_SLOP_PX = 9;
  const SWIPE_OPEN_THRESHOLD = 46;
  const SWIPE_OPEN_SNAP = 96;
  const SWIPE_COMMIT_THRESHOLD = 112;
  const SWIPE_MAX = 148;

  let filter = $state<Filter>("all");
  let selectedComputerId = $state<string | null>(null);
  let computersSheetOpen = $state(false);
  let refreshing = $state(false);
  let listElement = $state<HTMLElement | null>(null);

  // Swipe-to-pin state
  let openSwipeId = $state<string | null>(null);
  let activeSwipeId = $state<string | null>(null);
  let activeSwipeOffset = $state(0);

  // Long-press drag-to-reorder state
  let draggingId = $state<string | null>(null);
  let dragTranslateY = $state(0);
  let dragOriginTop = 0;
  let dragPointerOffset = 0;
  let dragAutoScrollFrame = 0;
  let reorderingSwapLock = false;
  let suppressClickUntil = 0;
  let gesture: GestureState | null = null;

  const needsAttention = (session: HubSession) => Boolean(session.pendingPermission || session.pendingQuestion) || ["permission_required", "waiting_for_input", "failed"].includes(session.status);
  const computerFiltered = $derived(
    selectedComputerId && client.monitoredComputerIds.includes(selectedComputerId)
      ? client.orderedSessions.filter((session) => session.computerId === selectedComputerId)
      : client.orderedSessions,
  );
  const counts = $derived({
    all: computerFiltered.length,
    active: computerFiltered.filter((session) => session.status === "running").length,
    attention: computerFiltered.filter((session) => session.status === "permission_required" || Boolean(session.pendingQuestion)).length,
    done: computerFiltered.filter((session) => ["completed", "failed", "waiting_for_input"].includes(session.status)).length,
  });
  const visible = $derived(computerFiltered.filter((session) => filter === "all"
    || (filter === "active" && session.status === "running")
    || (filter === "attention" && (session.status === "permission_required" || session.pendingQuestion))
    || (filter === "done" && ["completed", "failed", "waiting_for_input"].includes(session.status))));
  const otherSavedAvailable = $derived(client.savedComputers.filter((item) => !item.revoked).length > 1);
  const visiblePinnedCount = $derived(visible.filter((session) => client.isSessionPinned(session.id)).length);
  const firstUnpinnedId = $derived(
    visiblePinnedCount > 0 ? visible.find((session) => !client.isSessionPinned(session.id))?.id ?? null : null,
  );

  // The mascot shows the most pressing state across all agents, like the Orb's capsule.
  const mascot = $derived.by(() => {
    const statuses = new Set(client.sessions.map((session) => session.status));
    for (const status of ["permission_required", "running", "failed", "completed", "waiting_for_input"] as const) if (statuses.has(status)) return status;
    return "idle" as const;
  });
  const active = $derived(client.sessions.filter((session) => session.status === "running").length);
  const showSkeleton = $derived(client.initialLoading && !client.sessions.length);
  const skeletonRows = [
    { title: "64%", meta: "46%", preview: "88%" },
    { title: "52%", meta: "38%", preview: "76%" },
    { title: "70%", meta: "50%", preview: "82%" },
    { title: "58%", meta: "42%", preview: "68%" },
  ];

  function haptic(ms = 10) {
    try { navigator.vibrate?.(ms); } catch { /* ignore unsupported browsers */ }
  }

  function rowSwipeOffset(sessionId: string): number {
    if (activeSwipeId === sessionId) return activeSwipeOffset;
    if (openSwipeId === sessionId) return SWIPE_OPEN_SNAP;
    return 0;
  }

  function rubberBandSwipe(raw: number): number {
    if (raw <= 0) return 0;
    if (raw <= SWIPE_COMMIT_THRESHOLD) return raw;
    const extra = raw - SWIPE_COMMIT_THRESHOLD;
    return Math.min(SWIPE_MAX, SWIPE_COMMIT_THRESHOLD + extra * 0.34);
  }

  function clearGestureTimer(current: GestureState | null) {
    if (current?.timer) {
      clearTimeout(current.timer);
      current.timer = null;
    }
  }

  function stopDragAutoScroll() {
    if (dragAutoScrollFrame) {
      cancelAnimationFrame(dragAutoScrollFrame);
      dragAutoScrollFrame = 0;
    }
  }

  function beginDrag(current: GestureState, rowElement: HTMLElement) {
    const rect = rowElement.getBoundingClientRect();
    current.mode = "drag";
    openSwipeId = null;
    activeSwipeId = null;
    activeSwipeOffset = 0;
    draggingId = current.sessionId;
    dragOriginTop = rect.top;
    dragPointerOffset = current.lastY - rect.top;
    dragTranslateY = 0;
    haptic(16);
    try { rowElement.setPointerCapture(current.pointerId); } catch { /* ignore */ }
    startDragAutoScroll();
  }

  function startDragAutoScroll() {
    stopDragAutoScroll();
    const step = () => {
      if (!gesture || gesture.mode !== "drag" || !listElement) {
        dragAutoScrollFrame = 0;
        return;
      }
      const bounds = listElement.getBoundingClientRect();
      const edge = 58;
      let delta = 0;
      if (gesture.lastY < bounds.top + edge) {
        delta = -Math.ceil(((bounds.top + edge - gesture.lastY) / edge) * 9);
      } else if (gesture.lastY > bounds.bottom - edge) {
        delta = Math.ceil(((gesture.lastY - (bounds.bottom - edge)) / edge) * 9);
      }
      if (delta !== 0) {
        const before = listElement.scrollTop;
        listElement.scrollTop += delta;
        const moved = listElement.scrollTop - before;
        if (moved !== 0) {
          dragOriginTop -= moved;
          updateDragPosition(gesture.lastY);
        }
      }
      dragAutoScrollFrame = requestAnimationFrame(step);
    };
    dragAutoScrollFrame = requestAnimationFrame(step);
  }

  function updateDragPosition(clientY: number) {
    if (!draggingId || !listElement) return;
    const desiredTop = clientY - dragPointerOffset;
    dragTranslateY = desiredTop - dragOriginTop;
    void maybeSwapDraggedRow(clientY);
  }

  async function maybeSwapDraggedRow(clientY: number) {
    if (!draggingId || !listElement || reorderingSwapLock) return;
    const draggedPinned = client.isSessionPinned(draggingId);
    const cards = Array.from(listElement.querySelectorAll<HTMLElement>("[data-agent-row]"));
    const draggedCard = cards.find((el) => el.dataset.agentRow === draggingId);
    if (!draggedCard) return;
    const draggedRect = draggedCard.getBoundingClientRect();
    const draggedCenter = draggedRect.top + draggedRect.height / 2;

    const currentIndex = visible.findIndex((item) => item.id === draggingId);
    if (currentIndex < 0) return;

    for (const card of cards) {
      const targetId = card.dataset.agentRow;
      if (!targetId || targetId === draggingId) continue;
      if (client.isSessionPinned(targetId) !== draggedPinned) continue;
      const targetIndex = visible.findIndex((item) => item.id === targetId);
      if (targetIndex < 0) continue;
      const rect = card.getBoundingClientRect();
      const midY = rect.top + rect.height / 2;
      const movingDown = targetIndex > currentIndex && draggedCenter > midY;
      const movingUp = targetIndex < currentIndex && draggedCenter < midY;
      if (!movingDown && !movingUp) continue;

      reorderingSwapLock = true;
      const prevVisualTop = draggedRect.top;
      client.reorderSession(draggingId, targetId);
      haptic(7);
      await tick();
      const nextCard = listElement?.querySelector<HTMLElement>(`[data-agent-row="${CSS.escape(draggingId)}"]`);
      if (nextCard) {
        // Re-anchor origin top so the lifted card stays glued under the finger after DOM reorder.
        const nextLayoutTop = nextCard.getBoundingClientRect().top - dragTranslateY;
        dragOriginTop = nextLayoutTop;
        dragTranslateY = (clientY - dragPointerOffset) - dragOriginTop;
        if (Math.abs((nextLayoutTop + dragTranslateY) - prevVisualTop) > 200) {
          dragTranslateY = prevVisualTop - nextLayoutTop;
        }
      }
      reorderingSwapLock = false;
      break;
    }
  }

  function handleRowPointerDown(event: PointerEvent, sessionId: string) {
    if (event.button !== 0) return;
    const target = event.target as HTMLElement | null;
    if (target?.closest(".permission, .swipe-action")) return;
    const rowElement = event.currentTarget as HTMLElement;

    if (openSwipeId && openSwipeId !== sessionId) {
      openSwipeId = null;
    }

    const baseSwipe = openSwipeId === sessionId ? SWIPE_OPEN_SNAP : 0;
    const current: GestureState = {
      sessionId,
      pointerId: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      lastX: event.clientX,
      lastY: event.clientY,
      baseSwipe,
      mode: "pending",
      timer: null,
      crossedCommit: false,
    };
    current.timer = setTimeout(() => {
      if (gesture === current && current.mode === "pending") {
        beginDrag(current, rowElement);
      }
    }, LONG_PRESS_MS);
    gesture = current;
  }

  function handleRowPointerMove(event: PointerEvent) {
    const current = gesture;
    if (!current || current.pointerId !== event.pointerId) return;
    current.lastX = event.clientX;
    current.lastY = event.clientY;
    const dx = event.clientX - current.startX;
    const dy = event.clientY - current.startY;

    if (current.mode === "pending") {
      if (Math.hypot(dx, dy) < MOVE_SLOP_PX) return;
      clearGestureTimer(current);
      if (Math.abs(dx) > Math.abs(dy) * 1.15 && (dx > 0 || current.baseSwipe > 0)) {
        current.mode = "swipe";
        activeSwipeId = current.sessionId;
        const rowElement = event.currentTarget as HTMLElement;
        try { rowElement.setPointerCapture(event.pointerId); } catch { /* ignore */ }
      } else {
        current.mode = "scroll";
        return;
      }
    }

    if (current.mode === "swipe") {
      event.preventDefault();
      const offset = rubberBandSwipe(current.baseSwipe + dx);
      activeSwipeOffset = offset;
      const crossed = offset >= SWIPE_COMMIT_THRESHOLD;
      if (crossed && !current.crossedCommit) {
        current.crossedCommit = true;
        haptic(10);
      } else if (!crossed && current.crossedCommit) {
        current.crossedCommit = false;
      }
      return;
    }

    if (current.mode === "drag") {
      event.preventDefault();
      updateDragPosition(event.clientY);
    }
  }

  function finishRowGesture(event: PointerEvent, cancelled = false) {
    const current = gesture;
    if (!current || current.pointerId !== event.pointerId) return;
    clearGestureTimer(current);
    stopDragAutoScroll();
    gesture = null;

    if (current.mode === "swipe") {
      suppressClickUntil = Date.now() + 260;
      const offset = activeSwipeOffset;
      activeSwipeId = null;
      activeSwipeOffset = 0;
      if (!cancelled && offset >= SWIPE_COMMIT_THRESHOLD) {
        openSwipeId = null;
        togglePinWithFeedback(current.sessionId);
      } else if (!cancelled && offset >= SWIPE_OPEN_THRESHOLD) {
        openSwipeId = current.sessionId;
      } else {
        openSwipeId = null;
      }
      return;
    }

    if (current.mode === "drag") {
      suppressClickUntil = Date.now() + 280;
      draggingId = null;
      dragTranslateY = 0;
      return;
    }
  }

  function togglePinWithFeedback(sessionId: string) {
    openSwipeId = null;
    const pinned = client.togglePinSession(sessionId);
    haptic(10);
    const session = client.sessions.find((item) => item.id === sessionId);
    const name = session ? sessionName(session) : client.tr("Chat", "Chat");
    client.showBanner(
      pinned
        ? client.tr(`Pinned ${name}`, `${name} fixado no topo`)
        : client.tr(`Unpinned ${name}`, `${name} desafixado`),
      "info",
      "pin",
    );
  }

  function handleSummaryClick(sessionId: string) {
    if (Date.now() < suppressClickUntil) return;
    if (openSwipeId === sessionId) {
      openSwipeId = null;
      return;
    }
    if (openSwipeId) {
      openSwipeId = null;
    }
    onOpenChat(sessionId);
  }

  function directory(session: HubSession) {
    if (session.source === "web") return session.agentLabel;
    const path = session.workingDirectory?.trim().replace(/[\\/]+$/, "");
    return path?.split(/[\\/]/).pop() || session.project?.trim() || session.agentLabel;
  }

  function source(session: HubSession) {
    if (session.source === "web") return ({ chrome: "Chrome", edge: "Edge", brave: "Brave" } as Record<string, string>)[session.sourceApp ?? ""] ?? "Web";
    return ({ cli: "CLI", vscode: "VS Code", desktop: "Lume" } as Record<string, string>)[session.source] ?? session.source;
  }

  function sourceIcon(session: HubSession) {
    if (session.source === "vscode") return "vscode" as const;
    if (session.source === "web") return (session.sourceApp ?? "browsers") as never;
    return "terminal" as const;
  }

  function permissionLabel(action: string) {
    return ({ allow_once: client.tr("Allow once", "Permitir uma vez"), allow_session: client.tr("Allow for session", "Permitir na sessão"), deny: client.tr("Deny", "Negar") } as Record<string, string>)[action] ?? action;
  }

  async function refresh() {
    refreshing = true;
    await client.refresh();
    refreshing = false;
  }
</script>

<section class="screen">
  <header class="top">
    <span class="mascot"><LumeMascot status={showSkeleton ? "running" : mascot} size={38} awake={showSkeleton || client.sessions.length > 0} /></span>
    <span class="brand">
      <strong>Lume</strong>
      <small>
        {#if showSkeleton}
          {client.tr("Syncing agents…", "Sincronizando agentes…")}
        {:else}
          {active === 1 ? client.tr("1 active agent", "1 agente ativo") : client.tr(`${active} active agents`, `${active} agentes ativos`)}{#if client.multiComputer} · {client.monitoredComputerIds.length} PCs{/if}
        {/if}
      </small>
    </span>
    <button
      class="connection {client.aggregateConnection.state}"
      class:clickable={otherSavedAvailable}
      type="button"
      onclick={() => { if (otherSavedAvailable) computersSheetOpen = true; }}
      aria-label={otherSavedAvailable ? client.tr("Manage monitored computers", "Gerenciar computadores monitorados") : client.aggregateConnection.label}
    >
      {#if client.aggregateConnection.state === "connecting"}<span class="conn-spin" aria-hidden="true"></span>{:else}<i></i>{/if}
      <span>{client.aggregateConnection.label}</span>
    </button>
    <button class:spinning={refreshing || client.aggregateConnection.state === "connecting"} class="icon" type="button" aria-label={client.tr("Refresh", "Atualizar")} onclick={() => void refresh()}><LumeIcon name="refresh" size={18} /></button>
  </header>

  {#if client.multiComputer || otherSavedAvailable}
    <div class="pc-strip" role="group" aria-label={client.tr("Monitored computers", "Computadores monitorados")}>
      {#if client.multiComputer}
        <button class:on={selectedComputerId === null} class="pc-pill" type="button" onclick={() => { openSwipeId = null; selectedComputerId = null; }}>
          <span>{client.tr("All PCs", "Todos os PCs")}</span>
          <small>{client.orderedSessions.length}</small>
        </button>
        {#each client.computerStates as pc (pc.id)}
          <button
            class:on={selectedComputerId === pc.id}
            class="pc-pill"
            type="button"
            onclick={() => { openSwipeId = null; selectedComputerId = selectedComputerId === pc.id ? null : pc.id; }}
          >
            <i class="pc-dot {pc.status}" aria-hidden="true"></i>
            <span class="pc-name">{pc.name}</span>
            {#if pc.activeCount > 0}
              <small class="pc-active">{pc.activeCount}</small>
            {/if}
          </button>
        {/each}
      {/if}
      <button class="pc-pill manage" type="button" onclick={() => (computersSheetOpen = true)}>
        <LumeIcon name="server" size={12} />
        <span>{client.multiComputer ? client.tr("PCs", "PCs") : client.tr("Monitor 2+ PCs", "Monitorar + PCs")}</span>
      </button>
    </div>
  {/if}

  <div class="filters" role="group" aria-label={client.tr("Filter agents", "Filtrar agentes")}>
    {#each [["all", client.tr("All", "Todos")], ["active", client.tr("Active", "Ativos")], ["attention", client.tr("Attention", "Atenção")], ["done", client.tr("Done", "Concluídos")]] as [value, label] (value)}
      <button class:on={filter === value} type="button" onclick={() => { openSwipeId = null; filter = value as Filter; }}>{label}{#if counts[value as Filter]}<small>{counts[value as Filter]}</small>{/if}</button>
    {/each}
  </div>

  {#if client.connection.state === "connecting" && !showSkeleton}
    <div class="sync-strip" transition:slide={{ duration: 200, easing: cubicOut }}>
      <span class="conn-spin" aria-hidden="true"></span>
      <span>{client.hasRelay ? client.tr("Connecting via encrypted Relay…", "Conectando via Relay criptografado…") : client.tr("Syncing with your computer…", "Sincronizando com o computador…")}</span>
    </div>
  {/if}

  <div class="list" class:dragging-list={Boolean(draggingId)} bind:this={listElement}>
    {#if showSkeleton}
      <div class="skeleton-list" aria-busy="true" aria-label={client.tr("Loading agents", "Carregando agentes")} in:fade={{ duration: 160 }}>
        {#each skeletonRows as item, index (index)}
          <div class="row skeleton-row" style:--delay={`${index * 60}ms`}>
            <div class="skeleton-head">
              <div class="skel skel-circle skel-avatar"></div>
              <div class="skeleton-copy">
                <div class="skel skel-title" style:width={item.title}></div>
                <div class="skel skel-meta" style:width={item.meta}></div>
                <div class="skel skel-pill skel-status"></div>
              </div>
            </div>
            <div class="skel skel-preview" style:width={item.preview}></div>
          </div>
        {/each}
      </div>
    {:else}
      {#if visiblePinnedCount > 0}
        <div class="section-caption" transition:fade={{ duration: 150 }}>
          <LumeIcon name="pin" size={11} />
          <span>{client.tr("Pinned", "Fixados")}</span>
        </div>
      {/if}
      {#each visible as session (session.id)}
        {@const reply = stripInternalAgentMetadata(session.lastResponse ?? "")}
        {@const pinned = client.isSessionPinned(session.id)}
        {@const swipeX = rowSwipeOffset(session.id)}
        {@const isSwiping = activeSwipeId === session.id}
        {@const isDragging = draggingId === session.id}
        {@const readyCommit = isSwiping && swipeX >= SWIPE_COMMIT_THRESHOLD}
        <div
          class="row-shell"
          class:is-swiping={isSwiping}
          class:is-dragging={isDragging}
          class:pin-divider={session.id === firstUnpinnedId}
          role="listitem"
          data-agent-row={session.id}
          style:transform={isDragging ? `translate3d(0, ${dragTranslateY}px, 0) scale(1.022)` : undefined}
          in:fade={{ duration: 180 }}
          animate:flip={{ duration: draggingId ? 170 : 240, easing: cubicOut }}
          onpointerdown={(event) => handleRowPointerDown(event, session.id)}
          onpointermove={handleRowPointerMove}
          onpointerup={(event) => finishRowGesture(event, false)}
          onpointercancel={(event) => finishRowGesture(event, true)}
          oncontextmenu={(event) => { if (draggingId === session.id || gesture?.sessionId === session.id) event.preventDefault(); }}
        >
          {#if swipeX > 0}
            <div class="swipe-tray" class:unpin={pinned} class:commit={readyCommit} aria-hidden={swipeX < 24}>
              <button
                class="swipe-action"
                type="button"
                tabindex={openSwipeId === session.id ? 0 : -1}
                onclick={(event) => { event.stopPropagation(); togglePinWithFeedback(session.id); }}
              >
                <span class="swipe-icon"><LumeIcon name={pinned ? "pin-off" : "pin"} size={18} /></span>
                <span>{pinned ? client.tr("Unpin", "Desafixar") : client.tr("Pin", "Fixar")}</span>
              </button>
            </div>
          {/if}
          <article
            class:attention={needsAttention(session)}
            class:pinned
            class:swiping={isSwiping}
            class:dragging={isDragging}
            class:moved={swipeX > 0 || isDragging}
            class="row"
            style:transform={swipeX > 0 ? `translate3d(${swipeX}px, 0, 0)` : undefined}
          >
            <button class="summary" type="button" onclick={() => handleSummaryClick(session.id)}>
              <ThreadAvatar seed={session.nativeSessionId || session.sessionName || session.id} label={sessionName(session)} size={42} />
              <span class="copy">
                <span class="title-row">
                  <strong>{sessionName(session)}</strong>
                  {#if pinned}
                    <span class="pin-badge" title={client.tr("Pinned", "Fixado")}><LumeIcon name="pin" size={10} /></span>
                  {/if}
                  {#if client.multiComputer && session.computerName}
                    <span class="pc-chip"><LumeIcon name="server" size={10} /><span>{session.computerName}</span></span>
                  {/if}
                  {#if session.controlOrigin === "external"}<span class="source"><BrandIcon name={sourceIcon(session)} size={10} />{source(session)}</span>{/if}
                </span>
                <span class="project"><BrandIcon name={session.agent} size={12} /><span>{directory(session)}</span></span>
                <span class="status status-{session.status}">
                  {#if session.status === "running"}<span class="dots" aria-hidden="true"><i></i><i></i><i></i></span>{:else}<i></i>{/if}
                  {session.pendingQuestion ? client.tr("Question waiting", "Pergunta esperando") : displayText(client.language, session.statusLabel)}
                </span>
              </span>
              {#if isDragging}
                <span class="drag-indicator" aria-hidden="true"><LumeIcon name="grip" size={16} /></span>
              {:else}
                <LumeIcon name="arrow-right" size={16} />
              {/if}
            </button>
            {#if session.pendingPermission}
              <div class="permission">
                <strong>{displayText(client.language, session.pendingPermission.summary)}</strong>
                <code>{session.pendingPermission.resource}</code>
                {#if client.canApprove(session)}
                  <div class="actions">
                    {#each session.permissionProfile?.availableActions ?? ["allow_once", "deny"] as action (action)}
                      <button class:deny={action === "deny"} type="button" onclick={() => void client.resolvePermission(session, action)}>{permissionLabel(action)}</button>
                    {/each}
                  </div>
                {/if}
              </div>
            {:else if reply && session.status !== "running"}
              <p class="reply">{reply}</p>
            {/if}
          </article>
        </div>
      {:else}
        <div class="empty" in:fade={{ duration: 200 }}>
          <LumeMascot status="idle" size={56} />
          {#if client.sessions.length}
            <strong>{client.tr("Nothing in this view", "Nada nesta visualização")}</strong>
            <p>{client.tr("Try another filter.", "Tente outro filtro.")}</p>
          {:else}
            <strong>{client.tr("No agents are open", "Nenhum agente aberto")}</strong>
            <p>{client.tr("Start an agent on your computer. Lume will bring it here automatically.", "Abra um agente no computador. O Lume traz ele para cá automaticamente.")}</p>
          {/if}
        </div>
      {/each}
    {/if}
  </div>

  {#if computersSheetOpen}
    <div
      class="sheet-backdrop"
      role="presentation"
      transition:fade={{ duration: 160 }}
      onclick={(event) => { if (event.target === event.currentTarget) computersSheetOpen = false; }}
    >
      <div class="sheet-card" role="dialog" aria-modal="true" aria-label={client.tr("Monitored computers", "Computadores monitorados")} transition:fly={{ y: 36, duration: 220, easing: cubicOut }}>
        <div class="sheet-head">
          <div>
            <strong>{client.tr("Monitored computers", "Computadores monitorados")}</strong>
            <small>{client.tr("Watch agents from multiple computers together", "Acompanhe agentes de vários PCs ao mesmo tempo")}</small>
          </div>
          <button class="sheet-close" type="button" aria-label={client.tr("Close", "Fechar")} onclick={() => (computersSheetOpen = false)}>
            <LumeIcon name="close" size={16} />
          </button>
        </div>
        <div class="sheet-list">
          {#each client.savedComputers.filter((item) => !item.revoked) as computer (computer.id)}
            {@const monitored = client.isComputerMonitored(computer.id)}
            {@const runtime = client.computerStates.find((item) => item.id === computer.id)}
            <button
              class="sheet-pc-row"
              class:on={monitored}
              type="button"
              onclick={() => void client.toggleMonitoredComputer(computer.id)}
            >
              <span class="sheet-pc-info">
                <span class="sheet-pc-title">
                  <i class="pc-dot {runtime?.status ?? 'idle'}" aria-hidden="true"></i>
                  <strong>{computer.name}</strong>
                </span>
                <small>
                  {#if monitored}
                    {runtime?.label ?? client.tr("Connecting…", "Conectando…")}{#if runtime && runtime.sessionCount > 0} · {runtime.sessionCount} {runtime.sessionCount === 1 ? "chat" : "chats"}{/if}
                  {:else}
                    {client.tr("Tap to monitor simultaneously", "Toque para monitorar junto")}
                  {/if}
                </small>
              </span>
              <i class:on={monitored} class="sheet-switch"></i>
            </button>
          {/each}
        </div>
        <div class="sheet-footer">
          <button class="sheet-add" type="button" onclick={() => { computersSheetOpen = false; void client.startPairingAnotherComputer(); }}>
            <LumeIcon name="plus" size={15} />
            <span>{client.tr("Pair another computer", "Parear outro computador")}</span>
          </button>
        </div>
      </div>
    </div>
  {/if}
</section>

<style>
  .screen { min-height: 0; display: flex; flex-direction: column; }
  .top { flex: 0 0 auto; padding: calc(var(--safe-top) + 12px) 16px 10px; display: flex; align-items: center; gap: 10px; }
  .brand { min-width: 0; flex: 1; display: grid; }
  .brand strong { color: var(--workspace-strong); font-size: 20px; font-weight: 760; letter-spacing: -.02em; }
  .brand small { color: var(--workspace-muted); font-size: 12.5px; }
  .connection { height: 28px; max-width: 165px; padding: 0 10px; display: inline-flex; align-items: center; gap: 6px; border: 1px solid var(--workspace-line); border-radius: 999px; color: var(--workspace-muted); background: var(--mobile-card); font-size: 12px; font-weight: 650; transition: border-color 220ms ease, color 220ms ease, background-color 220ms ease; }
  .connection.clickable { cursor: pointer; }
  .pc-strip { flex: 0 0 auto; padding: 0 16px 8px; display: flex; align-items: center; gap: 6px; overflow-x: auto; scrollbar-width: none; }
  .pc-pill { height: 32px; padding: 0 11px; display: inline-flex; align-items: center; gap: 6px; flex: 0 0 auto; border: 1px solid var(--workspace-line); border-radius: 999px; color: var(--workspace-muted); background: var(--mobile-card); font-size: 12px; font-weight: 660; max-width: 170px; }
  .pc-pill.on { border-color: color-mix(in srgb, var(--workspace-accent) 48%, var(--workspace-line)); color: var(--workspace-accent); background: var(--workspace-accent-soft); }
  .pc-pill.manage { border-style: dashed; color: var(--workspace-strong); background: var(--workspace-subtle); }
  .pc-name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .pc-pill small { color: var(--workspace-faint); font-size: 11px; }
  .pc-pill small.pc-active { padding: 1px 5px; border-radius: 999px; color: #6ea6d6; background: rgba(110, 166, 214, .16); font-weight: 740; }
  .pc-dot { width: 7px; height: 7px; flex: 0 0 auto; border-radius: 50%; background: var(--workspace-faint); }
  .pc-dot.online { background: #4fb37f; box-shadow: 0 0 0 2px rgba(79, 179, 127, .2); }
  .pc-dot.connecting { background: #6ea6d6; }
  .pc-dot.offline { background: #d28a4b; }
  .pc-chip { display: inline-flex; align-items: center; gap: 4px; max-width: 130px; padding: 2px 7px; border-radius: 999px; color: var(--workspace-accent); background: var(--workspace-accent-soft); font-size: 10.5px; font-weight: 720; }
  .pc-chip span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sheet-backdrop { position: fixed; inset: 0; z-index: 40; display: grid; align-items: end; background: rgba(0, 0, 0, .48); backdrop-filter: blur(4px); }
  .sheet-card { padding: 16px 16px calc(var(--safe-bottom, 0px) + 18px); display: grid; gap: 12px; border-top: 1px solid var(--workspace-line); border-radius: 22px 22px 0 0; background: var(--workspace-bg); box-shadow: 0 -16px 40px rgba(0, 0, 0, .38); max-height: 76vh; }
  .sheet-head { display: flex; align-items: flex-start; justify-content: space-between; gap: 12px; }
  .sheet-head strong { display: block; color: var(--workspace-strong); font-size: 16px; font-weight: 740; }
  .sheet-head small { color: var(--workspace-muted); font-size: 12.5px; }
  .sheet-close { width: 34px; height: 34px; display: grid; place-items: center; flex: 0 0 auto; border: 0; border-radius: 10px; color: var(--workspace-muted); background: var(--workspace-subtle); }
  .sheet-list { display: grid; gap: 8px; overflow-y: auto; max-height: 46vh; }
  .sheet-pc-row { width: 100%; padding: 12px 13px; display: flex; align-items: center; justify-content: space-between; gap: 12px; border: 1px solid var(--workspace-line); border-radius: 15px; background: var(--workspace-raised); text-align: left; }
  .sheet-pc-row.on { border-color: color-mix(in srgb, var(--workspace-accent) 44%, var(--workspace-line)); background: color-mix(in srgb, var(--workspace-accent) 6%, var(--workspace-raised)); }
  .sheet-pc-info { min-width: 0; display: grid; gap: 2px; }
  .sheet-pc-title { display: flex; align-items: center; gap: 7px; }
  .sheet-pc-title strong { color: var(--workspace-strong); font-size: 14.5px; font-weight: 700; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sheet-pc-info small { color: var(--workspace-muted); font-size: 12px; }
  .sheet-switch { position: relative; width: 44px; height: 26px; flex: 0 0 auto; border-radius: 999px; background: color-mix(in srgb, var(--workspace-muted) 35%, transparent); transition: background 200ms var(--ease-ios); }
  .sheet-switch::after { position: absolute; top: 3px; left: 3px; width: 20px; height: 20px; border-radius: 50%; background: #fff; box-shadow: 0 1px 4px rgba(0, 0, 0, .28); content: ""; transition: transform 220ms var(--ease-spring); }
  .sheet-switch.on { background: var(--workspace-accent); }
  .sheet-switch.on::after { transform: translateX(18px); }
  .sheet-footer { display: grid; }
  .sheet-add { height: 44px; display: inline-flex; align-items: center; justify-content: center; gap: 7px; border: 1px solid var(--workspace-line); border-radius: 13px; color: var(--workspace-strong); background: var(--workspace-subtle); font-size: 13.5px; font-weight: 700; }
  .connection span:last-child { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .connection i { width: 7px; height: 7px; flex: 0 0 auto; border-radius: 50%; background: var(--workspace-faint); }
  .connection.online i { background: #4fb37f; box-shadow: 0 0 0 3px rgba(79, 179, 127, .18); }
  .connection.connecting { border-color: color-mix(in srgb, var(--workspace-accent) 42%, var(--workspace-line)); color: var(--workspace-accent); background: var(--workspace-accent-soft); }
  .connection.offline i { background: #d28a4b; }
  .conn-spin { width: 11px; height: 11px; flex: 0 0 auto; border: 2px solid color-mix(in srgb, currentColor 28%, transparent); border-top-color: currentColor; border-radius: 50%; animation: spin 760ms linear infinite; }
  .icon { width: 40px; height: 40px; display: grid; place-items: center; border: 0; border-radius: 12px; color: var(--workspace-muted); background: var(--mobile-card); }
  .icon.spinning :global(svg) { animation: spin 780ms linear infinite; }
  .filters { flex: 0 0 auto; padding: 0 16px 10px; display: flex; gap: 6px; overflow-x: auto; scrollbar-width: none; }
  .filters button { height: 38px; padding: 0 13px; display: inline-flex; align-items: center; gap: 6px; flex: 0 0 auto; border: 1px solid var(--workspace-line); border-radius: 999px; color: var(--workspace-muted); background: var(--mobile-quiet); font-size: 13px; font-weight: 650; }
  .filters button.on { border-color: color-mix(in srgb, var(--workspace-accent) 45%, var(--workspace-line)); color: var(--workspace-accent); background: var(--workspace-accent-soft); }
  .filters small { color: var(--workspace-faint); font-size: 11.5px; }
  .sync-strip { flex: 0 0 auto; margin: 0 14px 8px; padding: 8px 12px; display: flex; align-items: center; gap: 8px; border: 1px solid color-mix(in srgb, var(--workspace-accent) 30%, var(--workspace-line)); border-radius: 12px; color: var(--workspace-accent); background: color-mix(in srgb, var(--workspace-accent-soft) 75%, var(--workspace-raised)); font-size: 12.5px; font-weight: 640; }
  .list { min-height: 0; flex: 1 1 auto; padding: 2px 12px 18px; overflow-y: auto; overscroll-behavior: contain; }
  .list.dragging-list { touch-action: none; user-select: none; -webkit-user-select: none; }
  .section-caption { margin: 2px 6px 6px; display: inline-flex; align-items: center; gap: 5px; color: var(--workspace-accent); font-size: 13px; font-weight: 700; }
  .skeleton-list { display: grid; gap: 8px; }
  .skeleton-row { padding: 13px 14px; display: grid; gap: 11px; border: 1px solid color-mix(in srgb, var(--workspace-line) 70%, transparent); }
  .skeleton-row .skel::after { animation-delay: var(--delay, 0ms); }
  .skeleton-head { display: flex; align-items: center; gap: 12px; }
  .skel-avatar { width: 42px; height: 42px; flex: 0 0 auto; }
  .skeleton-copy { min-width: 0; flex: 1; display: grid; gap: 7px; }
  .skel-title { height: 14px; border-radius: 7px; }
  .skel-meta { height: 11px; border-radius: 6px; }
  .skel-status { width: 84px; height: 10px; }
  .skel-preview { height: 11px; margin-left: 54px; border-radius: 6px; }

  .row-shell { position: relative; margin-bottom: 8px; border-radius: 18px; overflow: hidden; touch-action: pan-y; user-select: none; -webkit-user-select: none; -webkit-touch-callout: none; }
  .row-shell.pin-divider { margin-top: 14px; }
  .row-shell.pin-divider::before { position: absolute; top: -8px; right: 12px; left: 12px; height: 1px; background: color-mix(in srgb, var(--workspace-line) 70%, transparent); content: ""; pointer-events: none; }
  .row-shell.is-swiping { touch-action: none; }
  .row-shell.is-dragging { position: relative; z-index: 25; overflow: visible; touch-action: none; will-change: transform; }

  .swipe-tray { position: absolute; inset: 0; display: flex; align-items: stretch; justify-content: flex-start; border-radius: 18px; background: linear-gradient(90deg, var(--workspace-accent), color-mix(in srgb, var(--workspace-accent) 82%, #1d2621)); color: #fff; transition: background-color 160ms ease; }
  .swipe-tray.unpin { background: linear-gradient(90deg, color-mix(in srgb, var(--workspace-muted) 88%, #1d2621), color-mix(in srgb, var(--workspace-subtle) 85%, #1d2621)); color: var(--workspace-strong); }
  .swipe-action { width: 96px; padding: 0 10px; display: grid; align-content: center; justify-items: center; gap: 4px; border: 0; color: inherit; background: transparent; font-size: 11.5px; font-weight: 740; }
  .swipe-icon { display: grid; place-items: center; transition: transform 180ms var(--ease-spring); }
  .swipe-tray.commit .swipe-icon { transform: scale(1.22); }

  .row { position: relative; z-index: 1; border: 1px solid color-mix(in srgb, var(--workspace-line) 65%, transparent); border-radius: 18px; background: var(--mobile-card); box-shadow: 0 1px 2px rgba(0, 0, 0, .06); transition: transform 240ms var(--ease-ios), border-color 180ms ease, box-shadow 180ms ease; will-change: transform; }
  .row.swiping { transition: none; }
  /* Solid while something is under it. */
  .row.moved { --mobile-card: var(--workspace-raised); }
  .row.pinned { border-color: color-mix(in srgb, var(--workspace-accent) 34%, var(--workspace-line)); background: linear-gradient(90deg, color-mix(in srgb, var(--workspace-accent) 7%, var(--mobile-card)), var(--mobile-card) 64%); }
  .row.dragging { border-color: color-mix(in srgb, var(--workspace-accent) 62%, var(--workspace-line)); box-shadow: 0 18px 36px rgba(0, 0, 0, .34), 0 0 0 2px color-mix(in srgb, var(--workspace-accent) 26%, transparent); }
  .row:not(.swiping):not(.dragging):has(> .summary:active) { transform: scale(.986); }
  .summary:active { transform: none; opacity: 1; }
  .row.attention { border-color: color-mix(in srgb, #d0903f 32%, transparent); background: linear-gradient(90deg, color-mix(in srgb, #d0903f 10%, var(--mobile-card)), var(--mobile-card) 78%); }
  .summary { width: 100%; padding: 12px 12px 12px 12px; display: flex; align-items: center; gap: 12px; border: 0; color: inherit; background: transparent; text-align: left; }
  .summary > :global(svg:last-child) { flex: 0 0 auto; color: var(--workspace-faint); }
  .drag-indicator { flex: 0 0 auto; color: var(--workspace-accent); display: grid; place-items: center; }
  .copy { min-width: 0; flex: 1; display: grid; gap: 3px; }
  .title-row { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 7px; }
  .title-row strong { min-width: 0; color: var(--workspace-strong); font-size: 15.5px; font-weight: 720; }
  .pin-badge { display: inline-flex; align-items: center; justify-content: center; width: 18px; height: 18px; border-radius: 999px; color: var(--workspace-accent); background: var(--workspace-accent-soft); }
  .source { display: inline-flex; align-items: center; gap: 4px; padding: 2px 7px; border-radius: 999px; color: var(--workspace-muted); background: var(--workspace-subtle); font-size: 10px; font-weight: 750; letter-spacing: .04em; text-transform: uppercase; }
  .project { min-width: 0; display: flex; align-items: center; gap: 5px; color: var(--workspace-muted); font-size: 13px; }
  .project span { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .status { display: flex; align-items: center; gap: 6px; color: var(--workspace-faint); font-size: 12.5px; }
  .status > i { width: 6px; height: 6px; border-radius: 50%; background: currentColor; }
  .status-running { color: #6ea6d6; }
  .status-permission_required, .status-waiting_for_input { color: #d39a4c; }
  .status-completed { color: #57b380; }
  .status-failed { color: #d06e66; }
  .dots { display: inline-flex; gap: 2px; }
  .dots i { width: 4px; height: 4px; border-radius: 50%; background: currentColor; animation: bounce 900ms ease-in-out infinite; }
  .dots i:nth-child(2) { animation-delay: 120ms; }
  .dots i:nth-child(3) { animation-delay: 240ms; }
  .permission { margin: 0 12px 12px; padding: 12px; display: grid; gap: 8px; border: 1px solid color-mix(in srgb, #d0903f 35%, var(--workspace-line)); border-radius: 14px; background: color-mix(in srgb, #d0903f 7%, var(--workspace-bg)); }
  .permission strong { color: var(--workspace-strong); font-size: 14px; }
  .permission code { padding: 7px 9px; overflow-x: auto; border-radius: 9px; color: var(--workspace-strong); background: var(--workspace-code, rgba(0, 0, 0, .2)); font: 12.5px/1.45 var(--lume-font-code, monospace); white-space: pre-wrap; overflow-wrap: anywhere; }
  .actions { display: flex; flex-wrap: wrap; gap: 6px; }
  .actions button { height: 38px; padding: 0 14px; flex: 1; border: 0; border-radius: 11px; color: var(--workspace-on-accent); background: var(--workspace-accent); font-size: 13.5px; font-weight: 700; }
  .actions button.deny { color: var(--workspace-strong); background: var(--workspace-subtle); }
  .reply { margin: -4px 14px 12px 66px; display: -webkit-box; overflow: hidden; color: var(--workspace-muted); font-size: 13px; line-height: 1.45; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; }
  .empty { margin-top: 40px; display: grid; justify-items: center; gap: 8px; color: var(--workspace-muted); text-align: center; }
  .empty strong { color: var(--workspace-strong); font-size: 16px; }
  .empty p { margin: 0; max-width: 280px; font-size: 14px; line-height: 1.5; }
  @keyframes spin { to { transform: rotate(360deg); } }
  @keyframes bounce { 0%, 100% { transform: translateY(0); opacity: .55; } 50% { transform: translateY(-2px); opacity: 1; } }
  @media (prefers-reduced-motion: reduce) { .dots i, .icon.spinning :global(svg) { animation: none; } }
</style>
