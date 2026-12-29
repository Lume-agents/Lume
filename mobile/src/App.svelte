<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { fly } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import { appearanceAttributes, appearanceThemes, backdropBackground, backdropEffects, paintedBackdrop } from "$lib/appearance";
  import type { ScheduledTask } from "$lib/domain";
  import { luminance, toRgb } from "$lib/color";
  import { useMascot } from "$lib/mascotChoice.svelte";
  import { plugin } from "./native";
  import { MobileClient } from "./client.svelte";
  import { resolveTargetSessionId } from "./multiComputer";
  import EntryScreen from "./EntryScreen.svelte";
  import AgentsScreen from "./AgentsScreen.svelte";
  import ChatScreen from "./ChatScreen.svelte";
  import WorkflowsScreen from "./WorkflowsScreen.svelte";
  import WorkflowEditor from "./WorkflowEditor.svelte";
  import AutomationsScreen from "./AutomationsScreen.svelte";
  import AutomationEditor from "./AutomationEditor.svelte";
  import NotesScreen from "./NotesScreen.svelte";
  import NoteEditor from "./NoteEditor.svelte";
  import { Automations } from "./automations.svelte";
  import { Notes, type NotePreview } from "./notes.svelte";
  import { Workflows } from "./workflows.svelte";
  import { goBack } from "./backStack";
  import SettingsScreen from "./SettingsScreen.svelte";
  import AppearanceScreen from "./AppearanceScreen.svelte";
  import Scenery from "./Scenery.svelte";
  import TabPager from "./TabPager.svelte";
  import MobileNav from "./MobileNav.svelte";
  import Banner from "./Banner.svelte";
  import QrScanner from "./QrScanner.svelte";
  import { followKeyboard, type VisibleArea } from "./iphone";

  const client = new MobileClient();
  const automations = new Automations(client);
  const notes = new Notes(client);
  const workflows = new Workflows(client);
  /** In the order of the bar at the bottom, which is also the one of a sideways swipe. */
  const tabs = ["agents", "workflows", "automations", "notes", "settings"] as const;
  type Tab = (typeof tabs)[number];
  /** What is open over the tabs. */
  type Detail = { kind: "automation"; task: ScheduledTask | null } | { kind: "note"; note: NotePreview | null } | { kind: "workflow"; id: string } | { kind: "appearance" };

  let tab = $state<Tab>("agents");
  /** Where a swipe that was let go is about to stop. */
  let landing = $state<Tab | null>(null);
  let chatId = $state<string | null>(null);
  let detail = $state.raw<Detail | null>(null);
  /** It has edits that were not saved. */
  let detailDirty = $state(false);
  /** What an iPhone's keyboard leaves free, while it is open. */
  let visible = $state.raw<VisibleArea | null>(null);

  const dark = $derived(client.dark);
  const look = $derived(appearanceAttributes(client.look));
  const painted = $derived(paintedBackdrop(client.look, dark));
  /** The look's background as CSS, or "" where the screens are plain. */
  const paint = $derived.by(() => {
    const { glow, vignette } = backdropEffects(painted, look.accent ?? appearanceThemes.find(({ value }) => value === look.theme)?.accent ?? "#43b47d");
    const gradient = backdropBackground(painted);
    return [vignette, glow, gradient].filter(Boolean).join(", ");
  });
  const scenic = $derived(Boolean(paint) || painted.live.scene !== "none");
  /** Around loose text, so the dots of the scene never cross it. */
  const halo = $derived(painted.style === "solid" ? "var(--workspace-bg)" : [painted.from, painted.to].sort((a, b) => luminance(toRgb(a)) - luminance(toRgb(b)))[dark ? 0 : 1]);
  $effect(() => useMascot(client.look.mascot));
  const chatSession = $derived(chatId ? client.sessions.find((session) => session.id === chatId) ?? null : null);

  function openChat(id: string) {
    chatId = id;
    history.pushState({ lumeChat: id }, "");
  }

  function closeChat() {
    if (history.state?.lumeChat) history.back();
    else chatId = null;
  }

  function openDetail(next: Detail) {
    detail = next;
    detailDirty = false;
    history.pushState({ lumeDetail: true }, "");
  }

  function closeDetail() {
    if (history.state?.lumeDetail) history.back();
    else leaveDetail();
  }

  /** False when the person chose to stay with what was not saved. */
  function leaveDetail() {
    if (detailDirty && !confirm(client.tr("Leave without saving the changes?", "Sair sem salvar as alterações?"))) return false;
    detail = null;
    detailDirty = false;
    return true;
  }

  function followHistory() {
    if (!history.state?.lumeChat) chatId = null;
    // Staying puts back the step that "back" took away.
    if (detail && !history.state?.lumeDetail && !history.state?.lumeChat && !leaveDetail()) history.pushState({ lumeDetail: true }, "");
  }

  $effect(() => {
    if (client.requestedView === "settings") {
      chatId = null;
      untrack(() => { if (detail) closeDetail(); });
      tab = "settings";
      client.requestedView = null;
    }
  });

  // What was open belongs to the computer that just left.
  $effect(() => {
    if (client.phase === "app") return;
    detail = null;
    detailDirty = false;
  });

  $effect(() => {
    const target = client.requestedSessionId;
    if (!target || client.phase !== "app") return;
    const resolved = resolveTargetSessionId(client.sessions, target, client.requestedComputerId);
    if (resolved) {
      client.requestedSessionId = null;
      client.requestedComputerId = null;
      tab = "agents";
      openChat(resolved);
    }
  });

  /** The color at the top of the screen, where the look paints one. */
  const top = $derived(painted.style === "solid" ? "" : painted.style === "radial" || (painted.style === "linear" && Math.cos((painted.angle * Math.PI) / 180) > 0) ? painted.to : painted.from);
  // The status bar and the page behind the app follow it, or else the canvas color.
  $effect(() => {
    void look;
    void dark;
    const edge = top;
    queueMicrotask(() => {
      const root = document.querySelector<HTMLElement>(".mobile-app");
      if (!root) return;
      const color = edge || getComputedStyle(root).backgroundColor;
      document.querySelector('meta[name="theme-color"]')?.setAttribute("content", color);
      document.body.style.setProperty("--mobile-page", color);
    });
  });

  onMount(() => {
    void client.start();
    const scheme = matchMedia("(prefers-color-scheme: dark)");
    const followScheme = (event: MediaQueryListEvent) => (client.systemDark = event.matches);
    scheme.addEventListener("change", followScheme);
    window.addEventListener("popstate", followHistory);
    // Android's back button closes what was opened last, then leaves the app as usual.
    const app = plugin<any>("App");
    const back = app?.addListener?.("backButton", () => {
      if (goBack()) return;
      if (chatId) closeChat();
      else if (detail) closeDetail();
      else if (tab !== "agents") tab = "agents";
      else void app.exitApp?.();
    });
    const stopKeyboard = client.onIphone ? followKeyboard((area) => (visible = area)) : undefined;
    return () => {
      stopKeyboard?.();
      scheme.removeEventListener("change", followScheme);
      window.removeEventListener("popstate", followHistory);
      void Promise.resolve(back).then((listener) => listener?.remove?.());
    };
  });
</script>

<div
  class:dark
  class:scenic
  class:iphone={client.onIphone}
  class:typing={Boolean(visible)}
  class="mobile-app text-{client.appearance.textSize}"
  data-appearance={look.theme}
  style={look.baseCss}
  style:--lume-accent={look.accentCss}
  style:--lume-accent-strong={look.accentStrongCss}
  style:--mobile-paint={paint || undefined}
  style:--mobile-halo={halo}
  style:--visible-top={visible ? `${visible.top}px` : undefined}
  style:--visible-height={visible ? `${visible.height}px` : undefined}
  lang={client.language}
>
  <Scenery {client} paused={Boolean(chatId || (detail && detail.kind !== "appearance"))} />
  {#if client.phase === "app"}
    <div class:behind={Boolean(chatId || detail)} class:away={detail?.kind === "appearance"} class="tabs">
      <TabPager {tabs} {tab} onSelect={(next) => (tab = next)} onLanding={(next) => (landing = next)}>
        {#snippet view(id)}
          {#if id === "agents"}
            <AgentsScreen {client} onOpenChat={openChat} />
          {:else if id === "workflows"}
            <WorkflowsScreen {client} store={workflows} onOpen={(id) => openDetail({ kind: "workflow", id })} />
          {:else if id === "automations"}
            <AutomationsScreen {client} store={automations} onOpen={(task) => openDetail({ kind: "automation", task })} />
          {:else if id === "notes"}
            <NotesScreen {client} store={notes} onOpen={(note) => openDetail({ kind: "note", note })} />
          {:else}
            <SettingsScreen {client} onOpenAppearance={() => openDetail({ kind: "appearance" })} />
          {/if}
        {/snippet}
      </TabPager>
      <MobileNav {client} tab={landing ?? tab} onSelect={(next) => (tab = next)} />
    </div>
    {#if detail}
      <div class="detail-layer" class:clear={detail.kind === "appearance"} transition:fly={{ x: 56, duration: 290, easing: cubicOut, opacity: 0 }}>
        {#if detail.kind === "automation"}
          <AutomationEditor {client} store={automations} task={detail.task} bind:dirty={detailDirty} onClose={closeDetail} onOpenChat={openChat} />
        {:else if detail.kind === "workflow"}
          <WorkflowEditor {client} store={workflows} id={detail.id} onClose={closeDetail} onOpenChat={openChat} />
        {:else if detail.kind === "appearance"}
          <AppearanceScreen {client} onClose={closeDetail} />
        {:else}
          <NoteEditor {client} store={notes} preview={detail.note} bind:dirty={detailDirty} onClose={closeDetail} onOpenChat={openChat} />
        {/if}
      </div>
    {/if}
    {#if chatId}
      <div class="chat-layer" transition:fly={{ x: 56, duration: 290, easing: cubicOut, opacity: 0 }}>
        <ChatScreen {client} session={chatSession} onBack={closeChat} onOpenChat={openChat} />
      </div>
    {/if}
  {:else}
    <EntryScreen {client} />
  {/if}
  {#if client.scannerOpen}<QrScanner {client} />{/if}
  <Banner {client} />
</div>

<style>
  .mobile-app { position: fixed; inset: 0; overflow: hidden; }
  /* The transform keeps the sheets, which are fixed, inside this area too. */
  .mobile-app.typing { --safe-bottom: 0px; top: var(--visible-top); bottom: auto; height: var(--visible-height); transform: translateZ(0); }
  .tabs { position: absolute; inset: 0; display: grid; grid-template-columns: minmax(0, 1fr); grid-template-rows: minmax(0, 1fr) auto; transition: transform 320ms var(--ease-ios), filter 320ms var(--ease-ios); will-change: transform; }
  .tabs.behind { transform: translateX(-14%) scale(.985); filter: brightness(.78); pointer-events: none; }
  /* The appearance shows the scene itself around its options, so the tabs leave it alone. */
  .tabs.away { visibility: hidden; opacity: 0; transition: transform 320ms var(--ease-ios), filter 320ms var(--ease-ios), opacity 180ms ease, visibility 0s 200ms; }
  .detail-layer { position: absolute; z-index: 4; inset: 0; background: var(--mobile-paint, none) var(--workspace-bg); box-shadow: -20px 0 44px rgba(0, 0, 0, .34); }
  .detail-layer.clear { background: none; box-shadow: none; }
  .chat-layer { position: absolute; z-index: 5; inset: 0; background: var(--mobile-paint, none) var(--workspace-bg); box-shadow: -20px 0 44px rgba(0, 0, 0, .34); }
</style>
