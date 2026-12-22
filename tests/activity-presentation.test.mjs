import assert from "node:assert/strict";
import {
  activityCategory,
  activityDisplayTitle,
  activityGroupSummary,
  activityRunFiles,
  activityRunTitle,
  activityThinkingLabel,
  activityThinkingState,
  formatAgentDuration,
  groupConsecutiveTraceActivities,
  isGenericAnalysisPlaceholder,
  isHiddenAgentActivity,
  isWaitingActivity,
  activityPreview,
  needsUserAuthorization,
  sessionThinkingLabel,
} from "../src/lib/activityPresentation.ts";

const activity = (kind, title, detail = "", files = []) => ({
  id: `${kind}:${title}`,
  kind,
  title,
  detail,
  status: "completed",
  createdAt: 1,
  files,
  attachments: [],
  appendDetail: false,
});

const events = [
  activity("tool", "functions · exec", "rg -n workflow src"),
  activity("command", "Command", "cargo test --lib"),
  activity("file", "Files changed", "", ["src/main.rs", "src/lib.rs"]),
];

assert.equal(activityCategory(events[0]), "search");
assert.equal(activityCategory(events[1]), "test");
assert.equal(activityCategory(events[2]), "edit");
assert.equal(activityThinkingState(events[0]), "searching");
assert.equal(activityThinkingState(events[1]), "solving");
assert.equal(activityThinkingState(events[2]), "shaping");
assert.equal(activityThinkingState(activity("prompt", "User prompt")), "listening");
assert.equal(activityThinkingState(activity("message", "Agent response")), "composing");
assert.equal(activityThinkingState(activity("analysis", "Reasoning")), "breathing");
assert.equal(activityThinkingState(activity("command", "Command", "npm run dev")), "working");
assert.equal(activityThinkingState(activity("tool", "functions · notify", "ready")), "working");
assert.equal(activityThinkingState(activity("tool", "mcp__jira__search", "{}")), "connecting");

// An agent that only waits for a background command says so, and says for which one.
{
  const waiting = { ...activity("tool", "{}", "{}"), status: "running" };
  const shell = (id, title, status = "running", createdAt = 1) => ({ ...activity("shell", title, "npm run render"), id, status, createdAt });
  const session = (...activities) => ({ status: "running", activities });
  assert.equal(isWaitingActivity(waiting), true);
  assert.equal(isWaitingActivity(activity("tool", '{"block":true,"task_id":"b1"}')), true);
  assert.equal(isWaitingActivity(activity("tool", '{"task_id":"b1"}')), false, "stopping a task is not waiting for it");
  assert.equal(isWaitingActivity(activity("tool", "TaskOutput")), true);
  assert.equal(isWaitingActivity(activity("command", "sleep 5")), false);
  assert.equal(activityThinkingState(waiting), "breathing");
  assert.equal(sessionThinkingLabel(session(shell("a", "Render the video"), waiting), waiting, "pt-BR"), "Esperando: Render the video");
  assert.equal(sessionThinkingLabel(session(shell("a", "Render the video"), waiting), waiting, "en"), "Waiting for: Render the video");
  assert.equal(sessionThinkingLabel(session(shell("a", "First", "running", 1), shell("b", "Second", "running", 2), waiting), waiting, "pt-BR"), "Esperando: Second +1");
  assert.equal(sessionThinkingLabel(session(shell("a", "Done", "completed", Date.now()), waiting), waiting, "pt-BR"), "Esperando…");
  assert.equal(sessionThinkingLabel(session(shell("a", "x".repeat(90)), waiting), waiting, "en").length, "Waiting for: ".length + 60);
  assert.equal(sessionThinkingLabel(session(shell("a", "Render"), waiting), { ...waiting, status: "completed" }, "pt-BR"), "Pensando…", "the wait is over");
  assert.equal(sessionThinkingLabel(session(shell("a", "Render")), activity("command", "npm test", "npm run dev"), "pt-BR"), "Executando…");
  assert.equal(sessionThinkingLabel(session(), undefined, "en"), "Thinking…");
  assert.equal(activityDisplayTitle(waiting, "pt-BR"), "Esperando um comando em segundo plano");
  assert.equal(activityDisplayTitle({ ...waiting, status: "completed" }, "en"), "Waited for a background command");
}
// The raw input of a tool is never its title.
assert.equal(activityDisplayTitle(activity("tool", '{"pattern":"**/*.ts"}'), "pt-BR"), "**/*.ts");
assert.equal(activityDisplayTitle(activity("tool", '{"limit":3}'), "pt-BR"), "Ferramenta utilizada");
assert.equal(activityDisplayTitle(activity("tool", '{"prompt":"cut in the mid'), "en"), "Used a tool");
assert.equal(activityPreview(activity("tool", "x", "{}")), "");
assert.equal(activityPreview(activity("tool", "x", "ready")), "ready");
assert.equal(activityThinkingState(activity("plan", "Plan updated")), "weaving");
assert.equal(activityThinkingLabel("solving", "en"), "Solving…");
assert.equal(activityThinkingLabel("solving", "pt-BR"), "Resolvendo…");
assert.equal(
  activityGroupSummary(events, "en"),
  "2 files edited, searched the project, 1 check",
);
assert.equal(
  activityGroupSummary(events, "pt-BR"),
  "2 arquivos alterados, projeto pesquisado, 1 validação",
);
const compactTrace = [
  { ...activity("file", "Files changed", "", ["src/main.rs"]), id: "file-1" },
  ...["echo first", "echo second", "echo third"].map((detail, index) => ({
    ...activity("command", "Command", detail), id: `command-${index}`,
  })),
  { ...activity("test", "Check", "cargo test"), id: "test-1" },
];
const compactRuns = groupConsecutiveTraceActivities(compactTrace);
assert.deepEqual(compactRuns.map((run) => run.activities.length), [1, 3, 1]);
assert.equal(activityRunTitle(compactRuns[1], "pt-BR"), "3 comandos executados");
assert.equal(activityRunTitle(compactRuns[1], "en"), "3 commands run");
const readRuns = groupConsecutiveTraceActivities([
  { ...activity("command", "sed -n '1,40p' src/composer.rs", "composer content"), id: "read-1" },
  { ...activity("command", 'cat "src/shell.rs" src/transcript.rs', "shell content"), id: "read-2" },
]);
assert.deepEqual(readRuns.map((run) => run.category), ["read"]);
assert.deepEqual(activityRunFiles(readRuns[0]), ["src/composer.rs", "src/shell.rs", "src/transcript.rs"]);
assert.equal(activityRunTitle(readRuns[0], "en"), "Read 3 files");
assert.equal(activityRunTitle(readRuns[0], "pt-BR"), "3 arquivos lidos");
assert.equal(activityCategory(activity("command", "cat src/parser.rs", "the file documents rg usage")), "read");
assert.deepEqual(activityRunFiles({ id: "edited", category: "edit", activities: [
  activity("file", "Files changed", "", ["src/main.rs", "src/main.rs", "*** Begin Patch\n+bad"]),
] }), ["src/main.rs"]);
assert.deepEqual(groupConsecutiveTraceActivities([
  compactTrace[1],
  { ...compactTrace[2], status: "failed" },
  compactTrace[3],
]).map((run) => run.activities.length), [1, 1, 1]);
assert.equal(isHiddenAgentActivity(activity("tool", "functions · update_plan")), true);
assert.equal(isHiddenAgentActivity(activity("tool", "functions.get_goal")), true);
assert.equal(isGenericAnalysisPlaceholder({ ...activity("analysis", "Analisando a solicitação"), status: "running" }), true);
assert.equal(isGenericAnalysisPlaceholder(activity("analysis", "Analisando a solicitação")), true);
assert.equal(isGenericAnalysisPlaceholder(activity("analysis", "Análise concluída")), true);
assert.equal(isGenericAnalysisPlaceholder(activity("analysis", "Analysis completed")), true);
assert.equal(isGenericAnalysisPlaceholder(activity("analysis", "Análise concluída", "[]")), true);
assert.equal(isGenericAnalysisPlaceholder(activity("analysis", "Análise concluída", "Analisei o fluxo de autenticação.")), false);
assert.equal(formatAgentDuration(0), "< 1s");
assert.equal(formatAgentDuration(42_400), "42s");
assert.equal(formatAgentDuration(134_000), "2m 14s");
assert.equal(formatAgentDuration(7_440_000), "2h 4m");
assert.equal(needsUserAuthorization("Você autoriza que eu continue?"), true);
assert.equal(needsUserAuthorization("voce me autoriza a executar o comando?"), true);
assert.equal(needsUserAuthorization("Do you authorize me to run this command?"), true);
assert.equal(needsUserAuthorization("May I proceed with the installation?"), true);
assert.equal(needsUserAuthorization("¿Me autorizas a eliminar este archivo?"), true);
assert.equal(needsUserAuthorization("Est-ce que vous m’autorisez à continuer ?"), true);
assert.equal(needsUserAuthorization("Erlauben Sie mir, diesen Befehl auszuführen?"), true);
assert.equal(needsUserAuthorization("Mi autorizzi a procedere?"), true);
assert.equal(needsUserAuthorization(
  "O reinício não foi executado porque a autorização do Docker expirou nas duas tentativas. As APIs permanecem no estado anterior.\n\nAutorize novamente o acesso ao daemon Docker para eu concluir o reinício.",
), true);
assert.equal(needsUserAuthorization("Please authorize access to the Docker daemon again so I can finish the restart."), true);
assert.equal(needsUserAuthorization("Autoriza de nuevo el acceso al daemon para que pueda completar el reinicio."), true);
assert.equal(needsUserAuthorization("A documentação usa a frase 'você autoriza' como exemplo."), false);
assert.equal(needsUserAuthorization("The documentation explains what 'do you authorize' means."), false);
assert.equal(needsUserAuthorization("Você autoriza esta alteração."), false);
assert.equal(needsUserAuthorization("A autorização foi concluída."), false);
assert.equal(needsUserAuthorization("A autorização expirou, mas nenhuma nova tentativa é necessária."), false);
assert.equal(needsUserAuthorization("O guia explica como autorizar novamente o Docker para desenvolvimento."), false);

console.log("activity presentation test suite passed");

// ── git events ──
const git = (title, detail = "") => activity("command", title, detail);
assert.equal(activityCategory(git("git status")), "git");
assert.equal(activityCategory(git("git grep -n workflow")), "git", "git grep is git work, not a search");
assert.equal(activityCategory(git("gh pr create --title x")), "git");
assert.equal(activityCategory(git("cd /work && git add -A && git commit -m x")), "git");
assert.equal(activityCategory(git("rg -n git src")), "search");
assert.equal(activityCategory(git("cat .gitignore")), "read", "a .gitignore path is not a git command");
assert.equal(activityCategory(activity("tool", "functions · exec_command", JSON.stringify({ cmd: "git log -3" }))), "git");
assert.equal(activityThinkingState(git("git push origin main")), "working");
assert.equal(activityDisplayTitle(git("git push -u origin feat/x"), "pt-BR"), "Push → origin/feat/x");
assert.equal(activityDisplayTitle(git("git switch -c fix/y"), "en"), "New branch · fix/y");
const gitRuns = groupConsecutiveTraceActivities([
  { ...git("git add -A"), id: "g1" },
  { ...git("git commit -m done"), id: "g2" },
  { ...git("npm run dev"), id: "c1" },
  { ...git("npm run build"), id: "c2" },
]);
assert.deepEqual(gitRuns.map((run) => [run.category, run.activities.length]), [["git", 1], ["git", 1], ["command", 2]]);
assert.equal(activityGroupSummary([git("git status"), git("git diff")], "en"), "2 git operations");
assert.equal(activityGroupSummary([git("git status"), git("npm run dev")], "pt-BR"), "1 operação git, 1 comando");
await import("./git-events.test.mjs");

// Skills and instruction files read as their own events.
{
  const { activityCategory: category, activityDisplayTitle: title } = await import("../src/lib/activityPresentation.ts");
  const make = (extra) => ({ id: "x", kind: "tool", title: "", status: "completed", createdAt: 1, files: [], ...extra });
  const skill = make({ title: "Skill", detail: "artifact-design" });
  console.assert(category(skill) === "skill");
  if (title(skill, "pt-BR") !== "Usou a skill artifact-design") throw new Error(title(skill, "pt-BR"));
  const codexSkill = make({ kind: "command", title: "exec", detail: "sed -n '1,200p' /home/dev/.codex/skills/release-notes/SKILL.md" });
  if (category(codexSkill) !== "skill" || title(codexSkill, "en") !== "Used the release-notes skill") throw new Error(title(codexSkill, "en"));
  const loaded = make({ title: "Instructions", detail: "/work/app/CLAUDE.md", files: ["/work/app/CLAUDE.md"] });
  if (title(loaded, "pt-BR") !== "Leu as instruções de CLAUDE.md") throw new Error(title(loaded, "pt-BR"));
  const readAgents = make({ kind: "command", title: "exec", detail: "cat AGENTS.md" });
  if (category(readAgents) !== "instruction") throw new Error(category(readAgents));
  // Editing the instruction file is still an edit.
  if (category(make({ kind: "file", title: "File changed", detail: "--- a/CLAUDE.md" })) !== "edit") throw new Error("edit");
  // A command that merely mentions agents is not an instruction read.
  if (category(make({ kind: "command", title: "exec", detail: "grep -rn agents src" })) === "instruction") throw new Error("false positive");
  console.log("skill and instruction tests passed");
}
{
  const { activityDisplayTitle: title } = await import("../src/lib/activityPresentation.ts");
  const sub = { id: "s", kind: "subagent", title: "Subagent · /root/Reviewer", status: "running", createdAt: 1, files: [] };
  if (title(sub, "pt-BR") !== "Subagente Reviewer") throw new Error(title(sub, "pt-BR"));
  console.log("subagent title test passed");
}

{
  // Pieces of a command that are not files (a pattern, a sed script, a stray bracket) do not show up as read files.
  const read = (command) => activityRunFiles({ id: "r", category: "read", activities: [activity("command", command)] });
  assert.deepEqual(read("cat src/a.ts"), ["src/a.ts"]);
  assert.deepEqual(read("sed -n '1,40p' src/lib/b.svelte"), ["src/lib/b.svelte"]);
  assert.deepEqual(read("sed -n '/start|^end/,/stop/p' src/lib/b.svelte"), ["src/lib/b.svelte"]);
  assert.deepEqual(read("sed -n -e '/x/p' src/c.ts"), ["src/c.ts"]);
  assert.deepEqual(read("head -n 5 \"/work/my dir/d.md\""), ["/work/my dir/d.md"]);
  assert.deepEqual(read("cat src/*.ts src/[ab]/e.ts"), [], "globs are patterns, not one file");
  assert.deepEqual(read("cat /etc/hosts"), ["/etc/hosts"]);
  assert.deepEqual(read("tail -n 20 'logs/a|^/]'"), []);
  console.log("read files test passed");
}

{
  // A command that changed several files, with a detail that is not a diff of each one: no file borrows it.
  const { activityRunFileDetail: detailFor } = await import("../src/lib/activityPresentation.ts");
  const ev = (id, detail, files) => ({ id, kind: "file", title: "Edit", detail, status: "completed", createdAt: 1, files, attachments: [] });
  const script = ev("bulk", "diff --git a/src/a.svelte b/src/a.svelte\n--- a/src/a.svelte\n+++ b/src/a.svelte\n@@ -1 +1 @@\n-x\n+y\n", ["src/a.svelte", "src/b.svelte", "src/c.svelte"]);
  const run = { id: "r", category: "edit", activities: [script] };
  if (!detailFor(run, "src/a.svelte").includes("+y")) throw new Error("the file the diff names keeps its own chunk");
  if (detailFor(run, "src/b.svelte") !== "") throw new Error("a file the diff does not name gets no borrowed diff");
  const single = { id: "s", category: "edit", activities: [ev("one", "rewrote it", ["src/d.svelte"])] };
  if (detailFor(single, "src/d.svelte") !== "rewrote it") throw new Error("an event about one file still shows its detail");
  const read = { id: "rd", category: "read", activities: [ev("rd", "file text", ["src/e.ts", "src/f.ts"])] };
  if (detailFor(read, "src/f.ts") !== "file text") throw new Error("reads keep what was read");

  // Antigravity read_file, skills and .agents/rules instructions render like Claude Code without polluting activity.files.
  const agyReads = groupConsecutiveTraceActivities([
    { ...activity("tool", "Read · G:\\Projetos\\Lume\\README.md", "1: # Lume"), id: "agy-tool:c:1" },
    { ...activity("tool", "Read · G:\\Projetos\\Lume\\package.json", "1: {}"), id: "agy-tool:c:2" },
  ]);
  assert.equal(agyReads.length, 1);
  assert.equal(agyReads[0].category, "read");
  assert.deepEqual(activityRunFiles(agyReads[0]), ["G:\\Projetos\\Lume\\README.md", "G:\\Projetos\\Lume\\package.json"]);
  assert.equal(activityRunTitle(agyReads[0], "pt-BR"), "2 arquivos lidos");
  assert.equal(detailFor(agyReads[0], "G:\\Projetos\\Lume\\README.md"), "1: # Lume");

  const agySkill = activity("tool", "Read · C:\\Users\\Dev\\.gemini\\antigravity-cli\\builtin\\skills\\agy-customizations\\SKILL.md", "---");
  assert.equal(activityCategory(agySkill), "skill");
  assert.equal(activityDisplayTitle(agySkill, "pt-BR"), "Usou a skill agy-customizations");

  const agyRule = activity("tool", "Read · G:\\Projetos\\Lume\\.agents\\rules\\rust-style.md", "# Rust");
  assert.equal(activityCategory(agyRule), "instruction");
  assert.equal(activityDisplayTitle(agyRule, "pt-BR"), "Leu as instruções de rust-style.md");
  console.log("run file detail test passed");
}
