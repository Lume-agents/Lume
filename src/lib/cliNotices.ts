import type { Language } from "$lib/i18n";

/** What the agent's CLI says by itself ("You've hit your 5-hour limit"): neither the agent's answer nor Lume's own mark. */
export type CliNotice = { tone: "limit" | "error" | "info"; title: string; detail?: string };

const limit = /^you(?:['’]ve| have)\s+(?:hit|reached|exceeded)\s+(?:your|the)\s+((?:[\w-]+\s+){0,2})limit\b[\s.·∙|-]*(.*)$/i;
const windows: Record<string, [string, string]> = {
  session: ["Session limit reached", "Limite da sessão atingido"],
  weekly: ["Weekly limit reached", "Limite semanal atingido"],
  daily: ["Daily limit reached", "Limite diário atingido"],
  monthly: ["Monthly limit reached", "Limite mensal atingido"],
};

/** "resets 3:30pm (America/Sao_Paulo)" as "Volta às 15:30"; a date or anything else stays in the CLI's words. */
function resetText(rest: string, pt: boolean): string | undefined {
  const text = rest.trim();
  if (!text) return undefined;
  const clock = /^resets\s+(?:at\s+)?(\d{1,2})(?::(\d{2}))?\s*(am|pm)(?:\s*\([^)]*\))?\.?$/i.exec(text);
  if (!clock) return text;
  if (!pt) return `Resets at ${clock[1]}${clock[2] ? `:${clock[2]}` : ""}${clock[3].toLowerCase()}`;
  const hour = (Number(clock[1]) % 12) + (clock[3].toLowerCase() === "pm" ? 12 : 0);
  return `Volta ${hour === 1 ? "à" : "às"} ${hour}:${clock[2] ?? "00"}`;
}

/**
 * The notice in a message, or null for something the agent said. The CLI's messages carry no mark once they are in the
 * history, so only a short single line that is entirely one of its known sentences counts.
 */
export function cliNotice(value: string | undefined, language: Language): CliNotice | null {
  const text = (value ?? "").trim();
  if (!text || text.length > 400 || text.includes("\n")) return null;
  const pt = language === "pt-BR";
  const tr = (english: string, portuguese: string) => (pt ? portuguese : english);

  const reached = limit.exec(text);
  if (reached) {
    const name = reached[1].trim().toLowerCase();
    const hours = /^(\d+)[- ]hour$/.exec(name)?.[1];
    const known = windows[name];
    return {
      tone: "limit",
      title: hours ? tr(`${hours}-hour limit reached`, `Limite de ${hours} ${hours === "1" ? "hora" : "horas"} atingido`)
        : known ? tr(...known) : tr("Usage limit reached", "Limite de uso atingido"),
      detail: resetText(reached[2], pt),
    };
  }

  const compaction = /^Error during compaction:\s*(.+)$/i.exec(text);
  if (compaction) {
    const cause = cliNotice(compaction[1], language);
    return {
      tone: cause?.tone ?? "error",
      title: tr("Could not compact the context", "Não foi possível compactar o contexto"),
      detail: cause ? [cause.title, cause.detail].filter(Boolean).join(" · ") : compaction[1],
    };
  }
  if (/^Not enough messages to compact\.?$/i.test(text)) {
    return { tone: "info", title: tr("Nothing to compact yet", "Ainda não há o que compactar"), detail: tr("The conversation has too few messages", "A conversa tem poucas mensagens") };
  }
  if (/^Prompt is too long\b/i.test(text)) return { tone: "error", title: tr("The conversation no longer fits the context", "A conversa não cabe mais no contexto"), detail: text };
  if (/^Credit balance is too low\b/i.test(text)) return { tone: "limit", title: tr("Not enough credits", "Créditos insuficientes"), detail: text };
  if (/^(?:Failed to authenticate\b|Failed to refresh OAuth token\b|Invalid API key\b|Not logged in\b|Login expired\b|OAuth token (?:revoked|has expired)\b)/i.test(text)) {
    return { tone: "error", title: tr("The agent could not sign in", "O agente não conseguiu entrar na conta"), detail: text };
  }
  const api = /^API Error:\s*(.+)$/i.exec(text);
  return api ? { tone: "error", title: tr("API error", "Erro da API"), detail: api[1] } : null;
}
