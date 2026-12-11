import assert from "node:assert/strict";
import { test } from "node:test";
import {
  defaultComposerTriggers,
  isValidComposerTrigger,
  normalizeComposerTriggers,
  validateComposerTriggers,
} from "../src/lib/composerTriggers.ts";
import {
  applyMention,
  chatMentionHandle,
  insertChatMentionText,
  mentionAtCaret,
  normalizeFileTriggerForCli,
  noteMentionQuery,
  parentMention,
} from "../src/lib/promptMentions.ts";
import {
  agentSlashCommands,
  filterSlashCommands,
  findSlashCommand,
  normalizeCommandForCli,
  slashCommandQuery,
  slashCommandText,
} from "../src/lib/slashCommands.ts";
import { parsePromptIntent } from "../src/lib/promptIntent.ts";
import {
  cleanPromptTransport,
  lumeChatMentionsMarker,
  stripLumeHandoffTags,
} from "../src/lib/chatAttachments.ts";
import { parseChatHandoffPrompt } from "../src/lib/userMessagePresentation.ts";

test("composer triggers default to @ for chats, # for files, / for commands and validate uniqueness", () => {
  assert.deepEqual(defaultComposerTriggers, { chats: "@", files: "#", commands: "/" });
  assert.equal(isValidComposerTrigger("@"), true);
  assert.equal(isValidComposerTrigger("#"), true);
  assert.equal(isValidComposerTrigger("!"), true);
  assert.equal(isValidComposerTrigger("a"), false);
  assert.equal(isValidComposerTrigger("@@"), false);
  assert.equal(isValidComposerTrigger(" "), false);
  assert.equal(validateComposerTriggers(defaultComposerTriggers), null);
  assert.ok(validateComposerTriggers({ chats: "@", files: "@", commands: "/" }));
  assert.ok(validateComposerTriggers({ chats: "a", files: "#", commands: "/" }));

  const normalized = normalizeComposerTriggers({ chats: "#", files: "#", commands: "!" });
  assert.equal(normalized.chats, "#");
  assert.notEqual(normalized.files, "#");
  assert.equal(normalized.commands, "!");
});

test("mentionAtCaret separates chat and file triggers and honors custom trigger overrides", () => {
  assert.deepEqual(mentionAtCaret("coloque o @back", 15), {
    kind: "chat",
    trigger: "@",
    start: 10,
    query: "back",
  });
  assert.deepEqual(mentionAtCaret("ajusta #src/lib/lu", 18), {
    kind: "file",
    trigger: "#",
    start: 7,
    query: "src/lib/lu",
  });

  const swapped = { chats: "#", files: "@", commands: "!" };
  assert.deepEqual(mentionAtCaret("fala com #mobile", 16, swapped), {
    kind: "chat",
    trigger: "#",
    start: 9,
    query: "mobile",
  });
  assert.deepEqual(mentionAtCaret("abre @src/app.ts", 16, swapped), {
    kind: "file",
    trigger: "@",
    start: 5,
    query: "src/app.ts",
  });
});

test("applyMention, parentMention, drag-drop insertion and CLI file normalization work cleanly", () => {
  const fileMention = mentionAtCaret("edita #src/lib/", 15);
  assert.ok(fileMention);
  assert.deepEqual(parentMention("edita #src/lib/", 15, fileMention), {
    text: "edita #src/",
    caret: 11,
  });

  const chatMention = mentionAtCaret("chama @mob", 10);
  assert.ok(chatMention);
  assert.equal(parentMention("chama @mob", 10, chatMention), null);
  assert.deepEqual(applyMention("chama @mob", 10, chatMention, "mobile-app", false), {
    text: "chama @mobile-app ",
    caret: 18,
  });

  assert.equal(chatMentionHandle("  Mobile App (Android)! "), "Mobile-App-Android");
  assert.deepEqual(insertChatMentionText("ajusta isso", 11, "@", "backend"), {
    text: "ajusta isso @backend ",
    caret: 21,
  });
  assert.deepEqual(insertChatMentionText("antes depois", 6, "@", "mobile"), {
    text: "antes @mobile depois",
    caret: 14,
  });

  const cliText = normalizeFileTriggerForCli(
    "# Título\nCorrige #src/lib/lume.ts e #src/app.css (cor #ff00aa)",
    "#",
    ["src/lib/lume.ts", "src/app.css"],
  );
  assert.equal(cliText, "# Título\nCorrige @src/lib/lume.ts e @src/app.css (cor #ff00aa)");

  assert.equal(noteMentionQuery(mentionAtCaret("veja #note:api", 14)), "api");
  assert.equal(noteMentionQuery(mentionAtCaret("veja @note:api", 14)), "api");
});

test("custom command triggers work across slash commands and prompt intents", () => {
  const commands = agentSlashCommands(
    [{ name: "compact", description: "Compact", argumentHint: null, prefix: "/", kind: "command" }],
    "claude_code",
  );
  const query = slashCommandQuery("!comp", "!");
  assert.deepEqual(query, { prefix: "!", query: "comp" });
  const filtered = filterSlashCommands(commands, query, "!");
  assert.equal(filtered.length, 1);
  assert.equal(slashCommandText(filtered[0], "!"), "!compact");
  assert.equal(findSlashCommand(commands, "!clear", "!")?.action, "clear");
  assert.equal(normalizeCommandForCli("!compact agora", "!"), "/compact agora");
  assert.deepEqual(parsePromptIntent("!todo corrigir bug", "!"), {
    intent: "todo",
    body: "corrigir bug",
  });
});

test("transport cleaning strips hidden chat mention blocks and handoff XML tags", () => {
  const promptWithMentions = `Resolve a API e pede pro @mobile ajustar.\n\n${lumeChatMentionsMarker}\n\n### Mentioned chat (delegation: allowed)\n- Chat: Mobile`;
  assert.equal(cleanPromptTransport(promptWithMentions), "Resolve a API e pede pro @mobile ajustar.");

  const response = "Ajustei a API.\n\n<lume-handoff target=\"mobile-1\">\nAtualize o client.\n</lume-handoff>";
  assert.equal(stripLumeHandoffTags(response), "Ajustei a API.");

  const streaming = "Ajustei a API.\n\n<lume-handoff target=\"mobile-1\">Atualize o";
  assert.equal(stripLumeHandoffTags(streaming, true), "Ajustei a API.");
});

test("parseChatHandoffPrompt parses structured chat handoff messages", () => {
  const incoming = [
    "# Lume chat handoff",
    "",
    "From: **Backend API** (`claude:abc-123`)",
    "To: **Mobile App**",
    "Depth: 1",
    "",
    "## Instruction",
    "",
    "Atualize o client para ler `durationMs`.",
    "",
    "## Context from Backend API",
    "",
    "- Agent: Claude Code",
  ].join("\n");

  const parsed = parseChatHandoffPrompt(incoming);
  assert.deepEqual(parsed, {
    fromName: "Backend API",
    fromSessionId: "claude:abc-123",
    toName: "Mobile App",
    instruction: "Atualize o client para ler `durationMs`.",
    context: "## Context from Backend API\n\n- Agent: Claude Code",
  });
  assert.equal(parseChatHandoffPrompt("Oi, tudo bem?"), null);
});
