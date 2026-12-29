import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import test from "node:test";

// Match SvelteKit's runtime alias without bundling or changing app imports.
registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier.startsWith("$lib/")) {
      const path = specifier.slice(5);
      const extension = /\.[jt]s$/.test(path) ? "" : ".ts";
      return nextResolve(new URL(`../src/lib/${path}${extension}`, import.meta.url).href, context);
    }
    return nextResolve(specifier, context);
  },
});

const { buildConversationEntries, buildConversationFeed, continuesMonitor, continuesSubagent, fileChangesForFinalResponses, interleaveChatHandoffs, isCompactCommand, latestMonitorEvents } =
  await import("../src/lib/sessionConversation.ts");
const { parsePeerMessage, peerMessageSummary } = await import("../src/lib/peerMessages.ts");
const { monitorEventText, runningMonitors } = await import("../src/lib/monitors.ts");

const activity = (id, kind, createdAt, detail = id, overrides = {}) => ({
  id, kind, createdAt, detail, title: kind, status: "completed", files: [],
  attachments: [], appendDetail: false, ...overrides,
});
const session = (overrides = {}) => ({
  id: "chat", agent: "codex", status: "running", updatedAt: 1_000,
  results: [], activities: [], workingDirectory: "/work", ...overrides,
});
const entriesFor = (activities, overrides = {}, changes = () => []) =>
  buildConversationEntries(session(overrides), activities, changes);

test("Claude limit notices never become tools or synthetic replies, even without a prompt", () => {
  for (const notice of [
    activity("claude-error", "error", 10, "You've hit your session limit", { status: "failed", title: "Erro do Claude" }),
    activity("legacy-claude-limit", "tool", 10, "", { title: "You've hit your session limit" }),
  ]) {
    assert.deepEqual(buildConversationFeed(entriesFor([notice], { agent: "claude_code" })), []);
  }
  const said = activity("claude-api-notice", "message", 10, "You've hit your 5-hour limit · resets 3:30pm (America/Sao_Paulo)");
  assert.equal(buildConversationFeed(entriesFor([said], { agent: "claude_code" })).length, 1, "the one said in the chat stays, drawn as a notice");
  const explained = activity("explanation", "message", 10, "The CLI says ‘You've hit your session limit’. Wait for the reset.");
  assert.equal(buildConversationFeed(entriesFor([explained])).length, 1, "ordinary discussion of a usage error remains visible");
  const failedCommand = activity("failed-test", "command", 10, "Assertion failed: expected 'You've hit your session limit'", { title: "npm run test", status: "failed" });
  assert.equal(buildConversationFeed(entriesFor([failedCommand]))[0].kind, "trace", "real tool output mentioning a limit remains in the timeline");
});

test("a message from another Claude session is never one of your prompts", () => {
  const sent = '<cross-session-message from="uds:/run/user/1000/cc-socks/217471.sock" from-name="src-f2" from-mode="bypass">\n**Agreed:** I have stopped.\n\nNothing is committed.\n</cross-session-message>';
  const feed = buildConversationFeed(entriesFor([
    activity("prompt", "prompt", 10, "Corrija o login"),
    activity("read", "command", 20),
    // Sorted out by this Lume, and as an older one (or its history) keeps it.
    activity("peer-new", "peer_message", 30, "Posso assumir?", { title: "src-25" }),
    activity("peer-old", "prompt", 40, sent),
    activity("wrapped", "prompt", 50, `<system-reminder id="a9">\nAnother Claude session sent a message while you were working:\n${sent}\n\nThis came from another Claude session.\n</system-reminder id="a9">`),
    activity("reminder", "prompt", 60, '<system-reminder id="b1">\nContext\n</system-reminder id="b1">'),
    activity("quoted", "prompt", 70, `por que isto aparece como minha mensagem?\n${sent}`),
  ], { agent: "claude_code" }));
  assert.deepEqual(feed.map((item) => item.kind === "trace" ? "trace" : [item.entry.activity.id, item.entry.activity.kind, item.entry.activity.title]), [
    ["prompt", "prompt", "prompt"],
    "trace",
    ["peer-new", "peer_message", "src-25"],
    ["peer-old", "peer_message", "src-f2"],
    ["wrapped", "peer_message", "src-f2"],
    ["quoted", "prompt", "prompt"],
  ]);
  const text = feed[3].entry.activity.detail;
  assert.equal(text, "**Agreed:** I have stopped.\n\nNothing is committed.");
  assert.equal(peerMessageSummary(text), "Agreed: I have stopped.");
  assert.deepEqual(parsePeerMessage('<cross-session-message from="uds:/x">oi'), { sender: "", text: "oi" });
  assert.deepEqual(parsePeerMessage('<cross-session-message from-name="a &amp; b">oi</cross-session-message>'), { sender: "a & b", text: "oi" });
  assert.equal(parsePeerMessage("<cross-session-messages>"), null);
});

test("the short answer to a monitor goes with what it reported", () => {
  const event = (id, createdAt, detail, status = "running") => activity(`claude:s:monitor:m1:event:${id}`, "monitor_event", createdAt, detail, { status, title: "release jobs" });
  const watch = activity("claude:s:monitor:m1", "monitor", 15, JSON.stringify({ expiresAt: 500_000, command: "poll" }), { status: "running", title: "release jobs" });
  const activities = [
    activity("ask", "prompt", 10), watch,
    activity("sent", "message", 20, "The release is on its way."),
    event("e1", 30, "Web app: success"), activity("a1", "message", 40, "The web app is ready."),
    event("e2", 50, "Linux: success"), activity("a2", "message", 60, "Linux is ready."),
    event("e3", 70, "macOS: failure"), activity("a3", "message", 80, "I will look at it."), activity("log", "command", 90), activity("a4", "message", 100, "There was no machine free."),
    event("e4", 110, "", "completed"),
  ];
  const results = [["r0", 21, "The release is on its way."], ["r1", 41, "The web app is ready."], ["r2", 61, "Linux is ready."], ["r3", 101, "There was no machine free."]]
    .map(([id, createdAt, response]) => ({ id, createdAt, response, files: [], durationMs: 1 }));
  const entries = entriesFor(activities, { results, activities });
  const feed = buildConversationFeed(entries, { foldMonitorReplies: true });
  assert.deepEqual(feed.map((item) => item.kind === "trace" ? "trace" : [item.entry.activity.id.split(":").at(-1), ...(item.entry.replies ?? []).map((reply) => reply.activity.detail)]), [
    ["ask"], ["sent"], ["e1", "The web app is ready."], ["e2", "Linux is ready."], ["e3"], ["a3"], "trace", ["a4"], ["e4"],
  ], "an answer that came with work stays in the chat");
  assert.deepEqual(feed.map((item, index) => continuesMonitor(feed[index - 1], item)), [false, false, false, true, true, false, false, false, false]);
  assert.deepEqual([...latestMonitorEvents(feed)], [feed.at(-1).id]);
  assert.equal(buildConversationFeed(entries).filter((item) => item.kind === "entry" && item.entry.activity.kind === "message").length, 5, "a window that does not draw them together loses nothing");
  // A chat handed over from one of those answers still finds its place.
  const handoff = { id: "h", createdAt: 1, sourceResultId: "r1" };
  assert.equal(interleaveChatHandoffs(feed, [handoff]).findIndex((item) => item.kind === "handoff"), 3);

  const [monitor] = runningMonitors(activities, 100_000);
  assert.deepEqual([monitor.title, monitor.command, monitor.expiresAt, monitor.events.length], ["release jobs", "poll", 500_000, 4]);
  assert.equal(runningMonitors(activities, 560_001).length, 0, "one whose end was never told is over after its limit");
  assert.equal(runningMonitors([{ ...watch, status: "completed" }], 100_000).length, 0);
  assert.equal(runningMonitors([{ ...watch, detail: "{" }], 9_000_000).length, 1);
  assert.equal(monitorEventText(activities.at(-1), "pt-BR"), "Monitoramento encerrado");
  assert.equal(monitorEventText(event("x", 1, "[Monitor expired after 30m]", "completed"), "en"), "Monitoring time is over");
});

test("what a subagent says is neither the person's nor the main agent's", () => {
  const agent = "claude:s:subagent:a1";
  const activities = [
    activity("ask", "prompt", 10),
    activity("claude:s:transcript:m:0", "message", 20, "I will ask for a review."),
    activity(`${agent}:say:u1:0`, "subagent_message", 30, "Maybe the cookie.", { title: "Review the login" }),
    activity(`${agent}:say:u2:0`, "subagent_message", 40, "It is the cookie.", { title: "Review the login" }),
    activity("claude:s:subagent:b2:say:u3:0", "subagent_message", 50, "No tests here.", { title: "Look for tests" }),
    activity(`${agent}:say:u4:0`, "subagent_message", 60, "The cookie expires too early.", { title: "Review the login" }),
    // As a computer running an older Lume sends it.
    activity("claude:s:prompt:70", "prompt", 70, '<agent-message from="a1">\n[Subagent hand-back] It says so. The report follows:\n  The cookie expires too early.\n</agent-message>'),
  ];
  const entries = entriesFor(activities);
  const feed = buildConversationFeed(entries);
  assert.deepEqual(feed.map((item) => [item.entry.activity.kind, item.entry.activity.detail]), [
    ["prompt", "ask"],
    ["message", "I will ask for a review."],
    ["subagent_message", "Maybe the cookie."],
    ["subagent_message", "It is the cookie."],
    ["subagent_message", "No tests here."],
    ["subagent_report", "The cookie expires too early."],
  ], "its last words are the report's, shown once");
  assert.deepEqual(feed.map((item, index) => continuesSubagent(feed[index - 1], item)), [false, false, false, true, false, false]);
  assert.ok(feed.every((item) => !item.entry.isFinalResponse || item.entry.activity.kind === "message"));
});

test("messages interrupt tool groups in the provider's timeline", () => {
  const activities = [
    activity("prompt", "prompt", 10),
    activity("first-update", "message", 20),
    activity("read", "command", 30),
    activity("search", "tool", 40),
    activity("second-update", "message", 50),
    activity("check", "command", 60),
    activity("final", "message", 70),
  ];
  const feed = buildConversationFeed(entriesFor(activities));
  assert.deepEqual(feed.map((item) => item.kind === "trace"
    ? item.entries.map((entry) => entry.activity.id)
    : item.entry.activity.id), [
    "prompt", "first-update", ["read", "search"], "second-update", ["check"], "final",
  ]);
});

test("out-of-order snapshots are sorted before deduplication", () => {
  const entries = entriesFor([
    activity("command", "command", 30),
    activity("message", "message", 20),
    activity("prompt", "prompt", 10),
  ]);
  assert.deepEqual(entries.map((entry) => entry.activity.id), ["prompt", "message", "command"]);
});

test("equal timestamps retain provider order, not alphabetical item IDs", () => {
  const entries = entriesFor([
    activity("z-call", "command", 10),
    activity("a-message", "message", 10),
    activity("b-call", "command", 10),
  ]);
  assert.deepEqual(entries.map((entry) => entry.activity.id), ["z-call", "a-message", "b-call"]);
});

test("a replayed message updates content without jumping past tools", () => {
  const activities = [
    activity("native-message", "message", 10, "Checking the source"),
    activity("read", "command", 20),
    activity("rollout-message", "message", 30, "Checking the source"),
  ];
  const original = structuredClone(activities);
  const entries = entriesFor(activities);
  assert.deepEqual(entries.map((entry) => [entry.activity.id, entry.activity.createdAt]), [
    ["native-message", 10], ["read", 20],
  ]);
  assert.deepEqual(activities, original);
});

test("separate native messages are retained even when their text is identical", () => {
  for (const ids of [
    ["codex:chat:turn:t:item:msg-1", "codex:chat:turn:t:item:msg-2"],
    ["codex-rollout:1", "codex-rollout:2"],
  ]) {
    const entries = entriesFor([
      activity(ids[0], "message", 10, "Running another check"),
      activity("check", "command", 20),
      activity(ids[1], "message", 30, "Running another check"),
    ]);
    assert.deepEqual(entries.map((entry) => entry.activity.id), [ids[0], "check", ids[1]]);
  }
});

test("legacy and turn-qualified IDs of the same native message still deduplicate", () => {
  const entries = entriesFor([
    activity("codex:chat:msg-1", "message", 10, "Reading the source"),
    activity("read", "command", 20),
    activity("codex:chat:turn:t:item:msg-1", "message", 30, "Reading the source"),
  ]);
  assert.deepEqual(entries.map((entry) => entry.activity.id), ["codex:chat:msg-1", "read"]);
});

test("completion metadata does not relocate a final message", () => {
  const entries = entriesFor([
    activity("prompt", "prompt", 10),
    activity("check", "command", 20),
    activity("final", "message", 30, "All checks passed"),
    activity("after-final", "tool", 40),
  ], {
    status: "completed", lastResponse: "All checks passed", updatedAt: 1_000,
    results: [{ id: "result", response: "All checks passed", files: [], createdAt: 35 }],
  });
  assert.deepEqual(entries.map((entry) => entry.activity.id), ["prompt", "check", "final", "after-final"]);
  const final = entries.find((entry) => entry.activity.id === "final");
  assert.equal(final.activity.createdAt, 30);
  assert.equal(final.durationMs, 25);
  assert.equal(final.isFinalResponse, true);
});

test("a later prompt does not move the previous final response into its turn", () => {
  const activities = [
    activity("old-prompt", "prompt", 10),
    activity("old-final", "message", 20, "Previous result"),
    activity("new-prompt", "prompt", 30),
    activity("new-command", "command", 40),
    activity("new-update", "message", 50, "Working on the next request"),
  ];
  for (const updatedAt of [60, 1_000]) {
    const entries = entriesFor(activities, { lastResponse: "Previous result", updatedAt });
    assert.deepEqual(entries.map((entry) => entry.activity.id), activities.map((item) => item.id));
    assert.equal(entries[1].activity.createdAt, 20);
  }
});

test("an active turn never fabricates an old lastResponse at the current time", () => {
  for (const status of ["running", "permission_required"]) {
    const entries = entriesFor([
      activity("new-prompt", "prompt", 30),
      activity("new-command", "command", 40),
    ], { status, lastResponse: "Previous result", updatedAt: 50 });
    assert.deepEqual(entries.map((entry) => entry.activity.id), ["new-prompt", "new-command"]);
  }
});

test("completed legacy sessions retain their last-response fallback", () => {
  const entries = entriesFor([], { status: "completed", lastResponse: "Legacy result", updatedAt: 50 });
  assert.equal(entries.length, 1);
  assert.equal(entries[0].activity.detail, "Legacy result");
  assert.equal(entries[0].activity.createdAt, 50);
  assert.equal(entries[0].isFinalResponse, true);
});

test("repeated replies in separate prompts keep their own timeline positions", () => {
  const entries = entriesFor([
    activity("prompt-1", "prompt", 10),
    activity("message-1", "message", 20, "Done"),
    activity("prompt-2", "prompt", 30),
    activity("message-2", "message", 40, "Done"),
  ], { lastResponse: "Done", status: "completed", updatedAt: 50 });
  assert.deepEqual(entries.map((entry) => entry.activity.id), ["prompt-1", "message-1", "prompt-2", "message-2"]);
  assert.equal(entries[1].isFinalResponse, undefined);
  assert.equal(entries[3].isFinalResponse, true);
});

test("changed files stay attached to the final response of their own prompt", () => {
  const activities = [
    activity("prompt-1", "prompt", 10),
    activity("edit-1", "file", 20),
    activity("final-1", "message", 30),
    activity("prompt-2", "prompt", 40),
    activity("edit-2", "file", 50),
    activity("final-2", "message", 60),
  ];
  const entries = entriesFor(activities, {
    results: [
      { id: "result-1", response: "final-1", files: [], createdAt: 35 },
      { id: "result-2", response: "final-2", files: [], createdAt: 65 },
    ],
  }, (item) => item.kind === "file" ? [{ path: item.id, added: 1, removed: 0 }] : []);
  const files = fileChangesForFinalResponses(buildConversationFeed(entries));
  assert.deepEqual([...files].map(([id, changes]) => [id, changes.map((file) => file.path)]), [
    ["activity:final-1", ["edit-1"]], ["activity:final-2", ["edit-2"]],
  ]);
});

test("a cancelled request is one notice in the chat, not a tool event and not twice", () => {
  const notice = (id, createdAt, detail) =>
    activity(id, "interrupt", createdAt, detail, { title: "Prompt interrupted", status: "interrupted" });
  const activities = [
    activity("prompt", "prompt", 10),
    activity("read", "command", 20),
    // Lume's own cancel, then the CLI's record of the same cancel a moment later.
    notice("lume-cancel", 30, undefined),
    notice("cli-record", 33, "user"),
    activity("again", "prompt", 60),
    notice("later", 90, "tool_use"),
  ];
  const feed = buildConversationFeed(entriesFor(activities));
  assert.deepEqual(
    feed.map((item) => (item.kind === "trace" ? "trace" : item.entry.activity.kind)),
    ["prompt", "trace", "interrupt", "prompt", "interrupt"],
    "the notice sits outside the tool events, and the two records of one cancel collapse",
  );
  assert.equal(
    feed.filter((item) => item.kind === "entry" && item.entry.activity.kind === "interrupt").length,
    2,
    "a later cancel is a new notice",
  );
});

test("a compaction is one notice in the chat, not a tool event and not twice", () => {
  const notice = (id, createdAt) => activity(id, "compact", createdAt, undefined, { title: "Context compacted" });
  const activities = [
    activity("prompt", "prompt", 10),
    activity("read", "command", 20),
    // Codex can report one compaction from its live stream and from its rollout.
    notice("stream", 30),
    notice("rollout", 33),
    activity("again", "prompt", 60),
    notice("later", 90),
  ];
  assert.deepEqual(
    buildConversationFeed(entriesFor(activities)).map((item) => (item.kind === "trace" ? "trace" : item.entry.activity.kind)),
    ["prompt", "trace", "compact", "prompt", "compact"],
  );
});

test("a changed model is one notice, even when Lume and the log both report it", () => {
  const notice = (id, createdAt, detail) => activity(id, "model_change", createdAt, detail, { title: "Model changed" });
  const activities = [
    activity("prompt", "prompt", 10),
    notice("a", 20, '{"model":"gpt-b"}'),
    notice("b", 25, '{"model":"gpt-b"}'),
    notice("c", 30, '{"effort":"high"}'),
    activity("again", "prompt", 60),
  ];
  assert.deepEqual(
    buildConversationFeed(entriesFor(activities)).map((item) => (item.kind === "trace" ? "trace" : item.entry.activity.kind)),
    ["prompt", "model_change", "model_change", "prompt"],
    "the same change twice collapses; another change is its own notice",
  );
});

test("Claude's own notices are not shown as something the user sent", () => {
  const entries = entriesFor([
    activity("typed", "prompt", 10, "Rode os testes"),
    activity("notice", "prompt", 20, "<task-notification>\n<task-id>abc</task-id>\n<status>completed</status>\n</task-notification>"),
    activity("reminder", "prompt", 25, "<system-reminder>\nContext\n</system-reminder>"),
    activity("answer", "message", 30, "Os testes passaram"),
  ]);
  assert.deepEqual(entries.map((entry) => entry.activity.id), ["typed", "answer"]);
});

test("a new Lume Codex chat hides injected context and reconciles native completion echoes", () => {
  const context = "# AGENTS.md instructions\n\n<INSTRUCTIONS>\nProject rules\n</INSTRUCTIONS>\n<environment_context>\n<cwd>/work/lume</cwd>\n</environment_context>";
  const activities = [
    activity("local:chat:1000", "prompt", 1_000, "oi"),
    activity("codex-rollout:chat:context", "prompt", 3_113, context),
    activity("codex:chat:prompt:3244", "prompt", 3_244, "oi"),
    activity("codex:chat:turn:t:item:msg-1", "message", 5_160, "Oi! O que vamos fazer hoje?"),
    activity("codex:chat:response:5478", "message", 5_478, "Oi! O que vamos fazer hoje?"),
  ];
  const original = structuredClone(activities);
  const entries = entriesFor(activities);
  assert.deepEqual(entries.map((entry) => [entry.activity.kind, entry.activity.detail]), [
    ["prompt", "oi"],
    ["message", "Oi! O que vamos fazer hoje?"],
  ]);
  assert.deepEqual(activities, original, "rendering saved history must not mutate it");

  const nextTurn = entriesFor([
    ...activities,
    activity("local:chat:10000", "prompt", 10_000, "oi"),
    activity("codex:chat:turn:t2:item:msg-2", "message", 11_000, "Oi! O que vamos fazer hoje?"),
    activity("codex:chat:response:11400", "message", 11_400, "Oi! O que vamos fazer hoje?"),
  ]);
  assert.deepEqual(nextTurn.map((entry) => entry.activity.kind), ["prompt", "message", "prompt", "message"]);
});

test("injected environment records do not hide real requests about project instructions", () => {
  const environment = "<environment_context>\n<cwd>/work/lume</cwd>\n</environment_context>";
  const rules = "# AGENTS.md instructions for /work/lume\n\n<INSTRUCTIONS>\nRules\n</INSTRUCTIONS>";
  const entries = entriesFor([
    activity("environment", "prompt", 10, environment),
    activity("rules", "prompt", 20, rules),
    activity("question", "prompt", 30, "Explique o AGENTS.md e <environment_context>."),
    activity("pasted", "prompt", 40, `${rules}\n\nExplique essas instruções.`),
  ]);
  assert.deepEqual(entries.map((entry) => entry.activity.id), ["question", "pasted"]);
});

test("the resume filler the CLI writes does not split a prompt from its own copy", () => {
  // Sent once from Lume, then read back from the transcript after the CLI wrote its own answer in between.
  const entries = entriesFor([
    activity("local:chat:1", "prompt", 1_000, "commit everything"),
    activity("claude:chat:transcript:filler:0", "message", 2_000, "No response requested."),
    activity("claude:chat:transcript:user:0", "prompt", 3_000, "commit everything"),
    activity("claude:chat:transcript:error:0", "message", 4_000, "Failed to refresh OAuth token: retry in a minute"),
  ]);
  assert.deepEqual(entries.map((entry) => `${entry.activity.kind}:${entry.activity.detail}`), [
    "prompt:commit everything",
    "message:Failed to refresh OAuth token: retry in a minute",
  ]);
  // Sending the same text again after a real answer is a new prompt.
  const resent = entriesFor([
    activity("local:chat:1", "prompt", 1_000, "commit everything"),
    activity("claude:chat:transcript:error:0", "message", 4_000, "Failed to refresh OAuth token: retry in a minute"),
    activity("local:chat:2", "prompt", 9_000, "commit everything"),
  ]);
  assert.equal(resent.filter((entry) => entry.activity.kind === "prompt").length, 2);
});

test("an image shown at send time and its cache copy from the transcript are one attachment", () => {
  const shown = { id: "attachment:1:0", name: "image.jpg", mimeType: "image/jpeg", previewDataUrl: "data:image/jpeg;base64,AAAA" };
  const copy = { id: "response-file:abc", name: "1791581411129-0-image.jpg", mimeType: "image/jpeg", previewDataUrl: "", path: "/cache/prompt-attachments/1791581411129-0-image.jpg" };
  const entries = entriesFor([
    activity("local:chat:1", "prompt", 1_000, "what is this?", { attachments: [shown] }),
    activity("claude:chat:transcript:user:0", "prompt", 2_000, "what is this?", { attachments: [copy] }),
  ]);
  assert.equal(entries.length, 1);
  const [attachment] = entries[0].activity.attachments;
  assert.equal(entries[0].activity.attachments.length, 1, "no second chip without a photo");
  assert.equal(attachment.name, "image.jpg");
  assert.ok(attachment.previewDataUrl, "the photo is kept");
  assert.equal(attachment.path, copy.path, "and it knows where the file is");
  const other = { ...copy, id: "response-file:def", name: "1791581411130-1-other.png", path: "/cache/prompt-attachments/1791581411130-1-other.png" };
  const two = entriesFor([
    activity("local:chat:1", "prompt", 1_000, "two files", { attachments: [shown] }),
    activity("claude:chat:transcript:user:0", "prompt", 2_000, "two files", { attachments: [copy, other] }),
  ]);
  assert.equal(two[0].activity.attachments.length, 2);
});

test("the login-refresh notice disappears when the prompt went through on the retry, and stays when nothing followed it", () => {
  const notice = "Failed to refresh OAuth token: another Claude Code process is refreshing it or exited mid-refresh. Retry in a minute.";
  const retried = entriesFor([
    activity("local:chat:1", "prompt", 1_000, "commit everything"),
    activity("claude:chat:transcript:notice:0", "message", 2_000, notice),
    activity("claude:chat:transcript:user:0", "prompt", 5_000, "commit everything"),
    activity("claude:chat:transcript:answer:0", "message", 9_000, "Done, committed."),
  ]);
  assert.deepEqual(retried.map((entry) => `${entry.activity.kind}:${entry.activity.detail}`), ["prompt:commit everything", "message:Done, committed."]);
  const failed = entriesFor([
    activity("local:chat:1", "prompt", 1_000, "commit everything"),
    activity("claude:chat:transcript:notice:0", "message", 2_000, notice),
  ]);
  assert.equal(failed.length, 2, "an unanswered failure is still shown");
});

test("separate Claude edits to one file add up in the files changed after the final message", () => {
  const edit = (id, createdAt) => activity(`claude:chat:tool:${id}`, "file", createdAt, `edit ${id}`, { files: ["/work/src/a.ts"] });
  const counts = { "edit one": [3, 1], "edit two": [2, 2], "edit three": [4, 0] };
  const changes = (item) => (counts[item.detail] ? [{ path: "src/a.ts", added: counts[item.detail][0], removed: counts[item.detail][1] }] : []);
  const activities = [
    activity("prompt", "prompt", 10),
    edit("one", 20), edit("two", 30), edit("three", 40),
    activity("final", "message", 50, "Done."),
  ];
  const entries = entriesFor(activities, { results: [{ id: "r", response: "Done.", createdAt: 50, files: [], tests: [] }] }, changes);
  const feed = buildConversationFeed(entries, { workingDirectory: "/work" });
  const files = fileChangesForFinalResponses(feed, "/work").get("activity:final");
  assert.deepEqual(files, [{ path: "src/a.ts", added: 9, removed: 3 }]);
});

test("two Claude edits with the same size are both kept", () => {
  const activities = [
    activity("prompt", "prompt", 10),
    activity("claude:chat:tool:one", "file", 20, "edit one", { files: ["/work/src/a.ts"] }),
    activity("claude:chat:tool:two", "file", 30, "edit two", { files: ["/work/src/a.ts"] }),
  ];
  const entries = entriesFor(activities, {}, () => [{ path: "src/a.ts", added: 1, removed: 1 }]);
  assert.equal(entries.filter((entry) => entry.activity.kind === "file").length, 2);
});

test("separate Antigravity edits and step-indexed messages behave like Claude Code", () => {
  const edit = (step, createdAt) =>
    activity(`agy-tool:conv:${step}`, "file", createdAt, `edit ${step}`, { files: ["/work/src/a.ts"] });
  const counts = { "edit 2": [4, 1], "edit 3": [2, 2] };
  const changes = (item) => (counts[item.detail] ? [{ path: "src/a.ts", added: counts[item.detail][0], removed: counts[item.detail][1] }] : []);
  const activities = [
    activity("local:conv:1", "prompt", 10, "Atualize src/a.ts"),
    activity("agy-response:conv:1:1", "message", 20, "Verificando..."),
    edit(2, 30),
    edit(3, 40),
    activity("agy-response:conv:1:4", "message", 50, "Verificando..."),
  ];
  const entries = entriesFor(
    activities,
    { agent: "antigravity", results: [{ id: "r", response: "Verificando...", createdAt: 55, files: [], tests: [] }] },
    changes,
  );
  const feed = buildConversationFeed(entries, { workingDirectory: "/work" });
  assert.deepEqual(
    feed.map((item) => (item.kind === "trace" ? "trace" : item.entry.activity.id)),
    ["local:conv:1", "agy-response:conv:1:1", "trace", "agy-response:conv:1:4"],
  );
  const files = fileChangesForFinalResponses(feed, "/work").get("activity:agy-response:conv:1:4");
  assert.deepEqual(files, [{ path: "src/a.ts", added: 6, removed: 3 }]);
});

test("a file the final response names without its folder is not listed twice", async () => {
  const { mergeFileChanges, addFileChanges } = await import("../src/lib/fileChanges.ts");
  const files = [{ path: "src/lib/ActivityTraceGroup.svelte", added: 3, removed: 13 }, { path: "tests/a.test.mjs", added: 1, removed: 0 }];
  mergeFileChanges(files, [{ path: "ActivityTraceGroup.svelte", added: 0, removed: 0 }, { path: "README.md", added: 0, removed: 0 }]);
  assert.deepEqual(files.map((file) => [file.path, file.added, file.removed]), [
    ["src/lib/ActivityTraceGroup.svelte", 3, 13], ["tests/a.test.mjs", 1, 0], ["README.md", 0, 0],
  ]);
  const twoFolders = [{ path: "src/a/index.ts", added: 1, removed: 0 }, { path: "src/b/index.ts", added: 2, removed: 0 }];
  addFileChanges(twoFolders, [{ path: "index.ts", added: 0, removed: 0 }]);
  assert.equal(twoFolders.length, 3, "a name two folders share stays on its own");
});

test("a file named relative to another folder joins the absolute path of its edit, and a project file shows only its name", async () => {
  const { mergeFileChanges, displayFileChangePath } = await import("../src/lib/fileChanges.ts");
  // The session runs in /work/app/src-tauri but edits files of the project above it.
  const files = [{ path: "/work/app/src/lib/A.svelte", added: 7, removed: 6 }, { path: "/work/app/src/routes/+page.svelte", added: 8, removed: 8 }];
  mergeFileChanges(files, [{ path: "src/lib/A.svelte", added: 0, removed: 0 }, { path: "+page.svelte", added: 0, removed: 0 }], "/work/app/src-tauri");
  assert.deepEqual(files.map((file) => [file.path, file.added, file.removed]), [
    ["/work/app/src/lib/A.svelte", 7, 6], ["/work/app/src/routes/+page.svelte", 8, 8],
  ]);
  const roots = ["/work/app/src-tauri", "/work/app"];
  assert.equal(displayFileChangePath("/work/app/src/lib/A.svelte", roots), "A.svelte");
  assert.equal(displayFileChangePath("/other/place/B.ts", roots), "/other/place/B.ts", "a file outside the project keeps its folder");
  assert.equal(displayFileChangePath("src/lib/A.svelte"), "A.svelte");
  assert.equal(
    displayFileChangePath("/home/me/Projects/Lume/src/lib/A.svelte", ["/home/me/Projects/Lume/src-tauri/src"]),
    "/src/lib/A.svelte",
    "a file beside the agent's folder is named from the folder they share",
  );
  assert.equal(
    displayFileChangePath("/home/me/site/index.html", ["/home/me/Projects/Lume"]),
    "/home/me/site/index.html",
    "sharing only the home folder keeps the whole path",
  );
  assert.equal(displayFileChangePath("C:\\Users\\me\\Lume\\src\\a.ts", ["c:/users/me/Lume/src-tauri"]), "/src/a.ts");
  const twoOwners = [{ path: "/w/a/src/x.ts", added: 1, removed: 0 }, { path: "/w/b/src/x.ts", added: 2, removed: 0 }];
  mergeFileChanges(twoOwners, [{ path: "src/x.ts", added: 0, removed: 0 }]);
  assert.equal(twoOwners.length, 3, "a relative path two folders could own stays on its own");
});

test("files of the same folder are listed under it by name, and a file alone keeps its path", async () => {
  const { groupFilesByFolder } = await import("../src/lib/fileChanges.ts");
  const list = (paths, roots) => groupFilesByFolder(paths, (path) => path, roots).map(({ folder, files }) => [folder, ...files.map((entry) => entry.name)]);
  // The agent runs in src-tauri/src and edits files of the project above it too.
  const roots = ["/home/me/Projects/Lume/src-tauri/src"];
  assert.deepEqual(list([
    "/home/me/Projects/Lume/mobile/src/relay.ts", "state.rs", "/home/me/Projects/Lume/docs/A.md", "/home/me/Projects/Lume/mobile/src/native.ts",
    "bridge/a.rs", "/home/me/Projects/Lume/src-tauri/src/bridge/b.rs", "lib.rs", "/home/me/site/index.html", "/home/me/site/style.css",
  ], roots), [
    ["/mobile/src", "relay.ts", "native.ts"], [null, "state.rs"], [null, "/docs/A.md"], ["bridge", "a.rs", "b.rs"], [null, "lib.rs"],
    ["/home/me/site", "index.html", "style.css"],
  ]);
  assert.deepEqual(list(["C:\\Users\\me\\app\\src\\a.ts", "c:/users/me/app/src/b.ts", "C:\\Users\\me\\app\\c.ts"], ["C:\\Users\\me\\app"]), [["src", "a.ts", "b.ts"], [null, "c.ts"]]);
  assert.deepEqual(list([], roots), []);
});

test("a message sent while the agent works is marked, for Claude's queue and for a Codex turn", async () => {
  const { SENT_DURING_TURN_TITLE } = await import("../src/lib/sessionConversation.ts");
  const activities = [
    activity("claude:s:transcript:p1:0", "prompt", 10, "Corrija o login", { title: "You" }),
    activity("claude:s:tool:a", "command", 20),
    activity("claude:s:transcript:p2:0", "prompt", 30, "e rode os testes", { title: SENT_DURING_TURN_TITLE }),
    activity("codex:t:turn:u1:item:p", "prompt", 40, "Revise o relay"),
    activity("codex:t:turn:u1:item:c", "command", 50),
    activity("codex:t:turn:u1:item:p2", "prompt", 60, "olhe o node também"),
    activity("codex:t:turn:u2:item:p", "prompt", 90, "agora o mobile"),
  ];
  const marked = entriesFor(activities).filter((entry) => entry.activity.kind === "prompt").map((entry) => [entry.activity.detail, Boolean(entry.sentDuringTurn)]);
  assert.deepEqual(marked, [
    ["Corrija o login", false], ["e rode os testes", true], ["Revise o relay", false], ["olhe o node também", true], ["agora o mobile", false],
  ]);
});

test("a /compact turn shows only its compacted notice, not the prompt or what the agent did", () => {
  const activities = [
    activity("ask", "prompt", 10, "Fix the bug"),
    activity("answer", "message", 20, "Fixed."),
    activity("compact-prompt", "prompt", 30, "/compact"),
    activity("compact-reply", "message", 40, "Compacting the conversation…"),
    activity("compact-tool", "command", 45),
    activity("compacted", "compact", 50, undefined, { title: "Context compacted" }),
    activity("next", "prompt", 60, "Now the tests"),
    activity("next-answer", "message", 70, "Done."),
  ];
  assert.deepEqual(
    buildConversationFeed(entriesFor(activities)).map((item) => (item.kind === "trace" ? "trace" : item.entry.activity.id)),
    ["ask", "answer", "compacted", "next", "next-answer"],
  );
});

test("a /compact command is recognized with or without instructions, and nothing else is", () => {
  assert.equal(isCompactCommand("/compact"), true);
  assert.equal(isCompactCommand("  /compact keep the plan "), true);
  assert.equal(isCompactCommand("/compacted"), false);
  assert.equal(isCompactCommand("please /compact"), false);
});

test("restored SessionResult keeps exact durationMs and fileChanges even after file diffs are stripped", async () => {
  const { summarizeFileChanges } = await import("../src/lib/fileChanges.ts");
  const activities = [
    activity("p1", "prompt", 1_000, "Corrija o arquivo"),
    // Archived file activity stripped of its diff body on restart.
    activity("claude:s:file:1", "file", 2_000, "Editou src/app.ts", {
      title: "src/app.ts",
      files: ["src/app.ts"],
    }),
    activity("m1", "message", 18_000, "Correção concluída em src/app.ts."),
  ];
  const session = {
    id: "claude:restored",
    status: "waiting_for_input",
    workingDirectory: "/work",
    updatedAt: 18_000,
    results: [
      {
        id: "claude:restored-result-18000",
        response: "Correção concluída em src/app.ts.",
        createdAt: 18_000,
        files: ["src/app.ts"],
        tests: [],
        durationMs: 17_000,
        fileChanges: [{ path: "src/app.ts", added: 14, removed: 3 }],
      },
    ],
  };

  const entries = entriesFor(activities, session, (item) =>
    summarizeFileChanges(item.detail ?? "", item.files, "/work"),
  );
  const finalEntry = entries.find((entry) => entry.activity.id === "m1");
  assert.equal(finalEntry?.isFinalResponse, true);
  assert.equal(finalEntry?.durationMs, 17_000);

  const feed = buildConversationFeed(entries, { workingDirectory: "/work" });
  const files = fileChangesForFinalResponses(feed, "/work").get(finalEntry.id);
  assert.deepEqual(files, [{ path: "src/app.ts", added: 14, removed: 3 }]);
});

test("persisted result fileChanges do not double-count live separate edits and preserve duration when prompt is paged out", async () => {
  const { summarizeFileChanges } = await import("../src/lib/fileChanges.ts");
  const diff = [
    "diff --git a/src/a.ts b/src/a.ts",
    "--- a/src/a.ts",
    "+++ b/src/a.ts",
    "@@ -1,2 +1,4 @@",
    " const x = 1;",
    "-const y = 2;",
    "+const y = 3;",
    "+const z = 4;",
    "+const w = 5;",
  ].join("\n");
  const activities = [
    activity("claude:s:file:1", "file", 50_000, diff, { title: "src/a.ts", files: ["src/a.ts"] }),
    activity("claude:s:file:2", "file", 55_000, diff, { title: "src/a.ts", files: ["src/a.ts"] }),
    activity("m2", "message", 60_000, "Pronto."),
  ];
  const session = {
    id: "claude:long-turn",
    status: "waiting_for_input",
    workingDirectory: "/work",
    updatedAt: 60_000,
    results: [
      // Older result from a turn before the loaded window must not appear as an orphan entry.
      {
        id: "claude:long-turn-result-5000",
        response: "Turno antigo fora da página.",
        createdAt: 5_000,
        files: [],
        tests: [],
        durationMs: 4_000,
        fileChanges: [],
      },
      {
        id: "claude:long-turn-result-60000",
        response: "Pronto.",
        createdAt: 60_000,
        files: ["src/a.ts"],
        tests: [],
        durationMs: 45_000,
        fileChanges: [{ path: "src/a.ts", added: 6, removed: 2 }],
      },
    ],
  };

  const entries = entriesFor(activities, session, (item) =>
    summarizeFileChanges(item.detail ?? "", item.files, "/work"),
  );
  assert.equal(entries.some((entry) => entry.activity.detail?.includes("Turno antigo")), false);
  const finalEntry = entries.find((entry) => entry.activity.id === "m2");
  assert.equal(finalEntry?.isFinalResponse, true);
  assert.equal(finalEntry?.durationMs, 45_000);

  const feed = buildConversationFeed(entries, { workingDirectory: "/work" });
  const files = fileChangesForFinalResponses(feed, "/work").get(finalEntry.id);
  assert.deepEqual(files, [{ path: "src/a.ts", added: 6, removed: 2 }]);
});

test("legacy restored chat without persisted results infers final responses, duration, and changed files for completed turns", async () => {
  const { summarizeFileChanges } = await import("../src/lib/fileChanges.ts");
  const activities = [
    activity("p1", "prompt", 1_000, "Analise o repo"),
    activity("f1", "file", 3_000, "Editou notes.md", { title: "notes.md", files: ["notes.md"] }),
    activity("m1", "message", 11_000, "Primeira resposta."),
    activity("p2", "prompt", 20_000, "Tente outra coisa"),
    activity("m2", "message", 22_000, "Começando..."),
    activity("i2", "interrupt", 23_000, "Interrompido"),
    activity("p3", "prompt", 30_000, "Conclua agora"),
    activity("m3", "message", 45_000, "Tudo concluído."),
  ];
  const session = {
    id: "claude:legacy",
    status: "waiting_for_input",
    workingDirectory: "/work",
    updatedAt: 45_000,
    results: [],
  };

  const entries = entriesFor(activities, session, (item) =>
    summarizeFileChanges(item.detail ?? "", item.files, "/work"),
  );
  const byId = new Map(entries.map((entry) => [entry.activity.id, entry]));
  assert.equal(byId.get("m1")?.isFinalResponse, true);
  assert.equal(byId.get("m1")?.durationMs, 10_000);
  assert.equal(byId.get("m2")?.isFinalResponse, undefined, "interrupted turn is not marked final");
  assert.equal(byId.get("m3")?.isFinalResponse, true);
  assert.equal(byId.get("m3")?.durationMs, 15_000);

  const feed = buildConversationFeed(entries, { workingDirectory: "/work" });
  const files = fileChangesForFinalResponses(feed, "/work").get(byId.get("m1").id);
  assert.deepEqual(files, [{ path: "notes.md", added: 0, removed: 0 }]);
});

test("interleaveChatHandoffs keeps delegated cards anchored in place even after later prompts and status updates", () => {
  const activities = [
    activity("p1", "prompt", 1_000, "Delegue para @ipg"),
    activity("m1", "message", 5_000, "Deleguei para o ipg."),
    activity("p2", "prompt", 10_000, "Agora faça outra coisa"),
    activity("m2", "message", 14_000, "Feito."),
  ];
  const session = {
    id: "claude:1",
    status: "waiting_for_input",
    workingDirectory: "/work",
    updatedAt: 14_000,
    results: [
      { id: "res-1", response: "Deleguei para o ipg.", createdAt: 5_000, files: [] },
      { id: "res-2", response: "Feito.", createdAt: 14_000, files: [] },
    ],
  };
  const entries = entriesFor(activities, session);
  const feed = buildConversationFeed(entries, { workingDirectory: "/work" });

  const delegated = {
    id: "handoff:5100:ipg",
    sourceSessionId: "claude:1",
    sourceName: "Claude",
    sourceSeed: "claude:1",
    targetSessionId: "codex:ipg",
    targetName: "ipg",
    targetSeed: "codex:ipg",
    instruction: "Execute IPG-1538",
    status: "sent",
    direct: false,
    chainDepth: 1,
    sourceResultId: "res-1",
    createdAt: 5_100,
    // Even if updatedAt is much newer than later prompts (e.g. confirmed/retried later), card must stay anchored.
    updatedAt: 99_000,
  };
  const direct = {
    id: "handoff:11000:web",
    sourceSessionId: "claude:1",
    sourceName: "Claude",
    sourceSeed: "claude:1",
    targetSessionId: "codex:web",
    targetName: "web",
    targetSeed: "codex:web",
    instruction: "Confira a tela",
    status: "sent",
    direct: true,
    chainDepth: 1,
    sourceResultId: null,
    createdAt: 11_000,
    updatedAt: 11_000,
  };

  const timeline = interleaveChatHandoffs(feed, [direct, delegated]);
  assert.deepEqual(
    timeline.map((item) => (item.kind === "handoff" ? `handoff:${item.handoff.targetName}` : item.entry.activity.id)),
    ["p1", "m1", "handoff:ipg", "p2", "handoff:web", "m2"],
  );
});
