<script lang="ts">
  import { onMount } from "svelte";
  import { fade, fly } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import { appearanceAttributes } from "$lib/appearance";
  import type { Preferences } from "$lib/domain";
  import { plugin } from "./native";
  import { MobileClient } from "./client.svelte";
  import { resolveTargetSessionId } from "./multiComputer";
  import EntryScreen from "./EntryScreen.svelte";
  import AgentsScreen from "./AgentsScreen.svelte";
  import ChatScreen from "./ChatScreen.svelte";
  import WorkflowsScreen from "./WorkflowsScreen.svelte";
  import SettingsScreen from "./SettingsScreen.svelte";
  import MobileNav from "./MobileNav.svelte";
  import Banner from "./Banner.svelte";
  import RotateHint from "./RotateHint.svelte";
  import WorkflowBoard from "$lib/WorkflowBoard.svelte";

  const client = new MobileClient();
  type Tab = "agents" | "workflows" | "settings";

  let tab = $state<Tab>("agents");
  let chatId = $state<string | null>(null);
  let boardOpen = $state(false);
  let systemDark = $state(typeof matchMedia === "function" ? matchMedia("(prefers-color-scheme: dark)").matches : true);

  // The phone's own look, or the computer's when it follows it.
  const desktop = $derived(client.appearance.followDesktop ? client.desktopAppearance : null);
  const dark = $derived(desktop
    ? (desktop.darkMode ?? systemDark)
    : client.appearance.mode === "system" ? systemDark : client.appearance.mode === "dark");
  const look = $derived(appearanceAttributes((desktop as unknown as Preferences | null) ?? client.appearancePreferences));
  const chatSession = $derived(chatId ? client.sessions.find((session) => session.id === chatId) ?? null : null);

  function openChat(id: string) {
    chatId = id;
    history.pushState({ lumeChat: id }, "");
  }

  function closeChat() {
    if (history.state?.lumeChat) history.back();
    else chatId = null;
  }

  $effect(() => {
    if (client.requestedView === "settings") {
      chatId = null;
      tab = "settings";
      client.requestedView = null;
    }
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

  // The status bar and the page behind the app follow the canvas color.
  $effect(() => {
    void look;
    void dark;
    queueMicrotask(() => {
      const root = document.querySelector<HTMLElement>(".mobile-app");
      if (!root) return;
      const color = getComputedStyle(root).backgroundColor;
      document.querySelector('meta[name="theme-color"]')?.setAttribute("content", color);
      document.body.style.setProperty("--mobile-page", color);
    });
  });

  onMount(() => {
    void client.start();
    const scheme = matchMedia("(prefers-color-scheme: dark)");
    const followScheme = (event: MediaQueryListEvent) => (systemDark = event.matches);
    scheme.addEventListener("change", followScheme);
    const popstate = () => { if (!history.state?.lumeChat) chatId = null; };
    window.addEventListener("popstate", popstate);
    // Android's back button closes the chat first, then leaves the app as usual.
    const app = plugin<any>("App");
    const back = app?.addListener?.("backButton", () => {
      if (chatId) closeChat();
      else if (boardOpen) boardOpen = false;
      else if (tab !== "agents") tab = "agents";
      else void app.exitApp?.();
    });
    return () => {
      scheme.removeEventListener("change", followScheme);
      window.removeEventListener("popstate", popstate);
      void Promise.resolve(back).then((listener) => listener?.remove?.());
    };
  });
</script>

<div
  class:dark
  class="mobile-app text-{client.appearance.textSize}"
  data-appearance={look.theme}
  style={look.baseCss}
  style:--lume-accent={look.accentCss}
  style:--lume-accent-strong={look.accentCss}
  lang={client.language}
>
  {#if client.phase === "app"}
    <div class:behind={Boolean(chatId)} class="tabs">
      <div class="tab-stage">
        {#key tab}
          <div class="tab-view" in:fade={{ duration: 150, easing: cubicOut }}>
            {#if tab === "agents"}
              <AgentsScreen {client} onOpenChat={openChat} />
            {:else if tab === "workflows"}
              <WorkflowsScreen {client} onOpenChat={openChat} onOpenBoard={() => (boardOpen = true)} />
            {:else}
              <SettingsScreen {client} />
            {/if}
          </div>
        {/key}
      </div>
      <MobileNav {client} {tab} onSelect={(next) => (tab = next)} />
    </div>
    {#if boardOpen}
      <div class="board-layer" transition:fly={{ y: 36, duration: 300, easing: cubicOut, opacity: 0 }}>
        <WorkflowBoard
          sessions={client.sessions}
          preferences={{ workflowGroups: client.snapshot?.workflowGroups ?? [] } as unknown as Preferences}
          language={client.language}
          active={boardOpen && !chatId}
          touch
          backend={client.workflowBackend}
          onSaveGroup={(group) => client.saveWorkflowGroup(group)}
          onDeleteGroup={(id) => client.deleteWorkflowGroup(id)}
          onOpenChat={(session) => openChat(session.id)}
          onClose={() => (boardOpen = false)}
          onFinishSidebarDrag={() => {}}
        />
        <RotateHint {client} />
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
  <Banner {client} />
</div>

<style>
  .mobile-app { position: fixed; inset: 0; overflow: hidden; }
  .tabs { position: absolute; inset: 0; display: grid; grid-template-columns: minmax(0, 1fr); grid-template-rows: minmax(0, 1fr) auto; transition: transform 320ms var(--ease-ios), filter 320ms var(--ease-ios); will-change: transform; }
  .tabs.behind { transform: translateX(-14%) scale(.985); filter: brightness(.78); pointer-events: none; }
  .tab-stage { position: relative; min-height: 0; overflow: hidden; }
  .tab-view { position: absolute; inset: 0; display: grid; grid-template-columns: minmax(0, 1fr); grid-template-rows: minmax(0, 1fr); }
  .board-layer { position: absolute; z-index: 4; inset: 0; background: var(--workspace-bg); }
  .chat-layer { position: absolute; z-index: 5; inset: 0; background: var(--workspace-bg); box-shadow: -20px 0 44px rgba(0, 0, 0, .34); }
</style>
