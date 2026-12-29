import type { AgentSession, SessionActivity } from "$lib/domain";
import type { Language } from "$lib/i18n";
// Node executes this module directly in the focused presentation test; Vite resolves the same source in the app.
// @ts-expect-error TypeScript's bundler mode disallows the explicit source extension used by Node.
import { gitActivityInfo, gitEventTitle } from "./gitEvents.ts";
// @ts-expect-error Node runs the same source in the focused presentation tests.
import { isUsageLimitActivity } from "./agentNotices.ts";
// @ts-expect-error Node runs the same source in the focused presentation tests.
import { mcpActivityInfo, mcpEventTitle, mcpRunTitle, parseMcpToolName, sameMcpTool } from "./mcpEvents.ts";
// @ts-expect-error Node runs the same source in the focused presentation tests.
import { fileDiffChunk } from "./reviewDiffs.ts";
// @ts-expect-error Node runs the same source in the focused presentation tests.
import { sessionShells } from "./sessionShells.ts";

export type ActivityCategory = "edit" | "git" | "read" | "search" | "test" | "command" | "tool" | "plan" | "skill" | "instruction" | "mcp";
export type ActivityThinkingState = "working" | "searching" | "solving" | "listening" | "connecting" | "weaving" | "composing" | "breathing" | "shaping";

function firstLine(value?: string): string {
  return String(value ?? "").split(/\n/, 1)[0].trim();
}

function normalizedToolTitle(value: string): string {
  return value
    .replace(/^functions\s*[·:]\s*/i, "")
    .replace(/^functions[.:/]/i, "")
    .trim();
}

const waitingTool = /^(?:yield|wait|wait_agent|sleep|(?:task|bash|agent)_?output(?:_?tool)?)$/i;

/**
 * A tool with no path, command or query is titled with its raw input ("{}", `{"pattern":…}`): not something to
 * read. This is the one field of it that says what the tool did, or null when the title is a normal one.
 */
function rawInputSubject(title: string): string | null {
  if (!/^\{\s*(?:"|\})/.test(title)) return null;
  const input = parsedInput(title);
  const subject = ["description", "title", "subject", "name", "pattern"].map((key) => input?.[key]).find((value) => typeof value === "string" && value.trim());
  return subject ? firstLine(String(subject)) : "";
}

function parsedInput(title: string): Record<string, unknown> | null {
  if (!title.startsWith("{") || !title.endsWith("}")) return null;
  try {
    return JSON.parse(title);
  } catch {
    return null;
  }
}

/** The agent is doing nothing but waiting for work it left in the background. */
export function isWaitingActivity(activity: SessionActivity): boolean {
  if (activity.kind !== "tool") return false;
  const title = normalizedToolTitle(activity.title);
  if (waitingTool.test(title)) return true;
  const input = parsedInput(title);
  if (!input) return false;
  return Object.keys(input).length === 0 || "bash_id" in input || ("task_id" in input && "block" in input);
}

const instructionFile = /(?:^|[\\/\s"'`])(CLAUDE(?:\.local)?\.md|AGENTS(?:\.override)?\.md|GEMINI\.md|\.cursorrules|copilot-instructions\.md|(?:\.claude|\.agents?)[\\/]rules[\\/][^\s"'`]+\.md)(?=$|[\s"'`;|&)])/i;
const skillFile = /([^\\/\s"'`]+)[\\/]SKILL\.md(?=$|[\s"'`;|&)])/i;

/** A skill the agent used: Claude's Skill tool names it; other agents read the skill's SKILL.md. */
export function activitySkill(activity: SessionActivity): string | null {
  if (normalizedToolTitle(activity.title) === "Skill") return firstLine(activity.detail) || null;
  if (activity.kind === "file") return null;
  return `${activity.title}\n${activity.detail ?? ""}`.match(skillFile)?.[1] ?? null;
}

/** An instruction file the agent read: CLAUDE.md, AGENTS.md, GEMINI.md, a rules file… (Claude also reports the ones it loads). */
export function activityInstructionFile(activity: SessionActivity): string | null {
  if (activity.kind === "file") return null;
  if (normalizedToolTitle(activity.title) === "Instructions") {
    const path = activity.files[0] ?? firstLine(activity.detail);
    return path.split(/[\\/]/).at(-1) || path || null;
  }
  const match = `${activity.title}\n${activity.detail ?? ""}`.match(instructionFile)?.[1];
  return match ? match.split(/[\\/]/).at(-1) ?? match : null;
}

export function activityCategory(activity: SessionActivity): ActivityCategory {
  // An MCP tool is named after its server whatever it does, so its name decides before the guesses below.
  if (activity.kind === "tool" && parseMcpToolName(activity.title)) return "mcp";
  if (activitySkill(activity)) return "skill";
  if (activityInstructionFile(activity)) return "instruction";
  const title = normalizedToolTitle(activity.title).toLowerCase();
  const detail = firstLine(activity.detail).toLowerCase();
  const searchable = `${title} ${detail}`;
  if (activity.kind === "plan" || /(?:^|[._/-])update_plan$/.test(title)) return "plan";
  if (activity.kind === "file" || /apply_patch|patch|edit(?:ed)?\s+file/.test(title)) return "edit";
  // Before test/search/read: `git grep` and `git diff` are git work first.
  if (gitActivityInfo(activity)) return "git";
  if (activity.kind === "test") return "test";
  if (/web.?search|search_query|pesquisa na web/.test(searchable)) return "search";
  if (/^\s*(?:cat|sed\s+-n|head|tail|bat|type|ls|stat)\b/.test(title)) return "read";
  if (/\b(?:rg|grep|find|fd)\b/.test(searchable) || /search|searched|buscar|procurar/.test(title)) return "search";
  if (/view_image|read|inspect|open file|imagem inspecionada/.test(title)) return "read";
  if (/^\s*(?:cat|sed\s+-n|head|tail|bat|type|ls|stat)\b/.test(title) || /^\s*(?:cat|sed\s+-n|head|tail|bat|type|ls|stat)\b/.test(detail)) return "read";
  if (
    activity.kind === "command"
    || /^(?:exec|exec_command|shell|terminal)$/.test(title)
    || /functions[.:/]exec/.test(activity.title.toLowerCase())
  ) {
    return /\b(?:test|check|lint|build|pytest|vitest|jest)\b/.test(detail) ? "test" : "command";
  }
  return "tool";
}

export function activityThinkingState(activity: SessionActivity): ActivityThinkingState {
  if (["prompt", "queued_prompt", "codex_queued_prompt"].includes(activity.kind)) return "listening";
  if (activity.kind === "message") return "composing";
  if (activity.kind === "analysis") return "breathing";
  if (isWaitingActivity(activity)) return "breathing";
  switch (activityCategory(activity)) {
    case "edit": return "shaping";
    case "read": return "listening";
    case "search": return "searching";
    case "test": return "solving";
    case "command": return "working";
    case "git": return "working";
    case "plan": return "weaving";
    case "mcp": return "connecting";
    default: return "working";
  }
}

export function activityThinkingLabel(state: ActivityThinkingState, language: Language): string {
  const portuguese = language === "pt-BR";
  const labels: Record<ActivityThinkingState, [string, string]> = {
    working: ["Running…", "Executando…"],
    searching: ["Searching…", "Procurando…"],
    solving: ["Solving…", "Resolvendo…"],
    listening: ["Listening…", "Ouvindo…"],
    connecting: ["Connecting…", "Conectando…"],
    weaving: ["Planning…", "Planejando…"],
    composing: ["Composing…", "Escrevendo…"],
    breathing: ["Thinking…", "Pensando…"],
    shaping: ["Shaping…", "Editando…"],
  };
  return labels[state][portuguese ? 1 : 0];
}

/**
 * What the agent is doing now. While it only waits for a background command, the command is named: a bare
 * "Running…" that lasts for half an hour looks like an agent that froze.
 */
export function sessionThinkingLabel(session: Pick<AgentSession, "status" | "activities">, activity: SessionActivity | undefined, language: Language): string {
  if (!activity) return activityThinkingLabel("breathing", language);
  if (activity.status !== "running" || !isWaitingActivity(activity)) return activityThinkingLabel(activityThinkingState(activity), language);
  const pt = language === "pt-BR";
  const shells = sessionShells(session).filter((shell) => shell.status === "running");
  if (!shells.length) return pt ? "Esperando…" : "Waiting…";
  const title = firstLine(shells[0].title);
  const name = title.length > 60 ? `${title.slice(0, 59).trimEnd()}…` : title;
  return `${pt ? "Esperando" : "Waiting for"}: ${name}${shells.length > 1 ? ` +${shells.length - 1}` : ""}`;
}

export function isPresentableTraceActivity(activity: SessionActivity): boolean {
  if (isUsageLimitActivity(activity)) return false;
  if (["prompt", "message", "analysis", "interrupt", "compact", "connection", "model_change", "shell", "user_command", "peer_message", "subagent_message", "subagent_report", "monitor", "monitor_event", "queued_prompt", "codex_queued_prompt", "plan", "plan_document", "warning"].includes(activity.kind)) return false;
  const title = normalizedToolTitle(activity.title).toLowerCase();
  return !/^(?:create_goal|get_goal|update_goal|update_plan)$/.test(title);
}

export function isHiddenAgentActivity(activity: SessionActivity): boolean {
  // The one the CLI said in the chat stays there, as a notice (see `cliNotice`).
  if (isUsageLimitActivity(activity)) return activity.kind !== "message" || !activity.detail;
  if (["plan", "plan_document", "queued_prompt", "codex_queued_prompt", "warning", "shell", "monitor"].includes(activity.kind)) return true;
  const title = normalizedToolTitle(activity.title).toLowerCase();
  return /^(?:create_goal|get_goal|update_goal|update_plan)$/.test(title);
}

export function isGenericAnalysisPlaceholder(activity: SessionActivity): boolean {
  if (activity.kind !== "analysis") return false;
  const title = normalizedToolTitle(activity.title)
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase();
  if (title === "analisando a solicitacao" || title === "analyzing request") return true;
  const detail = activity.detail?.trim();
  return (title === "analise concluida" || title === "analysis completed")
    && (!detail || ["[]", "{}", "null"].includes(detail));
}

export function needsUserAuthorization(text?: string): boolean {
  const normalized = String(text ?? "")
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase();
  const compact = normalized.replace(/\s+/g, " ").trim();
  const directAuthorizationQuestions = [
    /\bvoce\s+(?:me\s+)?autoriza\b[^?\n]{0,240}\?/,
    /\bdo\s+you\s+(?:authorize|allow|approve|permit)\b[^?\n]{0,240}\?/,
    /\b(?:may|can)\s+i\s+(?:proceed|continue|run|execute|change|modify|delete|access|open|send|install)\b[^?\n]{0,240}\?/,
    /\b(?:me\s+)?autorizas\b[^?\n]{0,240}\?/,
    /\b(?:puedo|puedo\s+yo)\s+(?:proceder|continuar|ejecutar|cambiar|modificar|eliminar|acceder|abrir|enviar|instalar)\b[^?\n]{0,240}\?/,
    /\b(?:m['’])?autorisez-vous\b[^?\n]{0,240}\?/,
    /\best-ce\s+que\s+vous\s+(?:m['’])?autorisez\b[^?\n]{0,240}\?/,
    /\b(?:erlauben|genehmigen)\s+sie\b[^?\n]{0,240}\?/,
    /\bmi\s+autorizzi\b[^?\n]{0,240}\?/,
    /\bposso\s+(?:procedere|continuare|eseguire|modificare|eliminare|accedere|aprire|inviare|installare)\b[^?\n]{0,240}\?/,
  ];
  const explicitAuthorizationRetries = [
    /(?:^|[.!?]\s+)(?:por favor[,\s]+)?autorize\s+(?:novamente|de novo)\b.{0,240}\b(?:para|pra)\b/,
    /(?:^|[.!?]\s+)(?:please\s+)?(?:authorize|approve|allow|grant)\b.{0,160}\b(?:again|once more)\b/,
    /(?:^|[.!?]\s+)(?:por favor[,\s]+)?(?:autoriza\s+de\s+nuevo|vuelve\s+a\s+autorizar)\b.{0,240}\bpara\b/,
    /(?:^|[.!?]\s+)(?:veuillez\s+)?autorisez\b.{0,120}\b(?:a\s+nouveau|de\s+nouveau)\b/,
    /(?:^|[.!?]\s+)(?:bitte\s+)?(?:autorisieren|genehmigen)\b.{0,120}\berneut\b/,
    /(?:^|[.!?]\s+)(?:per\s+favore[,\s]+)?autorizza\s+(?:nuovamente|di\s+nuovo)\b/,
  ];
  return directAuthorizationQuestions.some((pattern) => pattern.test(normalized))
    || explicitAuthorizationRetries.some((pattern) => pattern.test(compact));
}

export function activityPreview(activity: SessionActivity): string {
  // An empty input says nothing: shown, it reads as a glitch.
  if (/^(?:\{\s*\}|\[\s*\]|null)$/.test(activity.detail?.trim() ?? "")) return "";
  const line = firstLine(activity.detail)
    .replace(/^\{\s*"cmd"\s*:\s*"/i, "")
    .replace(/"\s*\}\s*$/, "");
  return line.length > 150 ? `${line.slice(0, 147)}…` : line;
}

export function activityDisplayTitle(activity: SessionActivity, language: Language): string {
  const pt = language === "pt-BR";
  const category = activityCategory(activity);
  if (category === "git") {
    const git = gitActivityInfo(activity);
    if (git) return gitEventTitle(git, language);
  }
  if (category === "edit") {
    const count = new Set(activity.files).size;
    if (count > 0) return pt ? `${count} arquivo${count === 1 ? " alterado" : "s alterados"}` : `${count} file${count === 1 ? " edited" : "s edited"}`;
    return pt ? "Arquivos alterados" : "Edited files";
  }
  if (activity.kind === "subagent") {
    // "Subagent · /root/Reviewer" names the agent by its path; the last part is its name.
    // One named by its task ("Review src/lib") is not a path.
    const full = normalizedToolTitle(activity.title).replace(/^(?:Subagente|Subagent)\s*[·:]\s*/i, "");
    const name = /\s/.test(full) ? full : full.split(/[\\/]/).filter(Boolean).at(-1);
    return pt ? `Subagente ${name || ""}`.trim() : `Subagent ${name || ""}`.trim();
  }
  if (category === "skill") {
    const skill = activitySkill(activity);
    return pt ? `Usou a skill ${skill}` : `Used the ${skill} skill`;
  }
  if (category === "instruction") {
    const file = activityInstructionFile(activity);
    return pt ? `Leu as instruções de ${file}` : `Read the instructions in ${file}`;
  }
  if (category === "mcp") {
    const info = mcpActivityInfo(activity, language);
    if (info) return mcpEventTitle(info, language);
  }
  if (category === "read") return pt ? "Contexto inspecionado" : "Inspected context";
  if (category === "search") return pt ? "Busca no projeto" : "Searched the project";
  if (category === "test") return pt ? "Validação executada" : "Ran a check";
  if (category === "command") return pt ? "Comando executado" : "Ran a command";
  if (isWaitingActivity(activity)) {
    if (activity.status === "running") return pt ? "Esperando um comando em segundo plano" : "Waiting for a background command";
    return pt ? "Esperou um comando em segundo plano" : "Waited for a background command";
  }
  const title = normalizedToolTitle(activity.title);
  return (rawInputSubject(title) ?? title) || (pt ? "Ferramenta utilizada" : "Used a tool");
}

export type ActivityRun = { id: string; category: ActivityCategory | "analysis"; activities: SessionActivity[] };

function readCommandFiles(activity: SessionActivity): string[] {
  const title = normalizedToolTitle(activity.title);
  const command = /^(?:cat|sed|head|tail|bat|type)\s/i.test(title)
    ? title
    : /^(?:cat|sed|head|tail|bat|type)\s/i.test(firstLine(activity.detail))
      ? firstLine(activity.detail)
      : "";
  if (!command) {
    const titledPath = /^(?:read|open file)\s*[·:]\s*(.+)$/i.exec(title)?.[1]?.trim() ?? "";
    if (titledPath && looksLikeFilePath(titledPath)) return [titledPath];
    const detail = activity.detail?.trim() ?? "";
    return /^(?:read|open file)$/i.test(title) && /^[^\r\n{}<>|]+\.[\w-]+$/.test(detail)
      ? [detail]
      : [];
  }
  const tokens = [...command.matchAll(/"([^"]+)"|'([^']+)'|([^\s;|&<>]+)/g)]
    .map((match) => match[1] ?? match[2] ?? match[3]);
  const args = tokens.slice(1);
  // sed's first argument is its script ("/start/,/end/p"), not a file, unless -e or -f gave the script already.
  if (/^sed\s/i.test(command)) {
    const scripts = args.flatMap((token, index) => (token === "-e" || token === "--expression" ? [index + 1] : []));
    if (!scripts.length && !args.includes("-f")) {
      const script = args.findIndex((token) => !token.startsWith("-"));
      if (script >= 0) scripts.push(script);
    }
    for (const index of scripts.sort((left, right) => right - left)) args.splice(index, 1);
  }
  return args.filter(looksLikeFilePath);
}

/** A word of a command that names a file, and not a pattern, a script or a stray piece of shell syntax. */
function looksLikeFilePath(token: string): boolean {
  if (token.startsWith("-") || token.startsWith("$") || /^\d+(?:,\d+)?p?$/.test(token)) return false;
  // Regular expression and glob characters belong to a pattern, never to the name of one file.
  if (/[|^*?[\]{}]/.test(token)) return false;
  // What is left must end in a real name ("a/b/c.ts", "/etc/hosts"), not in "]" or "p".
  const name = token.split(/[\\/]/).filter(Boolean).at(-1) ?? "";
  return /[\p{L}\p{N}]/u.test(name) && /(?:[\\/]|\.[a-z\d-]{1,12}$)/i.test(token);
}

export function activityRunFiles(run: ActivityRun): string[] {
  if (run.category !== "read" && run.category !== "edit") return [];
  const files = run.activities.flatMap((activity) =>
    activity.files.length ? activity.files : run.category === "read" ? readCommandFiles(activity) : [],
  );
  return [...new Set(files.filter((path) => path.length < 500 && !/[\r\n]/.test(path) && !path.includes("***")))];
}

/**
 * What one file of a run opens: for an edit, the diffs the run recorded for that file; for a read, what was read.
 * An event that touched several files only stands for one of them when its detail names that file, otherwise
 * every file would show the same diff and the same line counts.
 */
export function activityRunFileDetail(run: ActivityRun, path: string): string {
  const touching = run.activities.filter((item) => activityRunFiles({ ...run, activities: [item] }).includes(path));
  if (run.category === "edit") {
    const chunks = touching.map((item) => (item.detail ? fileDiffChunk(item.detail, path) : null)).filter((chunk): chunk is string => Boolean(chunk));
    if (chunks.length) return [...new Set(chunks)].join("\n");
    return touching.find((item) => activityRunFiles({ ...run, activities: [item] }).length === 1)?.detail ?? "";
  }
  return touching[0]?.detail ?? "";
}

export function groupConsecutiveTraceActivities(activities: SessionActivity[]): ActivityRun[] {
  const runs: ActivityRun[] = [];
  for (const activity of activities) {
    const category = activity.kind === "analysis" ? "analysis" : activityCategory(activity);
    // Each git operation is worth seeing on its own: a commit is not "2 commands".
    const groupable = !["analysis", "plan", "git"].includes(category)
      && !["permission", "question", "subagent"].includes(activity.kind)
      && activity.status !== "failed";
    const previous = runs.at(-1);
    if (groupable && previous?.category === category
      // MCP calls only group with the same tool: moving tickets and creating them are two things.
      && (category !== "mcp" || sameMcpTool(previous.activities[0], activity))
      && previous.activities.every((item) => item.status !== "failed")
      && previous.activities.every((item) => !["permission", "question", "subagent"].includes(item.kind))) {
      previous.activities.push(activity);
    } else {
      runs.push({ id: activity.id, category, activities: [activity] });
    }
  }
  return runs;
}

export function activityRunTitle(run: ActivityRun, language: Language): string {
  const count = run.activities.length;
  const files = activityRunFiles(run);
  if (run.category === "read" && files.length) {
    return language === "pt-BR"
      ? `${files.length} arquivo${files.length === 1 ? " lido" : "s lidos"}`
      : `Read ${files.length} file${files.length === 1 ? "" : "s"}`;
  }
  if (count === 1) return activityDisplayTitle(run.activities[0], language);
  const pt = language === "pt-BR";
  if (run.category === "command") return pt ? `${count} comandos executados` : `${count} commands run`;
  if (run.category === "git") return pt ? `${count} operações git` : `${count} git operations`;
  if (run.category === "test") return pt ? `${count} validações executadas` : `${count} checks run`;
  if (run.category === "edit") {
    const total = files.length || count;
    return pt ? `${total} arquivo${total === 1 ? " alterado" : "s alterados"}` : `${total} file${total === 1 ? " edited" : "s edited"}`;
  }
  if (run.category === "read") return pt ? `${count} leituras de contexto` : `${count} context reads`;
  if (run.category === "search") return pt ? `${count} buscas no projeto` : `${count} project searches`;
  if (run.category === "mcp") return mcpRunTitle(run.activities, language);
  if (run.category === "skill") return pt ? `${count} skills usadas` : `${count} skills used`;
  if (run.category === "instruction") return pt ? `${count} arquivos de instruções lidos` : `Read ${count} instruction files`;
  return pt ? `${count} ferramentas utilizadas` : `${count} tools used`;
}

function phrase(language: Language, category: ActivityCategory, count: number, fileCount: number): string {
  const pt = language === "pt-BR";
  if (category === "edit") {
    const total = fileCount || count;
    return pt ? `${total} arquivo${total === 1 ? " alterado" : "s alterados"}` : `${total} file${total === 1 ? " edited" : "s edited"}`;
  }
  if (category === "read") return pt ? "contexto lido" : "read context";
  if (category === "search") return pt ? "projeto pesquisado" : "searched the project";
  if (category === "test") return pt ? `${count} validaç${count === 1 ? "ão" : "ões"}` : `${count} check${count === 1 ? "" : "s"}`;
  if (category === "command") return pt ? `${count} comando${count === 1 ? "" : "s"}` : `${count} command${count === 1 ? "" : "s"}`;
  if (category === "git") return pt ? `${count} operaç${count === 1 ? "ão" : "ões"} git` : `${count} git operation${count === 1 ? "" : "s"}`;
  if (category === "mcp") return pt ? `${count} chamada${count === 1 ? "" : "s"} MCP` : `${count} MCP call${count === 1 ? "" : "s"}`;
  if (category === "skill") return pt ? `${count} skill${count === 1 ? "" : "s"}` : `${count} skill${count === 1 ? "" : "s"}`;
  if (category === "instruction") return pt ? "instruções lidas" : "read instructions";
  return pt ? `${count} ferramenta${count === 1 ? "" : "s"}` : `${count} tool${count === 1 ? "" : "s"}`;
}

export function activityGroupSummary(activities: SessionActivity[], language: Language): string {
  const counts = new Map<ActivityCategory, number>();
  const files = new Set<string>();
  for (const activity of activities) {
    const category = activityCategory(activity);
    if (category === "plan") continue;
    counts.set(category, (counts.get(category) ?? 0) + 1);
    if (category === "edit") activity.files.forEach((file) => files.add(file));
  }
  const order: ActivityCategory[] = ["skill", "instruction", "edit", "git", "read", "search", "test", "command", "mcp", "tool"];
  const parts = order.flatMap((category) => {
    const count = counts.get(category) ?? 0;
    return count ? [phrase(language, category, count, files.size)] : [];
  });
  if (parts.length === 0) return language === "pt-BR" ? "Atividade do agente" : "Agent activity";
  const text = parts.join(", ");
  return text.charAt(0).toUpperCase() + text.slice(1);
}

export function formatAgentDuration(durationMs: number): string {
  const totalSeconds = Math.max(0, Math.round(durationMs / 1_000));
  if (totalSeconds < 1) return "< 1s";
  const days = Math.floor(totalSeconds / 86_400);
  const hours = Math.floor((totalSeconds % 86_400) / 3_600);
  const minutes = Math.floor((totalSeconds % 3_600) / 60);
  const seconds = totalSeconds % 60;
  if (days > 0) return `${days}d ${hours}h`;
  if (hours > 0) return `${hours}h ${minutes}m`;
  if (minutes > 0) return `${minutes}m ${seconds}s`;
  return `${seconds}s`;
}
