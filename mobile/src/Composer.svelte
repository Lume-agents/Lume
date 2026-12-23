<script lang="ts">
  import { tick, untrack } from "svelte";
  import { fade, fly, slide } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import type { HubSession } from "$lib/hubProtocol";
  import type { ContextCompactionSettings, SessionNote } from "$lib/domain";
  import { displayText } from "$lib/i18n";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import BrandIcon from "$lib/BrandIcon.svelte";
  import FileTypeIcon from "$lib/FileTypeIcon.svelte";
  import ThreadAvatar from "$lib/ThreadAvatar.svelte";
  import RichPromptEditor from "$lib/RichPromptEditor.svelte";
  import {
    extractFilePaths,
    extractMentionedChats,
    type InlineChatChip,
    type InlinePromptChip,
  } from "$lib/richPromptModel";
  import {
    agentSlashCommands,
    displayCommandPrefix,
    filterSlashCommands,
    findSlashCommand,
    normalizeCommandForCli,
    slashCommandQuery,
    slashCommandText,
    type SlashCommand,
  } from "$lib/slashCommands";
  import {
    chatMentionHandle,
    mentionAtCaret,
    normalizeFileTriggerForCli,
    noteMentionQuery,
    parentMention,
    type MentionQuery,
  } from "$lib/promptMentions";
  import {
    parsePromptIntent,
    promptIntentLabel,
    promptWithIntent,
    type PromptIntent,
  } from "$lib/promptIntent";
  import { sessionContextUsage } from "$lib/contextUsage";
  import {
    clampCodexCompactPercent,
    clampTokenThreshold,
    formatTokenThreshold,
    MAX_CONTEXT_TOKEN_THRESHOLD,
    MIN_CONTEXT_TOKEN_THRESHOLD,
    normalizeContextCompaction,
    shouldShowHeavyContextWarning,
  } from "$lib/contextCompaction";
  import type { CodexThreadModelSettings, PathMention } from "$lib/lume";
  import { sessionName, type MobileClient } from "./client.svelte";
  import { MAX_IMAGES, clipboardImageFiles, prepareImage, readNativeClipboardImage, type PreparedImage } from "./images";
  import MobileMcpSheet from "./MobileMcpSheet.svelte";

  let { client, session }: { client: MobileClient; session: HubSession } = $props();

  let editor = $state<RichPromptEditor | null>(null);
  let fileInput = $state<HTMLInputElement | null>(null);
  let plusMenuWrap = $state<HTMLElement | null>(null);
  let takeover = $state(false);
  let selections = $state<Record<string, string>>({});
  let answering = $state(false);
  let deciding = $state<string | null>(null);

  // Menus, sheets & composer tools
  let plusMenuOpen = $state(false);
  let mcpSheetOpen = $state(false);
  let compactStarting = $state(false);
  let heavyDismissed = $state<Record<string, number>>({});
  let promptIntent = $state<PromptIntent | null>(null);

  // Commands
  let commands = $state<SlashCommand[]>([]);
  let commandsFor = "";
  let slashMenuDismissed = $state(false);

  // Inline chips & mentions (`@` chats, `#` files, `#note:` notes)
  let mentionedChats = $state<InlineChatChip[]>([]);
  let selectedFileMentions = $state<string[]>([]);
  let activeMention = $state.raw<MentionQuery | null>(null);
  let pathResults = $state<PathMention[]>([]);
  let noteResults = $state<SessionNote[]>([]);
  let mentionTimer: ReturnType<typeof setTimeout> | undefined;
  let mentionRequest = 0;

  // Model & effort picker
  let models = $state<CodexThreadModelSettings | null>(null);
  let modelSheet = $state(false);
  let pickedModel = $state("");
  let pickedEffort = $state("");
  let savingModel = $state(false);
  let modelsFor = "";
  // Only the latest question about the model counts: an older answer must not undo a newer choice.
  let modelRead = 0;

  const id = $derived(session.id);
  const draft = $derived(client.drafts[id] ?? "");
  const attached = $derived(client.attachments[id] ?? []);
  const attachedNotes = $derived(client.attachedNotes[id] ?? []);
  const sending = $derived(Boolean(client.sending[id]));
  const triggers = $derived(client.desktopComposerTriggers);
  const compaction = $derived(normalizeContextCompaction(client.desktopContextCompaction));

  const sessionScopes = $derived(client.scopesForSession(session));
  const sessionComputerId = $derived((session as { computerId?: string }).computerId ?? null);
  const canPrompt = $derived(Boolean(client.canPrompt(session)));
  const canTakeControl = $derived(sessionScopes.includes("prompt") && Boolean(session.capabilities?.canTakeControl));
  const canAttach = $derived(canPrompt && Boolean(session.capabilities?.canAttachImages));
  const deliveries = $derived(session.capabilities?.promptDeliveries ?? []);
  const running = $derived(session.status === "running");
  const delivery = $derived(client.deliveries[id] ?? "queue");
  const question = $derived(session.pendingQuestion);
  const permission = $derived(session.pendingPermission);
  const supportsMcp = $derived(["codex", "claude_code", "opencode", "antigravity"].includes(session.agent) && session.source !== "web");
  const antigravityCompacts = $derived(session.agent === "antigravity" && session.controlOrigin === "lume" && session.source === "desktop");
  const compactsHeavyChats = $derived(session.agent === "claude_code" || antigravityCompacts);
  const warnsHeavyChats = $derived(compactsHeavyChats || (session.agent === "codex" && session.source !== "web" && !session.remote));
  const supportsCompact = $derived(
    session.agent === "claude_code" || session.agent === "omp" || session.agent === "codex" || antigravityCompacts,
  );
  const hasQueuedPrompts = $derived(
    (session.activities ?? []).some((activity) => ["queued_prompt", "codex_queued_prompt"].includes(activity.kind) && activity.status === "waiting"),
  );
  const isCompactPrompt = (text?: string | null) => /^\/compact(?:\s|$)/i.test((text ?? "").trim());
  const compacting = $derived(
    compactStarting || (running && isCompactPrompt((session.activities ?? []).findLast((activity) => activity.kind === "prompt")?.detail)),
  );
  const canCompact = $derived(Boolean(
    session.controlOrigin === "lume"
    && !compactStarting
    && !hasQueuedPrompts
    && sessionScopes.includes("prompt")
    && (session.agent === "omp"
      ? session.status === "completed" && session.capabilities?.canPrompt
      : session.agent === "claude_code" || antigravityCompacts || (session.agent === "codex" && session.source !== "web" && !session.remote))
    && (session.agent === "omp" || (canPrompt && !running && !sending)),
  ));

  const contextUsage = $derived(sessionContextUsage(session, compaction.warningTokens));
  const contextTokens = $derived(contextUsage?.tokens ?? 0);
  const contextPercent = $derived(contextUsage?.percent ?? 0);
  const contextLevel = $derived(contextUsage?.level ?? "ok");
  const heavyContext = $derived(shouldShowHeavyContextWarning({
    eligible: warnsHeavyChats,
    compacting,
    contextTokens,
    warningTokens: compaction.warningTokens,
    dismissedAtTokens: heavyDismissed[session.id],
  }));

  const directMentionTargets = $derived(mentionedChats.filter((chat) => chat.mode === "direct"));
  const canSend = $derived(
    !sending
    && (draft.trim().length > 0 || attached.length > 0 || attachedNotes.length > 0)
    && (directMentionTargets.length > 0 || !running || deliveries.length > 0 || canTakeControl),
  );
  const placeholder = $derived(question
    ? client.tr("Answer or option number", "Resposta ou número da opção")
    : directMentionTargets.length > 0
      ? client.tr(`Send directly to ${directMentionTargets.map((item) => item.name).join(", ")}…`, `Enviar direto para ${directMentionTargets.map((item) => item.name).join(", ")}…`)
      : canTakeControl ? client.tr("Take control and continue", "Assumir e continuar")
      : running ? (delivery === "steer" ? client.tr("Steer this turn", "Direcionar este turno") : client.tr("Next prompt", "Próximo prompt"))
      : client.tr("Message", "Mensagem"));

  const knownInlineChats = $derived<Omit<InlineChatChip, "id">[]>(
    client.orderedSessions
      .filter((candidate) => candidate.id !== id && (!sessionComputerId || candidate.computerId === sessionComputerId))
      .map((candidate) => {
        const name = sessionName(candidate);
        return {
          kind: "chat",
          sessionId: candidate.id,
          name,
          seed: candidate.nativeSessionId || candidate.sessionName || candidate.id,
          handle: chatMentionHandle(name),
          agent: candidate.agent,
          mode: "auto",
        };
      }),
  );

  const availableCommands = $derived.by(() => {
    const list = [...commands];
    if (running && sessionScopes.includes("terminate") && session.capabilities?.canInterrupt) {
      list.push({
        name: "lume-interrupt",
        description: client.tr("Interrupt the current prompt", "Interromper o prompt atual"),
        source: "lume",
        prefix: "/",
        action: "interrupt",
      });
    }
    return list;
  });

  const slashQuery = $derived(slashMenuDismissed ? null : slashCommandQuery(draft, triggers.commands));
  const shownCommands = $derived(filterSlashCommands(availableCommands, slashQuery, triggers.commands).slice(0, 30));

  const activeNoteQuery = $derived(noteMentionQuery(activeMention));
  const chatMentionCandidates = $derived.by(() => {
    if (!activeMention || activeMention.kind !== "chat" || activeNoteQuery !== null) return [];
    const needle = activeMention.query.trim().toLowerCase();
    return client.orderedSessions
      .filter((candidate) => candidate.id !== id && (!sessionComputerId || candidate.computerId === sessionComputerId))
      .map((candidate) => {
        const name = sessionName(candidate);
        const handle = chatMentionHandle(name);
        const seed = candidate.nativeSessionId || candidate.sessionName || candidate.id;
        return { candidate, name, handle, seed };
      })
      .filter((entry) => !needle
        || entry.name.toLowerCase().includes(needle)
        || entry.handle.toLowerCase().includes(needle)
        || (entry.candidate.project ?? "").toLowerCase().includes(needle))
      .slice(0, 16);
  });

  const hasParentFolder = $derived(
    Boolean(activeMention && activeMention.kind === "file" && activeNoteQuery === null && activeMention.query.includes("/")),
  );
  const currentModel = $derived(models?.models.find((option) => option.model === models?.model));
  const pickedOption = $derived(models?.models.find((option) => option.model === pickedModel));
  // As on the computer: Claude Code only changes models between tasks.
  const modelLocked = $derived(session.agent === "claude_code" && ["running", "permission_required"].includes(session.status));

  const mobileAllowedActions = new Set(["model", "mcp", "intent-todo", "intent-goal", "intent-planning", "interrupt"]);

  // Reset per-chat ephemeral composer menus when switching chats.
  $effect(() => {
    void id;
    plusMenuOpen = false;
    mcpSheetOpen = false;
    slashMenuDismissed = false;
    promptIntent = null;
    closeMention();
  });

  // Close the `+` menu on outside tap.
  $effect(() => {
    if (!plusMenuOpen) return;
    const onPointerDown = (event: PointerEvent) => {
      if (!plusMenuWrap?.contains(event.target as Node)) plusMenuOpen = false;
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") plusMenuOpen = false;
    };
    window.addEventListener("pointerdown", onPointerDown, true);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("pointerdown", onPointerDown, true);
      window.removeEventListener("keydown", onKeyDown);
    };
  });

  // Load agent slash commands the first time the command trigger is typed (or when opening composer).
  $effect(() => {
    if (!slashQuery || !canPrompt || commandsFor === id) return;
    commandsFor = id;
    void client.slashCommands(id)
      .then((list) => {
        commands = agentSlashCommands(list, session.agent).filter(
          (command) => !command.action || mobileAllowedActions.has(command.action),
        );
      })
      .catch(() => { commandsFor = ""; });
  });

  // What the model in use depends on. Not the session itself: that changes with every word the agent writes,
  // and asking again each time hid the selector.
  const modelMoment = $derived(
    `${session.status}|${(session.activities ?? []).findLast((activity) => activity.kind === "model_change")?.id ?? ""}`,
  );
  $effect(() => {
    const sessionId = id;
    void modelMoment;
    if (!canPrompt || modelsFor !== sessionId) models = null;
    modelsFor = canPrompt ? sessionId : "";
    if (!canPrompt) return;
    let retry: ReturnType<typeof setTimeout> | undefined;
    const read = async (retries: number) => {
      // The first answer can take longer than the phone waits, while the agent lists its models.
      if (!(await readModels(sessionId)) && !models && retries > 0) retry = setTimeout(() => void read(retries - 1), 3_000);
    };
    untrack(() => void read(2));
    return () => clearTimeout(retry);
  });

  /** Asks the computer for the model in use. True when there is nothing else to ask. */
  async function readModels(sessionId: string): Promise<boolean> {
    const current = ++modelRead;
    const value = await client.modelSettings(sessionId);
    if (current !== modelRead || sessionId !== id) return true;
    if (!value?.models?.length) return false;
    models = value;
    return true;
  }

  function compactTokensLabel(value: number) {
    return value >= 1_000_000 ? `${(value / 1_000_000).toFixed(1)}M` : value >= 1_000 ? `${Math.round(value / 1_000)}k` : String(value);
  }

  function effortLabel(value: string) {
    return ({ minimal: client.tr("Minimal", "Mínimo"), low: client.tr("Low", "Baixo"), medium: client.tr("Medium", "Médio"), high: client.tr("High", "Alto"), xhigh: client.tr("Extra high", "Muito alto"), max: client.tr("Max", "Máximo"), ultracode: "Ultracode" } as Record<string, string>)[value] ?? value;
  }

  function effortTone(value: string) {
    switch (value.toLowerCase()) {
      case "ultra":
      case "ultracode": return "#9a70e8";
      case "max": return "#d85c64";
      case "xhigh": return "#e6813f";
      case "high": return "#ed9a48";
      case "medium": return "#eeb561";
      default: return "#4e98ca";
    }
  }

  function setDraft(value: string) {
    client.drafts = { ...client.drafts, [id]: value };
  }

  function closeMention() {
    clearTimeout(mentionTimer);
    mentionRequest += 1;
    activeMention = null;
    pathResults = [];
    noteResults = [];
  }

  function handleChipsChange(chips: InlinePromptChip[]) {
    mentionedChats = extractMentionedChats(chips);
    selectedFileMentions = extractFilePaths(chips);
  }

  function trackMention(text = draft, caret = editor?.getCaretOffset() ?? text.length) {
    clearTimeout(mentionTimer);
    if (!canPrompt) {
      closeMention();
      return;
    }
    const found = mentionAtCaret(text, caret, triggers);
    if (!found) {
      if (activeMention) closeMention();
      return;
    }
    activeMention = found;
    const req = ++mentionRequest;
    const noteQ = noteMentionQuery(found);
    if (noteQ !== null) {
      pathResults = [];
      mentionTimer = setTimeout(async () => {
        try {
          const results = await client.listNotes(id, noteQ);
          if (req === mentionRequest) {
            const attachedIds = new Set(attachedNotes.map((item) => item.id));
            noteResults = results.filter((item) => !attachedIds.has(item.id)).slice(0, 16);
          }
        } catch {
          if (req === mentionRequest) noteResults = [];
        }
      }, 150);
      return;
    }
    if (found.kind === "chat") {
      pathResults = [];
      noteResults = [];
      return;
    }
    noteResults = [];
    mentionTimer = setTimeout(async () => {
      try {
        const results = await client.searchPaths(id, found.query);
        if (req === mentionRequest) pathResults = results.slice(0, 24);
      } catch {
        if (req === mentionRequest) pathResults = [];
      }
    }, 150);
  }

  function mentionTokenEnd(text: string, caret: number): number {
    const rest = text.slice(caret);
    const trailing = /^[^\s]*/.exec(rest)?.[0] ?? "";
    return caret + trailing.length;
  }

  async function pickCommand(command: SlashCommand) {
    if (command.action === "model") {
      setDraft("");
      slashMenuDismissed = false;
      void openModels();
      return;
    }
    if (command.action === "mcp") {
      setDraft("");
      slashMenuDismissed = false;
      mcpSheetOpen = true;
      return;
    }
    if (command.action === "interrupt") {
      setDraft("");
      slashMenuDismissed = false;
      await client.stop(session);
      return;
    }
    if (command.action === "intent-todo" || command.action === "intent-goal" || command.action === "intent-planning") {
      const nextText = slashCommandText(command, triggers.commands);
      setDraft(nextText);
      slashMenuDismissed = true;
      await tick();
      editor?.focus();
      editor?.setCaretOffset(nextText.length);
      return;
    }
    if (command.name === "compact" && command.prefix === "/") {
      setDraft("");
      slashMenuDismissed = false;
      await compactContext();
      return;
    }
    const nextText = slashCommandText(command, triggers.commands);
    setDraft(nextText);
    slashMenuDismissed = true;
    await tick();
    editor?.focus();
    editor?.setCaretOffset(nextText.length);
  }

  async function pickChatMention(entry: { candidate: HubSession; name: string; handle: string; seed: string }) {
    if (!activeMention || !editor) return;
    const caret = editor.getCaretOffset();
    const end = mentionTokenEnd(draft, caret);
    editor.insertChipAtRange(activeMention.start, end, {
      kind: "chat",
      sessionId: entry.candidate.id,
      name: entry.name,
      seed: entry.seed,
      handle: entry.handle,
      agent: entry.candidate.agent,
      mode: "auto",
    });
    closeMention();
    await tick();
    editor.focus();
  }

  async function pickPathMention(item: PathMention) {
    if (!activeMention || !editor) return;
    const caret = editor.getCaretOffset();
    const end = mentionTokenEnd(draft, caret);
    if (item.isDirectory) {
      const folderPath = item.path.endsWith("/") ? item.path : `${item.path}/`;
      const result = editor.replaceRange(activeMention.start, end, `${activeMention.trigger}${folderPath}`);
      await tick();
      editor.focus();
      trackMention(result.text, result.caret);
      return;
    }
    editor.insertChipAtRange(activeMention.start, end, {
      kind: "file",
      path: item.path,
      isDirectory: false,
    });
    closeMention();
    await tick();
    editor.focus();
  }

  async function goToParentFolder() {
    if (!activeMention || !editor) return;
    const caret = editor.getCaretOffset();
    const up = parentMention(draft, caret, activeMention);
    if (!up) return;
    const tokenEnd = mentionTokenEnd(draft, caret);
    const parentPath = up.text.slice(activeMention.start, up.caret);
    const result = editor.replaceRange(activeMention.start, tokenEnd, parentPath);
    await tick();
    editor.focus();
    trackMention(result.text, result.caret);
  }

  async function pickNoteMention(note: SessionNote) {
    if (!activeMention || !editor) return;
    const caret = editor.getCaretOffset();
    const end = mentionTokenEnd(draft, caret);
    editor.replaceRange(activeMention.start, end, "");
    if (attachedNotes.length < 4 && !attachedNotes.some((existing) => existing.id === note.id)) {
      client.attachedNotes = { ...client.attachedNotes, [id]: [...attachedNotes, note] };
    }
    closeMention();
    await tick();
    editor.focus();
  }

  function removeNote(noteId: string) {
    client.attachedNotes = {
      ...client.attachedNotes,
      [id]: attachedNotes.filter((item) => item.id !== noteId),
    };
  }

  async function insertTriggerFromMenu(token: string) {
    plusMenuOpen = false;
    await tick();
    const caret = editor?.getCaretOffset() ?? draft.length;
    const spacer = caret > 0 && !/\s$/.test(draft.slice(0, caret)) ? " " : "";
    const result = editor?.replaceRange(caret, caret, `${spacer}${token}`);
    await tick();
    editor?.focus();
    if (result) {
      trackMention(result.text, result.caret);
    }
  }

  async function compactContext() {
    if (!canCompact) return;
    plusMenuOpen = false;
    compactStarting = true;
    const tokensBefore = contextTokens;
    try {
      const ok = await client.compactSession(session);
      if (ok && tokensBefore > 0) {
        heavyDismissed = { ...heavyDismissed, [session.id]: tokensBefore };
      }
    } finally {
      compactStarting = false;
    }
  }

  function updateCompaction(patch: Partial<ContextCompactionSettings>) {
    void client.updateContextCompaction(patch);
  }

  function stepAutoCompactTokens(deltaK: number) {
    const next = clampTokenThreshold(compaction.autoCompactTokens + deltaK * 1_000, compaction.autoCompactTokens);
    updateCompaction({ autoCompactTokens: next });
  }

  function stepCodexCompactPercent(delta: number) {
    const next = clampCodexCompactPercent(compaction.codexAutoCompactPercent + delta, compaction.codexAutoCompactPercent);
    updateCompaction({ codexAutoCompactPercent: next });
  }

  function pickCurrentModel() {
    pickedModel = models?.model ?? "";
    pickedEffort = models?.reasoningEffort ?? currentModel?.defaultReasoningEffort ?? "";
  }

  async function openModels() {
    if (!models) {
      client.showBanner(client.tr("This agent's models are not available right now.", "Os modelos deste agente não estão disponíveis agora."), "error");
      return;
    }
    pickCurrentModel();
    modelSheet = true;
    // The choice may have changed on the computer. It is shown unless one was already made here.
    const [model, effort] = [pickedModel, pickedEffort];
    await readModels(id);
    if (modelSheet && !savingModel && pickedModel === model && pickedEffort === effort) pickCurrentModel();
  }

  async function applyModel() {
    savingModel = true;
    const sessionId = id;
    const next = await client.setModelSettings(sessionId, pickedModel, pickedEffort);
    savingModel = false;
    if (next && sessionId === id) {
      modelRead += 1;
      models = next;
      modelSheet = false;
    }
  }

  function attach(prepared: PreparedImage[]) {
    const room = Math.max(0, MAX_IMAGES - attached.length);
    if (!prepared.length || !room) return;
    client.attachments = { ...client.attachments, [id]: [...attached, ...prepared.slice(0, room)] };
  }

  async function chooseFiles(files: FileList | File[]) {
    try {
      const prepared: PreparedImage[] = [];
      for (const file of [...files].slice(0, MAX_IMAGES - attached.length)) prepared.push(await prepareImage(file));
      attach(prepared);
    } catch (error) {
      client.showBanner((error as Error)?.message || client.tr("Could not attach this image.", "Não foi possível anexar esta imagem."), "error");
    }
  }

  async function paste(event: ClipboardEvent) {
    if (!canAttach || sending) return;
    const files = clipboardImageFiles(event);
    const imageHint = [...(event.clipboardData?.types || [])].some((type) => type === "Files" || type.toLowerCase().startsWith("image/"));
    if (!files.length && !imageHint) return;
    event.preventDefault();
    if (files.length) return void chooseFiles(files);
    const prepared = await readNativeClipboardImage().catch(() => null);
    if (prepared) attach([prepared]);
    else client.showBanner(client.tr("Could not read the image from the clipboard.", "Não foi possível ler a imagem da área de transferência."), "error");
  }

  function removeAttachment(index: number) {
    client.attachments = { ...client.attachments, [id]: attached.filter((_: PreparedImage, position: number) => position !== index) };
  }

  /** An agent question takes the typed text as its answer: a number picks that option. */
  async function answerWithText(text: string) {
    if (!question || question.questions.length !== 1) return false;
    const item = question.questions[0];
    const number = Number.parseInt(text, 10);
    const option = /^\d+$/.test(text) ? item.options[number - 1] : undefined;
    answering = true;
    const ok = await client.answerQuestion(session, [{ questionId: item.id, answers: [option?.label ?? text] }]);
    answering = false;
    if (ok) setDraft("");
    return true;
  }

  async function chooseOption(questionId: string, label: string) {
    selections = { ...selections, [questionId]: label };
    if (question && question.questions.length === 1) await submitAnswers();
  }

  async function submitAnswers() {
    if (!question) return;
    const answers = question.questions.map((item) => ({ questionId: item.id, answers: selections[item.id] ? [selections[item.id]] : [] }));
    if (answers.some((answer) => !answer.answers.length)) {
      client.showBanner(client.tr("Choose one option for each question.", "Escolha uma opção para cada pergunta."), "error");
      return;
    }
    answering = true;
    if (await client.answerQuestion(session, answers)) selections = {};
    answering = false;
  }

  async function decide(action: string) {
    deciding = action;
    await client.resolvePermission(session, action);
    deciding = null;
  }

  async function tryRunSlashAction(value: string): Promise<boolean> {
    const matched = findSlashCommand(availableCommands, value, triggers.commands);
    if (matched?.action) {
      switch (matched.action) {
        case "model":
          setDraft("");
          void openModels();
          return true;
        case "mcp":
          setDraft("");
          mcpSheetOpen = true;
          return true;
        case "interrupt":
          setDraft("");
          await client.stop(session);
          return true;
        case "intent-todo":
        case "intent-goal":
        case "intent-planning": {
          const chosen = matched.action.slice("intent-".length) as PromptIntent;
          promptIntent = promptIntent === chosen ? null : chosen;
          setDraft("");
          return true;
        }
        default:
          return false;
      }
    }
    if (value.trim().toLowerCase() === `${triggers.commands.toLowerCase()}compact` && supportsCompact) {
      setDraft("");
      await compactContext();
      return true;
    }
    return false;
  }

  async function send(confirmed = false) {
    const text = draft.trim();
    const directTargets = mentionedChats.filter((chat) => chat.mode === "direct");
    const mentionSnapshot = [...mentionedChats];
    const fileSnapshot = [...selectedFileMentions];
    const notesSnapshot = [...attachedNotes];

    if (question && text && !attached.length && !notesSnapshot.length && await answerWithText(text)) return;

    // Handle Lume slash commands directly.
    if (
      !attached.length
      && !notesSnapshot.length
      && !directTargets.length
      && (text.startsWith(triggers.commands) || text.startsWith("$"))
      && await tryRunSlashAction(text)
    ) {
      closeMention();
      return;
    }

    // Direct @chat handoff mode.
    if (directTargets.length > 0 && text) {
      closeMention();
      client.sending = { ...client.sending, [id]: true };
      try {
        const cleanInstruction = normalizeFileTriggerForCli(text, triggers.files, fileSnapshot);
        for (const target of directTargets) {
          await client.sendChatHandoff(id, target.sessionId, cleanInstruction, true);
        }
        setDraft("");
        client.attachments = { ...client.attachments, [id]: [] };
        client.attachedNotes = { ...client.attachedNotes, [id]: [] };
        mentionedChats = [];
        selectedFileMentions = [];
        promptIntent = null;
        client.showBanner(
          directTargets.length === 1
            ? client.tr(`Sent handoff to ${directTargets[0].name}.`, `Handoff enviado para ${directTargets[0].name}.`)
            : client.tr(`Sent handoff to ${directTargets.length} chats.`, `Handoff enviado para ${directTargets.length} chats.`),
          "success",
        );
      } catch (error) {
        client.showBanner((error as Error)?.message || client.tr("Could not send handoff.", "Não foi possível enviar o handoff."), "error");
      } finally {
        client.sending = { ...client.sending, [id]: false };
      }
      return;
    }

    // Parse `/todo`, `/goal`, `/planning` inline or active intent chip.
    const requested = parsePromptIntent(text, triggers.commands);
    const intent = requested?.intent ?? promptIntent;
    const shown = requested ? requested.body : text;
    if (requested && !shown && !attached.length && !notesSnapshot.length) {
      promptIntent = requested.intent;
      setDraft("");
      closeMention();
      return;
    }

    const cliReady = normalizeCommandForCli(
      normalizeFileTriggerForCli(shown, triggers.files, fileSnapshot),
      triggers.commands,
    );
    let transported = intent && cliReady ? promptWithIntent(cliReady, intent, session.agent) : cliReady;

    closeMention();
    const activeMentions = mentionSnapshot.filter((chat) => chat.mode !== "direct");
    if (notesSnapshot.length || activeMentions.length) {
      client.sending = { ...client.sending, [id]: true };
      try {
        if (notesSnapshot.length) {
          const budget = Math.max(512, 16 * 1024 - new TextEncoder().encode(transported).length - 64);
          const preparedNotes = await client.prepareAttachedNotes(notesSnapshot.map((item) => item.id), budget, id);
          transported += preparedNotes.transport;
        }
        if (activeMentions.length) {
          const budget = Math.max(512, 16 * 1024 - new TextEncoder().encode(transported).length - 64);
          const preparedMentions = await client.prepareChatMentions(
            id,
            activeMentions.map((chat) => ({ sessionId: chat.sessionId, mode: chat.mode })),
            budget,
          );
          transported += preparedMentions.transport;
        }
      } catch (error) {
        client.sending = { ...client.sending, [id]: false };
        client.showBanner((error as Error)?.message || client.tr("Could not prepare prompt context.", "Não foi possível preparar o contexto do prompt."), "error");
        return;
      }
      client.sending = { ...client.sending, [id]: false };
    }

    const result = await client.sendPrompt(session, confirmed, { promptOverride: transported });
    if (result === "takeover") takeover = true;
    else if (result === "sent") {
      takeover = false;
      mentionedChats = [];
      selectedFileMentions = [];
      promptIntent = null;
    }
  }

  function permissionLabel(action: string) {
    return ({ allow_once: client.tr("Allow once", "Permitir uma vez"), allow_session: client.tr("Allow for session", "Permitir na sessão"), deny: client.tr("Deny", "Negar") } as Record<string, string>)[action] ?? action;
  }
</script>

<div class="composer">
  {#if permission}
    <section class="permission risk-{permission.risk}" transition:slide={{ duration: 180, easing: cubicOut }}>
      <header><LumeIcon name="warning" size={15} /><strong>{displayText(client.language, permission.summary)}</strong></header>
      {#if permission.resource}<code>{permission.resource}</code>{/if}
      {#if client.canApprove(session)}
        <div class="actions">
          {#each session.permissionProfile?.availableActions ?? ["allow_once", "deny"] as action (action)}
            <button class:allow={action === "allow_once"} class:deny={action === "deny"} type="button" disabled={Boolean(deciding)} onclick={() => void decide(action)}>
              {#if deciding === action}<i class="spinner" aria-hidden="true"></i>{/if}{permissionLabel(action)}
            </button>
          {/each}
        </div>
      {:else}
        <p class="note">{client.tr("Approvals are off for this phone. Turn them on in Lume on your computer.", "As aprovações estão desligadas para este celular. Ative no Lume do computador.")}</p>
      {/if}
    </section>
  {/if}

  {#if question}
    <section class="question" transition:slide={{ duration: 180, easing: cubicOut }}>
      {#each question.questions as item (item.id)}
        <div class="question-item">
          <small>{displayText(client.language, item.header)}</small>
          <strong>{displayText(client.language, item.question)}</strong>
          {#if item.options.length}
            <div class="options">
              {#each item.options as option, index (option.label)}
                <button class:selected={selections[item.id] === option.label} type="button" disabled={answering} onclick={() => void chooseOption(item.id, option.label)}>
                  <b>{index + 1}</b>
                  <span>{displayText(client.language, option.label)}{#if option.description}<small>{displayText(client.language, option.description)}</small>{/if}</span>
                </button>
              {/each}
            </div>
          {/if}
        </div>
      {/each}
      {#if question.questions.length > 1}
        <button class="answer" type="button" disabled={answering} onclick={() => void submitAnswers()}>{client.tr("Answer", "Responder")}</button>
      {/if}
    </section>
  {/if}

  {#if heavyContext}
    <div class="heavy-context" role="status" transition:slide={{ duration: 160, easing: cubicOut }}>
      <span class="heavy-copy">
        {client.tr(
          `${compactTokensLabel(contextTokens)} tokens in context. Compacting makes each reply faster and cheaper.`,
          `${compactTokensLabel(contextTokens)} tokens no contexto. Compactar deixa cada resposta mais rápida e barata.`,
        )}
      </span>
      <button type="button" class="heavy-compact" disabled={!canCompact || sending} onclick={() => void compactContext()}>
        {compactStarting ? client.tr("Starting…", "Iniciando…") : client.tr("Compact", "Compactar")}
      </button>
      <button type="button" class="heavy-dismiss" aria-label={client.tr("Dismiss", "Dispensar")} onclick={() => (heavyDismissed = { ...heavyDismissed, [session.id]: contextTokens })}>
        <LumeIcon name="close" size={13} />
      </button>
    </div>
  {/if}

  {#if canPrompt}
    {#if shownCommands.length}
      <div class="suggestions" role="listbox" aria-label={client.tr("Commands", "Comandos")} transition:fly={{ y: 8, duration: 140, easing: cubicOut }}>
        {#each shownCommands as command (`${command.source}:${command.prefix}${command.name}`)}
          <button type="button" role="option" aria-selected="false" onclick={() => void pickCommand(command)}>
            <code>{displayCommandPrefix(command, triggers.commands)}{command.name}</code>
            <span>{command.description}</span>
          </button>
        {/each}
      </div>
    {:else if activeMention && activeNoteQuery !== null}
      <div class="suggestions" role="listbox" aria-label={client.tr("Notes", "Notas")} transition:fly={{ y: 8, duration: 140, easing: cubicOut }}>
        {#each noteResults as note (note.id)}
          <button class="note-item" type="button" role="option" aria-selected="false" onclick={() => void pickNoteMention(note)}>
            <LumeIcon name="note" size={15} />
            <span class="note-copy">
              <b>{note.title || client.tr("Untitled note", "Nota sem título")}</b>
              {#if note.body}<small>{note.body}</small>{/if}
            </span>
          </button>
        {:else}
          <p class="suggestion-empty">{client.tr("No matching notes found.", "Nenhuma nota encontrada.")}</p>
        {/each}
      </div>
    {:else if activeMention && activeMention.kind === "chat"}
      <div class="suggestions" role="listbox" aria-label={client.tr("Mention chat", "Mencionar chat")} transition:fly={{ y: 8, duration: 140, easing: cubicOut }}>
        {#each chatMentionCandidates as entry (entry.candidate.id)}
          <button class="chat-item" type="button" role="option" aria-selected="false" onclick={() => void pickChatMention(entry)}>
            <ThreadAvatar seed={entry.seed} label={entry.name} size={24} />
            <span class="chat-copy">
              <b>{entry.name}</b>
              <small><BrandIcon name={entry.candidate.agent} size={11} />{entry.candidate.project || entry.candidate.agentLabel}</small>
            </span>
          </button>
        {:else}
          <p class="suggestion-empty">{client.tr("No other open chats match.", "Nenhum outro chat aberto encontrado.")}</p>
        {/each}
      </div>
    {:else if activeMention && activeMention.kind === "file" && (pathResults.length || hasParentFolder)}
      <div class="suggestions" role="listbox" aria-label={client.tr("Files and folders", "Arquivos e pastas")} transition:fly={{ y: 8, duration: 140, easing: cubicOut }}>
        {#if hasParentFolder}
          <button class="path parent-dir" type="button" role="option" aria-selected="false" onclick={() => void goToParentFolder()}>
            <LumeIcon name="folder" size={15} />
            <span>.. ({client.tr("parent folder", "pasta anterior")})</span>
          </button>
        {/if}
        {#each pathResults as item (item.path)}
          <button class="path" type="button" role="option" aria-selected="false" onclick={() => void pickPathMention(item)}>
            {#if item.isDirectory}<LumeIcon name="folder" size={15} />{:else}<FileTypeIcon path={item.path} size={15} />{/if}
            <span>{item.path}</span>
          </button>
        {/each}
      </div>
    {/if}

    {#if (running && deliveries.includes("steer") && deliveries.includes("queue")) || models || contextUsage || promptIntent}
      <div class="tools">
        {#if models}
          <button class="model-chip" type="button" onclick={() => void openModels()}>
            <span>{currentModel?.displayName ?? models.model}</span>
            {#if models.reasoningEffort}<small>{effortLabel(models.reasoningEffort)}</small>{/if}
            <LumeIcon name="chevron-down" size={12} />
          </button>
        {/if}
        {#if contextUsage}
          <button
            class="context-chip level-{contextLevel}"
            type="button"
            aria-label={client.tr(`Context ${contextPercent}% used`, `Contexto ${contextPercent}% usado`)}
            onclick={() => (plusMenuOpen = !plusMenuOpen)}
          >
            <i class="ctx-dot" aria-hidden="true"></i>
            <span>{contextPercent}%</span>
            <small>{compactTokensLabel(contextTokens)}</small>
          </button>
        {/if}
        {#if promptIntent}
          <button class="intent-chip" type="button" onclick={() => (promptIntent = null)}>
            <LumeIcon name={promptIntent === "goal" ? "goal" : promptIntent === "planning" ? "mode-plan" : "task-list"} size={13} />
            <span>{promptIntentLabel(promptIntent, client.pt)}</span>
            <LumeIcon name="close" size={11} />
          </button>
        {/if}
        {#if running && deliveries.includes("steer") && deliveries.includes("queue")}
          <div class="delivery" role="group" aria-label={client.tr("While the agent works", "Enquanto o agente trabalha")}>
            <button class:on={delivery === "queue"} type="button" onclick={() => (client.deliveries = { ...client.deliveries, [id]: "queue" })}>{client.tr("Queue", "Fila")}</button>
            <button class:on={delivery === "steer"} type="button" onclick={() => (client.deliveries = { ...client.deliveries, [id]: "steer" })}>{client.tr("Steer now", "Direcionar agora")}</button>
          </div>
        {/if}
      </div>
    {/if}

    {#if attached.length || attachedNotes.length}
      <div class="attached">
        {#each attached as image, index (index)}
          <span class="attached-image"><img src={image.previewDataUrl} alt={image.name} /><button type="button" aria-label={client.tr(`Remove ${image.name}`, `Remover ${image.name}`)} onclick={() => removeAttachment(index)}><LumeIcon name="close" size={12} /></button></span>
        {/each}
        {#each attachedNotes as note (note.id)}
          <span class="attached-note">
            <LumeIcon name="note" size={13} />
            <span>{note.title || client.tr("Note", "Nota")}</span>
            <button type="button" aria-label={client.tr("Remove note", "Remover nota")} onclick={() => removeNote(note.id)}><LumeIcon name="close" size={11} /></button>
          </span>
        {/each}
      </div>
    {/if}

    <form class="field" class:sending onpaste={(event) => void paste(event)} onsubmit={(event) => { event.preventDefault(); void send(); }}>
      <div class="plus-wrap" bind:this={plusMenuWrap}>
        <button
          class="attach"
          class:open={plusMenuOpen}
          type="button"
          aria-haspopup="menu"
          aria-expanded={plusMenuOpen}
          aria-label={client.tr("More actions", "Mais ações")}
          disabled={sending}
          onclick={() => (plusMenuOpen = !plusMenuOpen)}
        >
          <LumeIcon name="plus" size={20} />
        </button>
        {#if canAttach}
          <input bind:this={fileInput} class="file-input" type="file" accept="image/*" multiple onchange={(event) => { void chooseFiles(event.currentTarget.files ?? []); event.currentTarget.value = ""; }} />
        {/if}

        {#if plusMenuOpen}
          <div class="plus-menu" role="menu" transition:fly={{ y: 10, duration: 160, easing: cubicOut }}>
            {#if canAttach}
              <button type="button" role="menuitem" disabled={sending || attached.length >= MAX_IMAGES} onclick={() => { plusMenuOpen = false; fileInput?.click(); }}>
                <LumeIcon name="image" size={17} />
                <span><strong>{client.tr("Attach image", "Anexar imagem")}</strong><small>{attached.length}/{MAX_IMAGES}</small></span>
              </button>
            {/if}
            <button type="button" role="menuitem" disabled={sending || attachedNotes.length >= 4} onclick={() => void insertTriggerFromMenu(`${triggers.files}note:`)}>
              <LumeIcon name="note" size={17} />
              <span><strong>{client.tr("Attach note", "Anexar nota")}</strong><small>{triggers.files}note:</small></span>
            </button>
            <div class="menu-quick-row">
              <button type="button" onclick={() => void insertTriggerFromMenu(triggers.chats)}>
                <code>{triggers.chats}</code>
                <span>{client.tr("Chat", "Chat")}</span>
              </button>
              <button type="button" onclick={() => void insertTriggerFromMenu(triggers.files)}>
                <code>{triggers.files}</code>
                <span>{client.tr("File", "Arquivo")}</span>
              </button>
              <button type="button" onclick={() => { plusMenuOpen = false; slashMenuDismissed = false; setDraft(triggers.commands); editor?.focus(); editor?.setCaretOffset(triggers.commands.length); }}>
                <code>{triggers.commands}</code>
                <span>{client.tr("Commands", "Comandos")}</span>
              </button>
            </div>

            {#if supportsCompact}
              <div class="menu-sep" role="separator"></div>
              <button type="button" role="menuitem" disabled={!canCompact} onclick={() => void compactContext()}>
                <LumeIcon name="compact" size={17} />
                <span>
                  <strong>{compactStarting ? client.tr("Compacting…", "Compactando…") : client.tr("Compact context", "Compactar contexto")}</strong>
                  <small>
                    {contextTokens
                      ? `${contextPercent}% ${client.tr("used", "usado")} · ${compactTokensLabel(contextTokens)}`
                      : canCompact
                        ? client.tr("Summarize the conversation", "Resumir a conversa")
                        : client.tr("Available when idle", "Disponível quando parado")}
                  </small>
                </span>
              </button>
            {/if}

            {#if session.agent === "codex" && session.controlOrigin === "lume"}
              <button
                type="button"
                role="menuitemcheckbox"
                aria-checked={compaction.codexAutoCompactEnabled}
                class="menu-toggle"
                onclick={() => updateCompaction({ codexAutoCompactEnabled: !compaction.codexAutoCompactEnabled })}
              >
                <LumeIcon name="compact" size={17} />
                <span>
                  <strong>{client.tr("Compact early", "Compactar antecipadamente")}</strong>
                  <small>{client.tr(`When idle at ${compaction.codexAutoCompactPercent}%`, `Quando parado com ${compaction.codexAutoCompactPercent}%`)}</small>
                </span>
                <i class="switch" class:on={compaction.codexAutoCompactEnabled} aria-hidden="true"></i>
              </button>
              {#if compaction.codexAutoCompactEnabled}
                <div class="menu-stepper">
                  <span>{client.tr("Threshold", "Limite")}</span>
                  <div class="stepper-controls">
                    <button type="button" aria-label="-5%" disabled={compaction.codexAutoCompactPercent <= 50} onclick={() => stepCodexCompactPercent(-5)}>−</button>
                    <b>{compaction.codexAutoCompactPercent}%</b>
                    <button type="button" aria-label="+5%" disabled={compaction.codexAutoCompactPercent >= 95} onclick={() => stepCodexCompactPercent(5)}>+</button>
                  </div>
                </div>
              {/if}
            {/if}

            {#if compactsHeavyChats}
              <button
                type="button"
                role="menuitemcheckbox"
                aria-checked={compaction.autoCompactEnabled}
                class="menu-toggle"
                onclick={() => updateCompaction({ autoCompactEnabled: !compaction.autoCompactEnabled })}
              >
                <LumeIcon name="compact" size={17} />
                <span>
                  <strong>{client.tr("Compact heavy chats", "Compactar chats pesados")}</strong>
                  <small>{client.tr(`Above ${formatTokenThreshold(compaction.autoCompactTokens)} tokens`, `Acima de ${formatTokenThreshold(compaction.autoCompactTokens)} tokens`)}</small>
                </span>
                <i class="switch" class:on={compaction.autoCompactEnabled} aria-hidden="true"></i>
              </button>
              {#if compaction.autoCompactEnabled}
                <div class="menu-stepper">
                  <span>{client.tr("Threshold", "Limite")}</span>
                  <div class="stepper-controls">
                    <button type="button" aria-label="-10k" disabled={compaction.autoCompactTokens <= MIN_CONTEXT_TOKEN_THRESHOLD} onclick={() => stepAutoCompactTokens(-10)}>−</button>
                    <b>{formatTokenThreshold(compaction.autoCompactTokens)}</b>
                    <button type="button" aria-label="+10k" disabled={compaction.autoCompactTokens >= MAX_CONTEXT_TOKEN_THRESHOLD} onclick={() => stepAutoCompactTokens(10)}>+</button>
                  </div>
                </div>
              {/if}
            {/if}

            {#if supportsMcp}
              <div class="menu-sep" role="separator"></div>
              <button type="button" role="menuitem" onclick={() => { plusMenuOpen = false; mcpSheetOpen = true; }}>
                <LumeIcon name="server" size={17} />
                <span><strong>MCP</strong><small>{client.tr("Servers, sign-in & tools", "Servidores, login e ferramentas")}</small></span>
              </button>
            {/if}
          </div>
        {/if}
      </div>

      <RichPromptEditor
        bind:this={editor}
        value={draft}
        {triggers}
        language={client.language}
        {placeholder}
        ariaLabel={placeholder}
        disabled={sending}
        knownChats={knownInlineChats}
        onInput={(text, caret) => {
          setDraft(text);
          slashMenuDismissed = false;
          trackMention(text, caret);
        }}
        onChipsChange={handleChipsChange}
        onClick={() => trackMention()}
        onCaretChange={(caret) => trackMention(draft, caret)}
      />

      <button class="send" type="submit" disabled={!canSend} aria-label={sending ? client.tr("Sending prompt", "Enviando prompt") : client.tr("Send prompt", "Enviar prompt")}>
        {#if sending}<i class="spinner" aria-hidden="true"></i>{:else}<LumeIcon name="send" size={18} />{/if}
      </button>
    </form>
  {:else if !permission && !question}
    <p class="unavailable">{sessionScopes.includes("prompt")
      ? client.tr("This session cannot receive messages from the phone.", "Esta sessão não recebe mensagens pelo celular.")
      : client.tr("Prompts are off for this phone. Turn them on in Lume on your computer.", "Os prompts estão desligados para este celular. Ative no Lume do computador.")}</p>
  {/if}
</div>

{#if mcpSheetOpen}
  <MobileMcpSheet {client} {session} onClose={() => (mcpSheetOpen = false)} />
{/if}

{#if modelSheet && models}
  <div class="dialog-backdrop" transition:fade={{ duration: 150 }} onclick={(event) => { if (event.target === event.currentTarget) modelSheet = false; }} role="presentation">
    <div class="dialog sheet" role="dialog" aria-modal="true" aria-labelledby="model-title" transition:fly={{ y: 30, duration: 200, easing: cubicOut }}>
      <strong id="model-title">{client.tr("Model", "Modelo")}</strong>
      <div class="model-list">
        {#each models.models as option (option.model)}
          <button class:on={pickedModel === option.model} type="button" onclick={() => { pickedModel = option.model; if (!option.supportedReasoningEfforts.some((effort) => effort.value === pickedEffort)) pickedEffort = option.defaultReasoningEffort; }}>
            <span><b>{option.displayName}</b>{#if option.description}<small>{option.description}</small>{/if}</span>
            {#if pickedModel === option.model}<LumeIcon name="check" size={16} />{/if}
          </button>
        {/each}
      </div>
      {#if pickedOption?.supportedReasoningEfforts.length}
        <span class="sheet-label">{client.tr("Reasoning effort", "Esforço de raciocínio")}</span>
        {@const efforts = pickedOption.supportedReasoningEfforts.map((effort) => effort.value)}
        {@const effortIndex = Math.max(0, efforts.indexOf(pickedEffort))}
        {@const effortRatio = efforts.length > 1 ? effortIndex / (efforts.length - 1) : 0}
        <div class:max={pickedEffort.toLowerCase() === "max"} class:ultra={["ultra", "ultracode"].includes(pickedEffort.toLowerCase())} class="effort-field"
          style={`--effort-tone:${effortTone(pickedEffort)};--effort-progress:${effortRatio * 100}%;--effort-ratio:${effortRatio};`}>
          <b class="effort-value" aria-live="polite">{effortLabel(pickedEffort) || pickedEffort}</b>
          <div class="effort-track">
            <span class="effort-progress" aria-hidden="true"></span>
            <span class="effort-thumb" aria-hidden="true"></span>
            <input type="range" min="0" max={Math.max(0, efforts.length - 1)} step="1" value={effortIndex}
              aria-label={client.tr("Reasoning effort", "Esforço de raciocínio")} aria-valuetext={effortLabel(pickedEffort) || pickedEffort}
              oninput={(event) => { pickedEffort = efforts[Number(event.currentTarget.value)] ?? pickedEffort; }} />
          </div>
        </div>
      {/if}
      {#if modelLocked}
        <p class="sheet-note">{client.tr("Wait for Claude to finish before changing the model or the effort.", "Espere o Claude terminar para mudar o modelo ou o esforço.")}</p>
      {/if}
      <div class="dialog-actions">
        <button type="button" onclick={() => (modelSheet = false)}>{client.tr("Cancel", "Cancelar")}</button>
        <button class="primary" type="button" disabled={savingModel || modelLocked} onclick={() => void applyModel()}>{savingModel ? client.tr("Saving…", "Salvando…") : client.tr("Apply", "Aplicar")}</button>
      </div>
    </div>
  </div>
{/if}

{#if takeover}
  <div class="dialog-backdrop" transition:fade={{ duration: 150 }} onclick={(event) => { if (event.target === event.currentTarget) takeover = false; }} role="presentation">
    <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="takeover-title" transition:fly={{ y: 24, duration: 200, easing: cubicOut }}>
      <small>{client.tr("External CLI", "CLI externa")}</small>
      <strong id="takeover-title">{client.tr("Take control from Lume?", "Assumir o controle pelo Lume?")}</strong>
      <p>{running
        ? client.tr("This agent is still working. Lume will stop the external CLI, reopen the same thread in a managed terminal on your computer, and then send this message.", "Este agente ainda está trabalhando. O Lume vai parar a CLI externa, reabrir a mesma conversa num terminal gerenciado no computador e então enviar esta mensagem.")
        : client.tr("Lume will close the external CLI, reopen the same thread in a managed terminal on your computer, and then send this message.", "O Lume vai fechar a CLI externa, reabrir a mesma conversa num terminal gerenciado no computador e então enviar esta mensagem.")}</p>
      <div class="dialog-actions">
        <button type="button" onclick={() => (takeover = false)}>{client.tr("Cancel", "Cancelar")}</button>
        <button class="primary" type="button" disabled={sending} onclick={() => void send(true)}>{sending ? client.tr("Taking control…", "Assumindo…") : client.tr("Take control & send", "Assumir e enviar")}</button>
      </div>
    </div>
  </div>
{/if}

<style>
  .composer { position: relative; padding: 8px 10px calc(var(--safe-bottom) + 10px); display: grid; gap: 8px; border-top: 1px solid var(--workspace-line); background: color-mix(in srgb, var(--workspace-sidebar) 92%, transparent); backdrop-filter: blur(14px); -webkit-backdrop-filter: blur(14px); }
  .permission { padding: 12px; display: grid; gap: 9px; border: 1px solid color-mix(in srgb, #d0903f 40%, var(--workspace-line)); border-radius: 16px; background: color-mix(in srgb, #d0903f 8%, var(--workspace-raised)); }
  .permission.risk-high { border-color: color-mix(in srgb, #d0645c 50%, var(--workspace-line)); background: color-mix(in srgb, #d0645c 8%, var(--workspace-raised)); }
  .permission header { display: flex; align-items: flex-start; gap: 8px; color: #d39a4c; }
  .permission header strong { color: var(--workspace-strong); font-size: 14.5px; line-height: 1.35; }
  .permission code { max-height: 120px; padding: 8px 10px; overflow: auto; border-radius: 10px; color: var(--workspace-strong); background: var(--workspace-code); font: 12.5px/1.45 var(--lume-font-code, monospace); white-space: pre-wrap; overflow-wrap: anywhere; }
  .actions { display: flex; flex-wrap: wrap; gap: 6px; }
  .actions button { min-height: 42px; padding: 6px 12px; display: inline-flex; align-items: center; justify-content: center; gap: 7px; flex: 1 1 30%; border: 1px solid var(--workspace-line); border-radius: 12px; color: var(--workspace-strong); background: var(--workspace-raised); font-size: 13.5px; font-weight: 700; }
  .actions button.allow { border-color: transparent; color: var(--workspace-on-accent); background: var(--workspace-accent); }
  .actions button.deny { color: #d76e66; }
  .note { margin: 0; color: var(--workspace-muted); font-size: 12.5px; }
  .question { max-height: 46vh; padding: 12px; display: grid; gap: 12px; overflow-y: auto; border: 1px solid color-mix(in srgb, var(--workspace-accent) 35%, var(--workspace-line)); border-radius: 16px; background: var(--workspace-raised); }
  .question-item { display: grid; gap: 6px; }
  .question-item > small { color: var(--workspace-accent); font-size: 11.5px; font-weight: 750; letter-spacing: .03em; text-transform: uppercase; }
  .question-item > strong { color: var(--workspace-strong); font-size: 14.5px; line-height: 1.4; }
  .options { display: grid; gap: 6px; }
  .options button { padding: 10px; display: flex; align-items: flex-start; gap: 10px; border: 1px solid var(--workspace-line); border-radius: 12px; color: var(--workspace-strong); background: var(--workspace-bg); text-align: left; font-size: 14px; }
  .options button.selected { border-color: var(--workspace-accent); background: var(--workspace-accent-soft); }
  .options b { width: 24px; height: 24px; display: grid; place-items: center; flex: 0 0 auto; border-radius: 8px; color: var(--workspace-accent); background: var(--workspace-accent-soft); font-size: 12.5px; }
  .options span { display: grid; gap: 2px; }
  .options small { color: var(--workspace-muted); font-size: 12.5px; }
  .answer { height: 42px; border: 0; border-radius: 12px; color: var(--workspace-on-accent); background: var(--workspace-accent); font-weight: 720; }

  .heavy-context { padding: 9px 10px 9px 12px; display: flex; align-items: center; gap: 8px; border: 1px solid color-mix(in srgb, #d6a24d 40%, var(--workspace-line)); border-radius: 14px; background: color-mix(in srgb, #d6a24d 10%, var(--workspace-raised)); }
  .heavy-copy { flex: 1; color: var(--workspace-strong); font-size: 12.5px; line-height: 1.35; }
  .heavy-compact { height: 32px; padding: 0 11px; flex: 0 0 auto; border: 0; border-radius: 9px; color: var(--workspace-on-accent); background: var(--workspace-accent); font-size: 12px; font-weight: 720; }
  .heavy-compact:disabled { opacity: .5; }
  .heavy-dismiss { width: 28px; height: 28px; display: grid; place-items: center; flex: 0 0 auto; border: 0; border-radius: 8px; color: var(--workspace-muted); background: transparent; }

  .suggestions { max-height: 38vh; padding: 5px; display: grid; gap: 2px; overflow-y: auto; border: 1px solid var(--workspace-line); border-radius: 16px; background: var(--workspace-raised); box-shadow: 0 -8px 26px rgba(0, 0, 0, .2); }
  .suggestions button { min-height: 44px; padding: 7px 10px; display: grid; grid-template-columns: auto minmax(0, 1fr); align-items: center; gap: 10px; border: 0; border-radius: 11px; color: var(--workspace-strong); background: transparent; text-align: left; }
  .suggestions button:active { background: var(--workspace-subtle); }
  .suggestions code { color: var(--workspace-accent); font: 700 13.5px var(--lume-font-code, monospace); }
  .suggestions span { min-width: 0; overflow: hidden; color: var(--workspace-muted); font-size: 12.5px; text-overflow: ellipsis; white-space: nowrap; }
  .suggestions .path span { color: var(--workspace-strong); font: 13px var(--lume-font-code, monospace); direction: rtl; text-align: left; }
  .suggestions .parent-dir span { direction: ltr; color: var(--workspace-muted); }
  .suggestions .chat-copy, .suggestions .note-copy { display: grid; gap: 2px; }
  .suggestions .chat-copy b, .suggestions .note-copy b { color: var(--workspace-strong); font-size: 13.5px; font-weight: 700; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .suggestions .chat-copy small, .suggestions .note-copy small { display: flex; align-items: center; gap: 5px; color: var(--workspace-muted); font-size: 11.5px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .suggestion-empty { margin: 8px 12px; color: var(--workspace-muted); font-size: 12.5px; }

  .tools { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; }
  .model-chip, .context-chip, .intent-chip { height: 32px; padding: 0 10px; display: inline-flex; align-items: center; gap: 5px; border: 1px solid var(--workspace-line); border-radius: 11px; color: var(--workspace-strong); background: var(--workspace-raised); font-size: 12.5px; font-weight: 680; }
  .model-chip small, .context-chip small { color: var(--workspace-muted); font-size: 11.5px; font-weight: 600; }
  .context-chip .ctx-dot { width: 7px; height: 7px; border-radius: 50%; background: #57b380; }
  .context-chip.level-warn { border-color: color-mix(in srgb, #d6a24d 45%, var(--workspace-line)); }
  .context-chip.level-warn .ctx-dot { background: #d6a24d; }
  .context-chip.level-danger { border-color: color-mix(in srgb, #d0645c 50%, var(--workspace-line)); color: #e2867e; }
  .context-chip.level-danger .ctx-dot { background: #d0645c; }
  .intent-chip { border-color: color-mix(in srgb, var(--workspace-accent) 45%, var(--workspace-line)); color: var(--workspace-accent); background: var(--workspace-accent-soft); }

  .attached { display: flex; align-items: center; gap: 8px; overflow-x: auto; padding-bottom: 2px; }
  .attached-image { position: relative; width: 58px; height: 58px; flex: 0 0 auto; overflow: hidden; border: 1px solid var(--workspace-line); border-radius: 12px; }
  .attached-image img { width: 100%; height: 100%; object-fit: cover; }
  .attached-image button { position: absolute; top: 3px; right: 3px; width: 22px; height: 22px; padding: 0; display: grid; place-items: center; border: 0; border-radius: 50%; color: #fff; background: rgba(0, 0, 0, .6); }
  .attached-note { height: 34px; padding: 0 6px 0 10px; display: inline-flex; align-items: center; gap: 6px; flex: 0 0 auto; border: 1px solid var(--workspace-line); border-radius: 11px; color: var(--workspace-strong); background: var(--workspace-raised); font-size: 12.5px; font-weight: 650; }
  .attached-note span { max-width: 150px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .attached-note button { width: 24px; height: 24px; display: grid; place-items: center; border: 0; border-radius: 7px; color: var(--workspace-muted); background: transparent; }

  .field { min-height: 52px; padding: 5px; display: flex; align-items: flex-end; gap: 6px; border: 1px solid var(--workspace-line); border-radius: 24px; background: var(--workspace-raised); transition: border-color 180ms ease, box-shadow 180ms ease; }
  .field:focus-within { border-color: color-mix(in srgb, var(--workspace-accent) 55%, var(--workspace-line)); box-shadow: 0 0 0 3px color-mix(in srgb, var(--workspace-accent) 14%, transparent); }
  .field :global(.rich-prompt-editor) { min-height: 40px; max-height: 168px; padding: 8px 4px 8px 6px; font-size: 16px; line-height: 1.42; }
  .field :global(.rich-prompt-editor.is-empty::before) { top: 8px; left: 6px; }
  .field :global(.inline-prompt-chip) { height: 24px; font-size: 12.5px; vertical-align: -5px; }
  .field :global(.inline-chip-mode) { font-size: 9.5px; padding: 2px 5px; }

  .plus-wrap { position: relative; flex: 0 0 auto; }
  .attach, .send { width: 40px; height: 40px; display: grid; place-items: center; flex: 0 0 auto; border: 0; border-radius: 50%; }
  .attach { color: var(--workspace-muted); background: var(--workspace-subtle); }
  .attach :global(svg) { transition: transform 200ms var(--ease-ios); }
  .attach.open { color: var(--workspace-accent); background: var(--workspace-accent-soft); }
  .attach.open :global(svg) { transform: rotate(45deg); }
  .send { color: var(--workspace-on-accent); background: var(--workspace-accent); box-shadow: 0 3px 10px color-mix(in srgb, var(--workspace-accent) 30%, transparent); }
  .send:disabled { opacity: .38; box-shadow: none; }
  .file-input { display: none; }

  .plus-menu { position: absolute; left: 0; bottom: calc(100% + 12px); z-index: 30; width: min(304px, calc(100vw - 24px)); padding: 6px; display: grid; gap: 3px; border: 1px solid var(--workspace-line); border-radius: 18px; background: color-mix(in srgb, var(--workspace-raised) 96%, transparent); backdrop-filter: blur(22px) saturate(160%); -webkit-backdrop-filter: blur(22px) saturate(160%); box-shadow: 0 18px 44px rgba(0, 0, 0, .34); }
  .plus-menu > button { width: 100%; min-height: 44px; padding: 7px 10px; display: flex; align-items: center; gap: 11px; border: 0; border-radius: 12px; color: var(--workspace-strong); background: transparent; text-align: left; }
  .plus-menu > button:active:not(:disabled) { background: var(--workspace-subtle); }
  .plus-menu > button:disabled { opacity: .42; }
  .plus-menu > button > span { min-width: 0; flex: 1; display: grid; gap: 1px; }
  .plus-menu strong { color: var(--workspace-strong); font-size: 13.5px; font-weight: 700; }
  .plus-menu small { color: var(--workspace-muted); font-size: 11.5px; }
  .menu-sep { height: 1px; margin: 3px 8px; background: var(--workspace-line); }
  .menu-quick-row { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 5px; padding: 2px 4px; }
  .menu-quick-row button { height: 38px; padding: 0 6px; display: inline-flex; align-items: center; justify-content: center; gap: 5px; border: 1px solid var(--workspace-line); border-radius: 11px; color: var(--workspace-strong); background: var(--workspace-bg); font-size: 12px; font-weight: 680; }
  .menu-quick-row code { color: var(--workspace-accent); font: 800 13px var(--lume-font-code, monospace); }

  .menu-toggle .switch { position: relative; width: 38px; height: 22px; flex: 0 0 auto; border-radius: 999px; background: var(--workspace-line); transition: background-color 200ms var(--ease-ios); }
  .menu-toggle .switch::after { position: absolute; top: 2px; left: 2px; width: 18px; height: 18px; border-radius: 50%; background: #fff; box-shadow: 0 1px 3px rgba(0, 0, 0, .25); content: ""; transition: transform 220ms var(--ease-spring); }
  .menu-toggle .switch.on { background: var(--workspace-accent); }
  .menu-toggle .switch.on::after { transform: translateX(16px); }
  .menu-stepper { padding: 4px 10px 6px; display: flex; align-items: center; justify-content: space-between; gap: 8px; color: var(--workspace-muted); font-size: 12px; font-weight: 640; }
  .stepper-controls { display: inline-flex; align-items: center; gap: 6px; }
  .stepper-controls button { width: 30px; height: 30px; display: grid; place-items: center; border: 1px solid var(--workspace-line); border-radius: 9px; color: var(--workspace-strong); background: var(--workspace-bg); font-size: 16px; font-weight: 700; }
  .stepper-controls button:disabled { opacity: .4; }
  .stepper-controls b { min-width: 44px; text-align: center; color: var(--workspace-strong); font-size: 12.5px; font-variant-numeric: tabular-nums; }

  .sheet { max-height: 80vh; overflow-y: auto; }
  .model-list { display: grid; gap: 4px; }
  .model-list button { min-height: 52px; padding: 8px 12px; display: flex; align-items: center; justify-content: space-between; gap: 10px; border: 1px solid var(--workspace-line); border-radius: 13px; color: var(--workspace-strong); background: transparent; text-align: left; }
  .model-list button.on { border-color: color-mix(in srgb, var(--workspace-strong) 38%, var(--workspace-line)); background: var(--workspace-subtle); color: var(--workspace-strong); }
  .model-list span { display: grid; gap: 2px; }
  .model-list b { color: var(--workspace-strong); font-size: 14.5px; }
  .model-list small { color: var(--workspace-muted); font-size: 10.5px; line-height: 1.35; font-weight: 500; letter-spacing: 0; text-transform: none; }
  .sheet-note { margin: 0; color: var(--workspace-muted); font-size: 12.5px; line-height: 1.4; }
  .sheet-label { margin-top: 6px; color: var(--workspace-muted); font-size: 12.5px; font-weight: 700; }
  .effort-field { display: grid; gap: 4px; padding: 0 4px; }
  .effort-value { color: var(--workspace-strong); font-size: 13px; font-weight: 700; text-transform: capitalize; }
  .effort-track { position: relative; height: 44px; margin: 0 12px; display: flex; align-items: center; isolation: isolate; }
  .effort-track::before, .effort-progress { position: absolute; right: 0; left: 0; height: 12px; border-radius: 999px; content: ""; }
  .effort-track::before { border: 1px solid color-mix(in srgb, var(--workspace-muted) 16%, var(--workspace-line)); background: color-mix(in srgb, var(--workspace-muted) 14%, transparent); }
  .effort-progress { z-index: 0; background: linear-gradient(90deg, #4e98ca, var(--effort-tone)); transform: scaleX(var(--effort-ratio)); transform-origin: left; transition: transform 240ms cubic-bezier(.16, 1, .3, 1), background 180ms ease; }
  .effort-thumb { position: absolute; z-index: 1; left: var(--effort-progress); box-sizing: border-box; width: 28px; height: 28px; border: 4px solid var(--workspace-raised); border-radius: 50%; background: var(--effort-tone); box-shadow: 0 0 0 1px color-mix(in srgb, var(--effort-tone) 76%, transparent), 0 4px 10px rgba(0, 0, 0, .2); pointer-events: none; transform: translateX(-50%); transition: left 240ms cubic-bezier(.16, 1, .3, 1), background 180ms ease; }
  .effort-track input { position: absolute; z-index: 2; inset: 0; width: 100%; height: 100%; margin: 0; appearance: none; opacity: 0; cursor: pointer; -webkit-tap-highlight-color: transparent; touch-action: pan-y; }
  .delivery { display: inline-flex; justify-self: start; gap: 2px; padding: 3px; border-radius: 11px; background: var(--workspace-subtle); }
  .delivery button { height: 32px; padding: 0 11px; border: 0; border-radius: 8px; color: var(--workspace-muted); background: transparent; font-size: 12px; font-weight: 680; }
  .delivery button.on { color: var(--workspace-strong); background: var(--workspace-raised); box-shadow: 0 1px 3px rgba(0, 0, 0, .18); }

  .unavailable { margin: 4px 6px; color: var(--workspace-muted); font-size: 13px; text-align: center; }
  .spinner { width: 16px; height: 16px; border: 2px solid rgba(255, 255, 255, .35); border-top-color: currentColor; border-radius: 50%; animation: spin 700ms linear infinite; }
  .dialog-backdrop { position: fixed; z-index: 35; inset: 0; padding: 16px; display: grid; align-items: end; background: rgba(4, 9, 6, .52); backdrop-filter: blur(8px); -webkit-backdrop-filter: blur(8px); }
  .dialog { padding: 20px 18px calc(var(--safe-bottom) + 16px); display: grid; gap: 8px; border: 1px solid var(--workspace-line); border-radius: 24px; background: var(--workspace-raised); box-shadow: 0 18px 46px rgba(0, 0, 0, .35); }
  .dialog small { color: var(--workspace-accent); font-size: 11.5px; font-weight: 750; letter-spacing: .04em; text-transform: uppercase; }
  .dialog strong { color: var(--workspace-strong); font-size: 18px; }
  .dialog p { margin: 0 0 6px; color: var(--workspace-muted); font-size: 14px; line-height: 1.5; }
  .dialog-actions { display: flex; gap: 8px; }
  .dialog-actions button { height: 46px; flex: 1; border: 1px solid var(--workspace-line); border-radius: 13px; color: var(--workspace-strong); background: transparent; font-weight: 700; }
  .dialog-actions button:disabled { opacity: .45; }
  .dialog-actions .primary { border-color: transparent; color: var(--workspace-on-accent); background: var(--workspace-accent); }
  @keyframes spin { to { transform: rotate(360deg); } }
  /* The remove button keeps its small look; its touch area reaches 44px. */
  .attached-image button::after { content: ""; position: absolute; inset: -11px; }
</style>
