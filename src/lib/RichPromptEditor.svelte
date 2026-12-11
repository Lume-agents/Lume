<script lang="ts">
  import type { ChatMentionMode, ComposerTriggers } from "$lib/domain";
  import type { Language } from "$lib/i18n";
  import { defaultComposerTriggers, normalizeComposerTriggers } from "$lib/composerTriggers";
  import {
    chipTokenText,
    hydratePromptSegments,
    nextChatMentionMode,
    nextChipId,
    renderFileChipIconSvg,
    renderMiniAvatarSvg,
    splitFileChipDisplay,
    type InlineChatChip,
    type InlineFileChip,
    type InlinePromptChip,
    type PromptSegment,
  } from "$lib/richPromptModel";

  let {
    value = $bindable(""),
    triggers = defaultComposerTriggers,
    language = "en",
    placeholder = "",
    disabled = false,
    title = undefined,
    ariaLabel = undefined,
    knownChats = [],
    onInput,
    onChipsChange,
    onKeydown,
    onClick,
    onCaretChange,
  }: {
    value?: string;
    triggers?: ComposerTriggers;
    language?: Language;
    placeholder?: string;
    disabled?: boolean;
    title?: string;
    ariaLabel?: string;
    knownChats?: readonly Omit<InlineChatChip, "id">[];
    onInput?: (text: string, caret: number) => void;
    onChipsChange?: (chips: InlinePromptChip[]) => void;
    onKeydown?: (event: KeyboardEvent) => void;
    onClick?: (event: MouseEvent) => void;
    onCaretChange?: (caret: number) => void;
  } = $props();

  let editorEl = $state<HTMLDivElement | null>(null);
  let chipMap = new Map<string, InlinePromptChip>();
  let lastKnownFiles = new Map<string, Omit<InlineFileChip, "id">>();
  let lastKnownChats = new Map<string, Omit<InlineChatChip, "id">>();
  let lastSyncedValue = "";
  let lastRenderedTriggerKey = "";
  let isEmpty = $state(true);

  const resolvedTriggers = $derived(normalizeComposerTriggers(triggers));

  function tr(english: string, portuguese: string) {
    return language === "pt-BR" ? portuguese : english;
  }

  function modeLabel(mode: ChatMentionMode): string {
    if (mode === "context") return tr("Context", "Contexto");
    if (mode === "direct") return tr("Direct", "Direto");
    return tr("Auto", "Auto");
  }

  function modeTitle(mode: ChatMentionMode, name: string): string {
    if (mode === "context") {
      return tr(
        `Context only: ${name} is read-only and will not be triggered. Click to switch to Direct.`,
        `Só contexto: ${name} é apenas referência e não será acionado. Clique para mudar para Direto.`,
      );
    }
    if (mode === "direct") {
      return tr(
        `Direct send: sends this prompt + context straight to ${name}. Click to switch to Auto.`,
        `Envio direto: envia este prompt + contexto direto para ${name}. Clique para mudar para Auto.`,
      );
    }
    return tr(
      `Auto: reads ${name}'s context and lets this agent delegate if you asked. Click to switch to Context only.`,
      `Auto: lê o contexto de ${name} e permite delegar se você pediu. Clique para mudar para Só contexto.`,
    );
  }

  function rememberChip(chip: InlinePromptChip) {
    if (chip.kind === "chat") {
      const { id: _id, ...rest } = chip;
      lastKnownChats.set(chip.sessionId, rest);
    } else {
      const { id: _id, ...rest } = chip;
      lastKnownFiles.set(chip.path, rest);
    }
  }

  function isChipElement(node: Node | null): node is HTMLSpanElement {
    return node instanceof HTMLElement && node.dataset.chipId !== undefined;
  }

  function isSentinelBr(node: Node | null): boolean {
    return node instanceof HTMLBRElement && node.dataset.sentinel === "1";
  }

  function cleanDomText(raw: string | null | undefined): string {
    return (raw ?? "").replace(/\u200B/g, "").replace(/\u00A0/g, " ");
  }

  /**
   * WebKitGTK/Chromium keep a trailing placeholder `<br>` at the end of a `contenteditable` block
   * (e.g. `[Text("/"), <br>]`). That final `<br>` is visual only and must NOT serialize as `"\n"`,
   * otherwise single-line triggers like `/` see `"/\n"` and fail to open the slash command menu.
   */
  function isIgnoredBr(node: Node, parent: Node, index: number): boolean {
    if (!(node instanceof HTMLBRElement)) return false;
    if (isSentinelBr(node)) return true;
    for (let j = index + 1; j < parent.childNodes.length; j += 1) {
      const sibling = parent.childNodes[j];
      if (isSentinelBr(sibling)) continue;
      if (sibling.nodeType === Node.TEXT_NODE && cleanDomText(sibling.nodeValue) === "") continue;
      return false;
    }
    return true;
  }

  function createChipElement(chip: InlinePromptChip, animate = false): HTMLSpanElement {
    const el = document.createElement("span");
    el.contentEditable = "false";
    el.dataset.chipId = chip.id;
    el.dataset.chipKind = chip.kind;
    el.className = chip.kind === "chat"
      ? `inline-prompt-chip kind-chat mode-${chip.mode}${animate ? " chip-pop" : ""}`
      : `inline-prompt-chip kind-file${chip.isDirectory ? " is-dir" : ""}${animate ? " chip-pop" : ""}`;

    if (chip.kind === "chat") {
      el.dataset.mode = chip.mode;
      el.title = modeTitle(chip.mode, chip.name);

      const main = document.createElement("span");
      main.className = "inline-chip-main";
      main.dataset.chipAction = "cycle";
      main.innerHTML = renderMiniAvatarSvg(chip.seed, 15);

      const label = document.createElement("span");
      label.className = "inline-chip-label";
      label.textContent = `${resolvedTriggers.chats}${chip.name}`;
      main.appendChild(label);

      const badge = document.createElement("em");
      badge.className = "inline-chip-mode";
      badge.textContent = modeLabel(chip.mode);
      main.appendChild(badge);
      el.appendChild(main);
    } else {
      el.title = `${resolvedTriggers.files}${chip.path}`;
      const main = document.createElement("span");
      main.className = "inline-chip-main";
      main.innerHTML = renderFileChipIconSvg(chip.isDirectory, 11);

      const pathWrap = document.createElement("span");
      pathWrap.className = "inline-chip-path";

      const trig = document.createElement("span");
      trig.className = "inline-chip-trigger";
      trig.textContent = resolvedTriggers.files;
      pathWrap.appendChild(trig);

      const { dir, name } = splitFileChipDisplay(chip.path);
      if (dir) {
        const dirSpan = document.createElement("span");
        dirSpan.className = "inline-chip-dir";
        dirSpan.textContent = dir;
        pathWrap.appendChild(dirSpan);
      }
      const nameSpan = document.createElement("span");
      nameSpan.className = "inline-chip-name";
      nameSpan.textContent = name;
      pathWrap.appendChild(nameSpan);
      main.appendChild(pathWrap);
      el.appendChild(main);
    }

    return el;
  }

  function updateChatChipElement(el: HTMLSpanElement, chip: InlineChatChip) {
    el.className = `inline-prompt-chip kind-chat mode-${chip.mode}`;
    el.dataset.mode = chip.mode;
    el.title = modeTitle(chip.mode, chip.name);
    const label = el.querySelector<HTMLElement>(".inline-chip-label");
    if (label) label.textContent = `${resolvedTriggers.chats}${chip.name}`;
    const badge = el.querySelector<HTMLElement>(".inline-chip-mode");
    if (badge) badge.textContent = modeLabel(chip.mode);
  }

  function readDomState(root: HTMLElement): { text: string; chips: InlinePromptChip[] } {
    const chips: InlinePromptChip[] = [];
    const parts: string[] = [];

    const walk = (parent: Node) => {
      const children = parent.childNodes;
      for (let i = 0; i < children.length; i += 1) {
        const node = children[i];
        if (isIgnoredBr(node, parent, i)) continue;
        if (isChipElement(node)) {
          const chip = chipMap.get(node.dataset.chipId ?? "");
          if (chip) {
            chips.push(chip);
            parts.push(chipTokenText(chip, resolvedTriggers));
          }
          continue;
        }
        if (node.nodeType === Node.TEXT_NODE) {
          parts.push(cleanDomText(node.nodeValue));
          continue;
        }
        if (node instanceof HTMLBRElement) {
          parts.push("\n");
          continue;
        }
        if (node instanceof HTMLElement) {
          const isBlock = node.tagName === "DIV" || node.tagName === "P";
          if (isBlock && parts.length > 0 && !parts[parts.length - 1].endsWith("\n")) {
            parts.push("\n");
          }
          walk(node);
        }
      }
    };

    walk(root);
    return { text: parts.join(""), chips };
  }

  function measureDomPoint(root: HTMLElement, targetNode: Node, targetOffset: number): number {
    let offset = 0;
    let found = false;

    const walk = (parent: Node) => {
      if (found) return;
      if (parent === targetNode) {
        const children = parent.childNodes;
        const limit = Math.min(targetOffset, children.length);
        for (let i = 0; i < limit; i += 1) {
          addFullNode(children[i], parent, i);
        }
        found = true;
        return;
      }

      const children = parent.childNodes;
      for (let i = 0; i < children.length; i += 1) {
        if (found) return;
        const node = children[i];
        if (node === targetNode) {
          if (node.nodeType === Node.TEXT_NODE) {
            offset += cleanDomText((node.nodeValue ?? "").slice(0, targetOffset)).length;
            found = true;
            return;
          }
          if (isChipElement(node)) {
            const chip = chipMap.get(node.dataset.chipId ?? "");
            if (chip && targetOffset > 0) offset += chipTokenText(chip, resolvedTriggers).length;
            found = true;
            return;
          }
          walk(node);
          return;
        }
        if (isChipElement(node)) {
          const chip = chipMap.get(node.dataset.chipId ?? "");
          if (node.contains(targetNode)) {
            if (chip) offset += chipTokenText(chip, resolvedTriggers).length;
            found = true;
            return;
          }
          if (chip) offset += chipTokenText(chip, resolvedTriggers).length;
          continue;
        }
        if (node.nodeType === Node.TEXT_NODE) {
          offset += cleanDomText(node.nodeValue).length;
          continue;
        }
        if (isIgnoredBr(node, parent, i)) continue;
        if (node instanceof HTMLBRElement) {
          offset += 1;
          continue;
        }
        if (node instanceof HTMLElement) {
          const isBlock = node.tagName === "DIV" || node.tagName === "P";
          if (isBlock && i > 0) offset += 1;
          if (node.contains(targetNode)) {
            walk(node);
            return;
          }
          addSubtreeLength(node);
        }
      }
    };

    const addSubtreeLength = (el: HTMLElement) => {
      for (let i = 0; i < el.childNodes.length; i += 1) {
        addFullNode(el.childNodes[i], el, i);
      }
    };

    const addFullNode = (node: Node, parent: Node, index: number) => {
      if (isIgnoredBr(node, parent, index)) return;
      if (isChipElement(node)) {
        const chip = chipMap.get(node.dataset.chipId ?? "");
        if (chip) offset += chipTokenText(chip, resolvedTriggers).length;
        return;
      }
      if (node.nodeType === Node.TEXT_NODE) {
        offset += cleanDomText(node.nodeValue).length;
        return;
      }
      if (node instanceof HTMLBRElement) {
        offset += 1;
        return;
      }
      if (node instanceof HTMLElement) {
        const isBlock = node.tagName === "DIV" || node.tagName === "P";
        if (isBlock && index > 0) offset += 1;
        addSubtreeLength(node);
      }
    };

    walk(root);
    return offset;
  }

  function resolveDomPoint(root: HTMLElement, targetOffset: number): { node: Node; offset: number } {
    const clamped = Math.max(0, targetOffset);
    let remaining = clamped;

    const walk = (parent: Node): { node: Node; offset: number } | null => {
      const children = parent.childNodes;
      for (let i = 0; i < children.length; i += 1) {
        const node = children[i];
        if (isIgnoredBr(node, parent, i)) continue;
        if (isChipElement(node)) {
          const chip = chipMap.get(node.dataset.chipId ?? "");
          const len = chip ? chipTokenText(chip, resolvedTriggers).length : 0;
          if (remaining === 0) return { node: parent, offset: i };
          if (remaining <= len) return { node: parent, offset: i + 1 };
          remaining -= len;
          continue;
        }
        if (node.nodeType === Node.TEXT_NODE) {
          const raw = node.nodeValue ?? "";
          let cleanCount = 0;
          for (let j = 0; j < raw.length; j += 1) {
            if (raw[j] === "\u200B") continue;
            if (cleanCount === remaining) return { node, offset: j };
            cleanCount += 1;
          }
          if (cleanCount === remaining) return { node, offset: raw.length };
          remaining -= cleanCount;
          continue;
        }
        if (node instanceof HTMLBRElement) {
          if (remaining === 0) return { node: parent, offset: i };
          remaining -= 1;
          if (remaining === 0) return { node: parent, offset: i + 1 };
          continue;
        }
        if (node instanceof HTMLElement) {
          const isBlock = node.tagName === "DIV" || node.tagName === "P";
          if (isBlock && i > 0) {
            if (remaining === 0) return { node: parent, offset: i };
            remaining -= 1;
          }
          const inside = walk(node);
          if (inside) return inside;
        }
      }
      return null;
    };

    const found = walk(root);
    if (found) return found;
    // Place before trailing placeholder/sentinel <br> if present.
    const last = root.lastChild;
    if (last instanceof HTMLBRElement) {
      return { node: root, offset: Math.max(0, root.childNodes.length - 1) };
    }
    return { node: root, offset: root.childNodes.length };
  }

  function ensureTrailingSentinel(root: HTMLElement) {
    const existing = root.querySelectorAll('br[data-sentinel="1"]');
    existing.forEach((br) => br.remove());
    const { text } = readDomState(root);
    if (text.endsWith("\n")) {
      const br = document.createElement("br");
      br.dataset.sentinel = "1";
      root.appendChild(br);
    }
  }

  function renderSegmentsToDom(segments: readonly PromptSegment[], animateChipId?: string) {
    const root = editorEl;
    if (!root) return;
    const nextMap = new Map<string, InlinePromptChip>();
    const fragment = document.createDocumentFragment();

    for (const segment of segments) {
      if (segment.type === "text") {
        if (segment.text.length > 0) {
          fragment.appendChild(document.createTextNode(segment.text));
        }
      } else {
        nextMap.set(segment.chip.id, segment.chip);
        rememberChip(segment.chip);
        fragment.appendChild(createChipElement(segment.chip, segment.chip.id === animateChipId));
      }
    }

    chipMap = nextMap;
    root.replaceChildren(fragment);
    ensureTrailingSentinel(root);
    const state = readDomState(root);
    isEmpty = state.text.length === 0 && state.chips.length === 0;
    lastSyncedValue = state.text;
    if (value !== state.text) value = state.text;
    onChipsChange?.(state.chips);
  }

  function readSegmentsFromDom(root: HTMLElement): PromptSegment[] {
    const segments: PromptSegment[] = [];
    const pushText = (chunk: string) => {
      if (!chunk) return;
      const prev = segments[segments.length - 1];
      if (prev && prev.type === "text") prev.text += chunk;
      else segments.push({ type: "text", text: chunk });
    };

    const walk = (parent: Node) => {
      const children = parent.childNodes;
      for (let i = 0; i < children.length; i += 1) {
        const node = children[i];
        if (isIgnoredBr(node, parent, i)) continue;
        if (isChipElement(node)) {
          const chip = chipMap.get(node.dataset.chipId ?? "");
          if (chip) segments.push({ type: "chip", chip });
          continue;
        }
        if (node.nodeType === Node.TEXT_NODE) {
          pushText(cleanDomText(node.nodeValue));
          continue;
        }
        if (node instanceof HTMLBRElement) {
          pushText("\n");
          continue;
        }
        if (node instanceof HTMLElement) {
          const isBlock = node.tagName === "DIV" || node.tagName === "P";
          if (isBlock && segments.length > 0) {
            const prev = segments[segments.length - 1];
            if (!(prev.type === "text" && prev.text.endsWith("\n"))) pushText("\n");
          }
          walk(node);
        }
      }
    };

    walk(root);
    return segments;
  }

  function spliceSegments(
    segments: readonly PromptSegment[],
    start: number,
    end: number,
    inserted: readonly PromptSegment[],
  ): PromptSegment[] {
    const result: PromptSegment[] = [];
    const pushSeg = (seg: PromptSegment) => {
      if (seg.type === "text") {
        if (!seg.text) return;
        const prev = result[result.length - 1];
        if (prev && prev.type === "text") prev.text += seg.text;
        else result.push({ type: "text", text: seg.text });
      } else {
        result.push(seg);
      }
    };

    let cursor = 0;
    let didInsert = false;
    const emitInsert = () => {
      if (didInsert) return;
      didInsert = true;
      for (const seg of inserted) pushSeg(seg);
    };

    for (const seg of segments) {
      const len = seg.type === "text" ? seg.text.length : chipTokenText(seg.chip, resolvedTriggers).length;
      const segStart = cursor;
      const segEnd = cursor + len;
      cursor = segEnd;

      if (segEnd <= start) {
        pushSeg(seg);
        continue;
      }
      if (segStart >= end) {
        emitInsert();
        pushSeg(seg);
        continue;
      }
      if (seg.type === "text") {
        if (start > segStart) {
          pushSeg({ type: "text", text: seg.text.slice(0, start - segStart) });
        }
        emitInsert();
        if (end < segEnd) {
          pushSeg({ type: "text", text: seg.text.slice(end - segStart) });
        }
      } else {
        // Any range overlapping a chip replaces that chip cleanly.
        emitInsert();
      }
    }
    emitInsert();
    return result;
  }

  function syncFromDom(notifyInput = true) {
    const root = editorEl;
    if (!root) return;
    const { text, chips } = readDomState(root);

    // Prune chipMap entries that were deleted from the DOM (e.g. via select-all + Backspace).
    const activeIds = new Set(chips.map((chip) => chip.id));
    for (const id of chipMap.keys()) {
      if (!activeIds.has(id)) chipMap.delete(id);
    }

    isEmpty = text.length === 0 && chips.length === 0;
    lastSyncedValue = text;
    if (value !== text) value = text;
    onChipsChange?.(chips);
    if (notifyInput) {
      onInput?.(text, getCaretOffset());
    }
  }

  export function focus() {
    editorEl?.focus();
  }

  export function getBoundingClientRect(): DOMRect | null {
    return editorEl?.getBoundingClientRect() ?? null;
  }

  export function getSelectionOffsets(): { start: number; end: number } {
    const root = editorEl;
    if (!root) return { start: value.length, end: value.length };
    const sel = window.getSelection();
    if (!sel || sel.rangeCount === 0 || !root.contains(sel.anchorNode)) {
      return { start: value.length, end: value.length };
    }
    const range = sel.getRangeAt(0);
    const start = measureDomPoint(root, range.startContainer, range.startOffset);
    const end = range.collapsed ? start : measureDomPoint(root, range.endContainer, range.endOffset);
    return { start, end };
  }

  export function getCaretOffset(): number {
    return getSelectionOffsets().end;
  }

  export function setCaretOffset(offset: number) {
    const root = editorEl;
    if (!root) return;
    const point = resolveDomPoint(root, offset);
    const sel = window.getSelection();
    if (!sel) return;
    const range = document.createRange();
    try {
      range.setStart(point.node, point.offset);
      range.collapse(true);
      sel.removeAllRanges();
      sel.addRange(range);
    } catch {
      // Fallback to end of root if DOM shifted mid-tick.
      range.selectNodeContents(root);
      range.collapse(false);
      sel.removeAllRanges();
      sel.addRange(range);
    }
  }

  export function isCaretOnEdgeLine(direction: -1 | 1): boolean {
    const { start, end } = getSelectionOffsets();
    if (start !== end) return false;
    return direction === -1 ? !value.slice(0, start).includes("\n") : !value.slice(start).includes("\n");
  }

  export function replaceRange(start: number, end: number, replacement: string): { text: string; caret: number } {
    const root = editorEl;
    if (!root) {
      const next = `${value.slice(0, start)}${replacement}${value.slice(end)}`;
      value = next;
      return { text: next, caret: start + replacement.length };
    }
    const segments = readSegmentsFromDom(root);
    const nextSegments = spliceSegments(
      segments,
      start,
      end,
      replacement ? [{ type: "text", text: replacement }] : [],
    );
    renderSegmentsToDom(nextSegments);
    const caret = start + replacement.length;
    root.focus();
    setCaretOffset(caret);
    return { text: value, caret };
  }

  export function insertChipAtRange(
    start: number,
    end: number,
    chipInput: Omit<InlineChatChip, "id"> | Omit<InlineFileChip, "id">,
  ): { text: string; caret: number } {
    const root = editorEl;
    const chip: InlinePromptChip = chipInput.kind === "chat"
      ? { ...chipInput, id: nextChipId("chat") }
      : { ...chipInput, id: nextChipId("file") };
    const token = chipTokenText(chip, resolvedTriggers);

    if (!root) {
      const after = value.slice(end);
      const trailingSpace = after.startsWith(" ") ? "" : " ";
      const next = `${value.slice(0, start)}${token}${trailingSpace}${after}`;
      value = next;
      return { text: next, caret: start + token.length + trailingSpace.length };
    }

    const segments = readSegmentsFromDom(root);
    const afterText = value.slice(end);
    const trailingSpace = afterText.startsWith(" ") ? "" : " ";
    const inserted: PromptSegment[] = [{ type: "chip", chip }];
    if (trailingSpace) inserted.push({ type: "text", text: trailingSpace });

    const nextSegments = spliceSegments(segments, start, end, inserted);
    renderSegmentsToDom(nextSegments, chip.id);
    const caret = start + token.length + trailingSpace.length;
    root.focus();
    setCaretOffset(caret);
    return { text: value, caret };
  }

  export function insertChipAtCaret(
    chipInput: Omit<InlineChatChip, "id"> | Omit<InlineFileChip, "id">,
  ): { text: string; caret: number } {
    const root = editorEl;
    const sel = window.getSelection();
    const hasFocusInside = Boolean(root && sel && sel.rangeCount > 0 && root.contains(sel.anchorNode));
    const range = hasFocusInside ? getSelectionOffsets() : { start: value.length, end: value.length };
    const before = value.slice(0, range.start);
    const after = value.slice(range.end);
    const leadingSpace = before.length > 0 && !/\s$/.test(before) ? " " : "";
    const trailingSpace = after.startsWith(" ") ? "" : " ";

    const chip: InlinePromptChip = chipInput.kind === "chat"
      ? { ...chipInput, id: nextChipId("chat") }
      : { ...chipInput, id: nextChipId("file") };
    const token = chipTokenText(chip, resolvedTriggers);

    if (!root) {
      const inserted = `${leadingSpace}${token}${trailingSpace}`;
      const next = `${before}${inserted}${after}`;
      value = next;
      return { text: next, caret: range.start + inserted.length };
    }

    const segments = readSegmentsFromDom(root);
    const inserted: PromptSegment[] = [];
    if (leadingSpace) inserted.push({ type: "text", text: leadingSpace });
    inserted.push({ type: "chip", chip });
    if (trailingSpace) inserted.push({ type: "text", text: trailingSpace });

    const nextSegments = spliceSegments(segments, range.start, range.end, inserted);
    renderSegmentsToDom(nextSegments, chip.id);
    const caret = range.start + leadingSpace.length + token.length + trailingSpace.length;
    root.focus();
    setCaretOffset(caret);
    return { text: value, caret };
  }

  function adjacentChip(direction: -1 | 1): HTMLSpanElement | null {
    const root = editorEl;
    const sel = window.getSelection();
    if (!root || !sel || sel.rangeCount === 0 || !sel.isCollapsed) return null;
    const range = sel.getRangeAt(0);
    const { startContainer: container, startOffset: offset } = range;

    if (container === root) {
      let idx = direction === -1 ? offset - 1 : offset;
      while (idx >= 0 && idx < root.childNodes.length) {
        const candidate = root.childNodes[idx];
        if (candidate.nodeType === Node.TEXT_NODE && cleanDomText(candidate.nodeValue) === "") {
          idx += direction;
          continue;
        }
        return isChipElement(candidate) ? candidate : null;
      }
      return null;
    }

    if (container.nodeType === Node.TEXT_NODE) {
      const text = container.nodeValue ?? "";
      if (direction === -1 && offset === 0) {
        let prev = container.previousSibling;
        while (prev && prev.nodeType === Node.TEXT_NODE && cleanDomText(prev.nodeValue) === "") {
          prev = prev.previousSibling;
        }
        return isChipElement(prev) ? prev : null;
      }
      if (direction === 1 && offset === text.length) {
        let next = container.nextSibling;
        while (next && next.nodeType === Node.TEXT_NODE && cleanDomText(next.nodeValue) === "") {
          next = next.nextSibling;
        }
        return isChipElement(next) ? next : null;
      }
    }
    return null;
  }

  function removeChipElement(chipEl: HTMLSpanElement) {
    const root = editorEl;
    if (!root) return;
    const id = chipEl.dataset.chipId ?? "";
    const parent = chipEl.parentNode;
    if (!parent) return;
    const indexInParent = Array.prototype.indexOf.call(parent.childNodes, chipEl);
    chipMap.delete(id);
    chipEl.remove();

    const sel = window.getSelection();
    if (sel) {
      const range = document.createRange();
      const clamped = Math.max(0, Math.min(indexInParent, parent.childNodes.length));
      range.setStart(parent, clamped);
      range.collapse(true);
      sel.removeAllRanges();
      sel.addRange(range);
    }
    syncFromDom(true);
  }

  function handleChipMousedown(event: MouseEvent) {
    const target = event.target as HTMLElement | null;
    const chipEl = target?.closest<HTMLSpanElement>(".inline-prompt-chip");
    if (!chipEl) return;
    // Keep editor focus and avoid weird partial selections inside atomic chips.
    event.preventDefault();
  }

  function handleEditorClick(event: MouseEvent) {
    const target = event.target as HTMLElement | null;
    const chipEl = target?.closest<HTMLSpanElement>(".inline-prompt-chip");
    if (chipEl) {
      const id = chipEl.dataset.chipId ?? "";
      const chip = chipMap.get(id);
      if (chip && chip.kind === "chat") {
        event.preventDefault();
        event.stopPropagation();
        const updated: InlineChatChip = { ...chip, mode: nextChatMentionMode(chip.mode) };
        chipMap.set(id, updated);
        rememberChip(updated);
        updateChatChipElement(chipEl, updated);
        syncFromDom(false);
        editorEl?.focus();
        return;
      }
    }
    onClick?.(event);
    onCaretChange?.(getCaretOffset());
  }

  function handleEditorKeydown(event: KeyboardEvent) {
    if (disabled) {
      event.preventDefault();
      return;
    }

    // Let parent handle autocomplete menus, history, folder up-arrow, and Enter submit first.
    onKeydown?.(event);
    if (event.defaultPrevented) return;

    if (event.isComposing) return;

    // Shift+Enter inserts a clean literal newline without browser <div>/<p> wrappers.
    if (event.key === "Enter" && event.shiftKey) {
      event.preventDefault();
      const { start, end } = getSelectionOffsets();
      replaceRange(start, end, "\n");
      onInput?.(value, start + 1);
      return;
    }

    // Clean atomic Backspace / Delete next to chips (prevents WebKitGTK from skipping or getting stuck).
    if (event.key === "Backspace" && !event.ctrlKey && !event.metaKey && !event.altKey) {
      const prevChip = adjacentChip(-1);
      if (prevChip) {
        event.preventDefault();
        removeChipElement(prevChip);
        return;
      }
    }
    if (event.key === "Delete" && !event.ctrlKey && !event.metaKey && !event.altKey) {
      const nextChip = adjacentChip(1);
      if (nextChip) {
        event.preventDefault();
        removeChipElement(nextChip);
        return;
      }
    }

    // Smooth ArrowLeft / ArrowRight traversal across atomic chips.
    if (event.key === "ArrowLeft" && !event.shiftKey && !event.ctrlKey && !event.metaKey && !event.altKey) {
      const prevChip = adjacentChip(-1);
      if (prevChip && prevChip.parentNode) {
        event.preventDefault();
        const idx = Array.prototype.indexOf.call(prevChip.parentNode.childNodes, prevChip);
        const sel = window.getSelection();
        if (sel) {
          const range = document.createRange();
          range.setStart(prevChip.parentNode, Math.max(0, idx));
          range.collapse(true);
          sel.removeAllRanges();
          sel.addRange(range);
        }
        onCaretChange?.(getCaretOffset());
        return;
      }
    }
    if (event.key === "ArrowRight" && !event.shiftKey && !event.ctrlKey && !event.metaKey && !event.altKey) {
      const nextChip = adjacentChip(1);
      if (nextChip && nextChip.parentNode) {
        event.preventDefault();
        const idx = Array.prototype.indexOf.call(nextChip.parentNode.childNodes, nextChip);
        const sel = window.getSelection();
        if (sel) {
          const range = document.createRange();
          range.setStart(nextChip.parentNode, idx + 1);
          range.collapse(true);
          sel.removeAllRanges();
          sel.addRange(range);
        }
        onCaretChange?.(getCaretOffset());
        return;
      }
    }
  }

  function handleEditorKeyup(event: KeyboardEvent) {
    if (["ArrowLeft", "ArrowRight", "Home", "End"].includes(event.key)) {
      onCaretChange?.(getCaretOffset());
    }
  }

  function handleEditorInput() {
    const root = editorEl;
    if (!root) return;
    // Remove stray empty <br> that WebKit leaves after deleting the last character so placeholder shows cleanly.
    const { text, chips } = readDomState(root);
    if (text.length === 0 && chips.length === 0 && root.childNodes.length > 0) {
      root.replaceChildren();
    } else {
      ensureTrailingSentinel(root);
    }
    syncFromDom(true);
  }

  function handleEditorPaste(event: ClipboardEvent) {
    // Allow parent form's file/image attachment paste handler to process files/images untouched.
    const clipboard = event.clipboardData;
    if (!clipboard) return;
    const hasFile = Array.from(clipboard.items ?? []).some((item) => item.kind === "file") || clipboard.files.length > 0;
    if (hasFile) return;

    const plain = clipboard.getData("text/plain");
    if (!plain) return;
    event.preventDefault();
    const { start, end } = getSelectionOffsets();
    const normalized = plain.replace(/\r\n?/g, "\n");
    replaceRange(start, end, normalized);
    onInput?.(value, start + normalized.length);
  }

  // Sync external `value` changes (clear after send, history browse, draft restore, send-error recovery).
  $effect(() => {
    const currentValue = value;
    const root = editorEl;
    if (!root) return;
    if (currentValue === lastSyncedValue) return;

    if (!currentValue) {
      chipMap.clear();
      root.replaceChildren();
      isEmpty = true;
      lastSyncedValue = "";
      onChipsChange?.([]);
      return;
    }

    // Re-hydrate known chips if restoring text (e.g. failed send or history item).
    const chatCandidates: Omit<InlineChatChip, "id">[] = [...lastKnownChats.values()];
    for (const candidate of knownChats) {
      if (!lastKnownChats.has(candidate.sessionId)) chatCandidates.push(candidate);
    }
    const fileCandidates: Omit<InlineFileChip, "id">[] = [...lastKnownFiles.values()];
    const segments = hydratePromptSegments(currentValue, chatCandidates, fileCandidates, resolvedTriggers);
    renderSegmentsToDom(segments);
  });

  // Update existing chip labels cleanly if the user changes composer triggers in Settings or switches language.
  $effect(() => {
    const key = `${resolvedTriggers.chats}|${resolvedTriggers.files}|${language}`;
    const root = editorEl;
    if (!root) return;
    if (key === lastRenderedTriggerKey) return;
    lastRenderedTriggerKey = key;
    if (chipMap.size === 0) return;

    const segments = readSegmentsFromDom(root);
    const caret = getCaretOffset();
    const wasFocused = document.activeElement === root;
    renderSegmentsToDom(segments);
    if (wasFocused) setCaretOffset(caret);
  });
</script>

<div
  bind:this={editorEl}
  class="rich-prompt-editor"
  class:is-empty={isEmpty}
  class:disabled
  contenteditable={disabled ? "false" : "true"}
  role="textbox"
  aria-multiline="true"
  aria-label={ariaLabel ?? placeholder}
  aria-disabled={disabled}
  data-placeholder={placeholder}
  {title}
  spellcheck="true"
  tabindex={disabled ? -1 : 0}
  onmousedown={handleChipMousedown}
  onclick={handleEditorClick}
  onkeydown={handleEditorKeydown}
  onkeyup={handleEditorKeyup}
  oninput={handleEditorInput}
  onpaste={handleEditorPaste}
></div>

<style>
  .rich-prompt-editor {
    position: relative;
    min-width: 0;
    min-height: 31px;
    max-height: 130px;
    padding: 7px 2px 5px 5px;
    flex: 1;
    overflow-y: auto;
    border: 0;
    outline: 0;
    color: var(--workspace-strong);
    background: transparent;
    font: inherit;
    font-size: 11px;
    line-height: 1.65;
    white-space: pre-wrap;
    overflow-wrap: break-word;
    word-break: break-word;
    caret-color: var(--workspace-accent);
    cursor: text;
  }

  .rich-prompt-editor.disabled {
    cursor: default;
    opacity: .7;
  }

  .rich-prompt-editor.is-empty::before {
    position: absolute;
    top: 7px;
    left: 5px;
    right: 2px;
    overflow: hidden;
    color: var(--workspace-faint);
    text-overflow: ellipsis;
    white-space: nowrap;
    pointer-events: none;
    content: attr(data-placeholder);
  }

  /* Inline @chat and #file chips inside the text box */
  .rich-prompt-editor :global(.inline-prompt-chip) {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    max-width: min(260px, 82%);
    height: 20px;
    margin: 0 2px;
    padding: 0 3px 0 3px;
    vertical-align: -4px;
    border-radius: 999px;
    font-size: 10.5px;
    font-weight: 660;
    line-height: 1;
    user-select: none;
    transition: background-color 150ms var(--lume-ease-apple, cubic-bezier(.32, .72, 0, 1)),
      border-color 150ms var(--lume-ease-apple, cubic-bezier(.32, .72, 0, 1)),
      box-shadow 150ms var(--lume-ease-apple, cubic-bezier(.32, .72, 0, 1)),
      transform 140ms var(--lume-ease-spring, cubic-bezier(.22, 1.08, .36, 1));
  }

  .rich-prompt-editor :global(.inline-prompt-chip.chip-pop) {
    animation: inline-chip-pop 190ms var(--lume-ease-spring, cubic-bezier(.22, 1.08, .36, 1)) both;
  }

  /* @chat inline chip with mini avatar */
  .rich-prompt-editor :global(.inline-prompt-chip.kind-chat) {
    padding: 0 6px 0 3px;
    border: 1px solid color-mix(in srgb, var(--workspace-accent) 36%, var(--workspace-line));
    background: color-mix(in srgb, var(--workspace-accent) 13%, var(--workspace-raised));
    color: var(--workspace-strong);
    cursor: pointer;
  }

  .rich-prompt-editor :global(.inline-prompt-chip.kind-chat:hover) {
    border-color: color-mix(in srgb, var(--workspace-accent) 62%, var(--workspace-line));
    background: color-mix(in srgb, var(--workspace-accent) 19%, var(--workspace-raised));
  }

  .rich-prompt-editor :global(.inline-prompt-chip.kind-chat.mode-context) {
    border-color: color-mix(in srgb, var(--workspace-muted) 38%, var(--workspace-line));
    background: color-mix(in srgb, var(--workspace-subtle) 85%, var(--workspace-raised));
  }

  .rich-prompt-editor :global(.inline-prompt-chip.kind-chat.mode-direct) {
    border-color: color-mix(in srgb, #4e98ca 56%, var(--workspace-line));
    background: color-mix(in srgb, #4e98ca 16%, var(--workspace-raised));
  }

  .rich-prompt-editor :global(.inline-chip-main) {
    min-width: 0;
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  .rich-prompt-editor :global(.inline-chip-avatar) {
    display: block;
    flex: 0 0 auto;
    border-radius: 28%;
  }

  .rich-prompt-editor :global(.inline-chip-label) {
    min-width: 0;
    max-width: 126px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 700;
  }

  .rich-prompt-editor :global(.inline-chip-mode) {
    flex: 0 0 auto;
    padding: 1.5px 4.5px;
    border-radius: 999px;
    color: var(--workspace-accent);
    background: color-mix(in srgb, var(--workspace-accent) 16%, transparent);
    font-size: 8.5px;
    font-style: normal;
    font-weight: 780;
    letter-spacing: .02em;
    text-transform: uppercase;
  }

  .rich-prompt-editor :global(.inline-prompt-chip.mode-context .inline-chip-mode) {
    color: var(--workspace-muted);
    background: color-mix(in srgb, var(--workspace-muted) 15%, transparent);
  }

  .rich-prompt-editor :global(.inline-prompt-chip.mode-direct .inline-chip-mode) {
    color: #4e98ca;
    background: color-mix(in srgb, #4e98ca 18%, transparent);
  }

  /* #file / #folder highlighted inline chip */
  .rich-prompt-editor :global(.inline-prompt-chip.kind-file) {
    padding: 0 6px 0 5px;
    border-radius: 6px;
    border: 1px solid color-mix(in srgb, #5b8fd9 34%, var(--workspace-line));
    background: color-mix(in srgb, #5b8fd9 13%, var(--workspace-raised));
    color: var(--workspace-strong);
    font-family: var(--lume-font-code, "SFMono-Regular", Consolas, "Liberation Mono", monospace);
    font-size: 10px;
    font-weight: 600;
  }

  .rich-prompt-editor :global(.inline-prompt-chip.kind-file:hover) {
    border-color: color-mix(in srgb, #5b8fd9 58%, var(--workspace-line));
    background: color-mix(in srgb, #5b8fd9 19%, var(--workspace-raised));
  }

  .rich-prompt-editor :global(.inline-prompt-chip.kind-file.is-dir) {
    border-color: color-mix(in srgb, #d0a142 38%, var(--workspace-line));
    background: color-mix(in srgb, #d0a142 13%, var(--workspace-raised));
  }

  .rich-prompt-editor :global(.inline-chip-file-icon) {
    flex: 0 0 auto;
    color: #5b8fd9;
  }

  .rich-prompt-editor :global(.inline-prompt-chip.kind-file.is-dir .inline-chip-file-icon) {
    color: #c99432;
  }

  .rich-prompt-editor :global(.inline-chip-path) {
    min-width: 0;
    display: inline-flex;
    align-items: baseline;
    gap: 0;
  }

  .rich-prompt-editor :global(.inline-chip-trigger) {
    color: #5b8fd9;
    font-weight: 800;
  }

  .rich-prompt-editor :global(.inline-prompt-chip.kind-file.is-dir .inline-chip-trigger) {
    color: #c99432;
  }

  .rich-prompt-editor :global(.inline-chip-dir) {
    color: var(--workspace-muted);
    max-width: 96px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .rich-prompt-editor :global(.inline-chip-name) {
    color: var(--workspace-strong);
    font-weight: 700;
    max-width: 140px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  @keyframes inline-chip-pop {
    from {
      opacity: .4;
      transform: scale(.9);
    }
    to {
      opacity: 1;
      transform: scale(1);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .rich-prompt-editor :global(.inline-prompt-chip.chip-pop) {
      animation: none;
    }
  }
</style>
