import assert from "node:assert/strict";
import { cliNotice } from "../src/lib/cliNotices.ts";
import { isUsageLimitActivity } from "../src/lib/agentNotices.ts";

const reached = "You've hit your 5-hour limit · resets 3:30pm (America/Sao_Paulo)";
assert.deepEqual(cliNotice(reached, "pt-BR"), { tone: "limit", title: "Limite de 5 horas atingido", detail: "Volta às 15:30" });
assert.deepEqual(cliNotice(reached, "en"), { tone: "limit", title: "5-hour limit reached", detail: "Resets at 3:30pm" });
assert.equal(cliNotice("You've hit your 5-hour limit · resets 12am (America/Sao_Paulo)", "pt-BR").detail, "Volta às 0:00");
assert.equal(cliNotice("You've hit your 5-hour limit · resets 1pm", "pt-BR").detail, "Volta às 13:00");
assert.deepEqual(cliNotice("You’ve hit your weekly limit · resets Dec 26, 3pm", "pt-BR"), { tone: "limit", title: "Limite semanal atingido", detail: "resets Dec 26, 3pm" });
assert.equal(cliNotice("You've hit your limit", "en").title, "Usage limit reached");
assert.deepEqual(cliNotice(`Error during compaction: ${reached}`, "pt-BR"), { tone: "limit", title: "Não foi possível compactar o contexto", detail: "Limite de 5 horas atingido · Volta às 15:30" });
assert.deepEqual(cliNotice("Error during compaction: socket closed", "en"), { tone: "error", title: "Could not compact the context", detail: "socket closed" });
assert.equal(cliNotice("Not enough messages to compact.", "pt-BR").tone, "info");
assert.equal(cliNotice("API Error: The response stopped arriving. The response above may be incomplete.", "en").title, "API error");
assert.equal(cliNotice("Failed to authenticate: OAuth token revoked. Please log in again or contact your administrator.", "en").tone, "error");

// What the agent says about them is still its answer.
for (const answer of ["The CLI says \"You've hit your 5-hour limit\".", `${reached}\n\nThat is why it stopped.`, "I fixed the API Error: it was the token.", "Pronto.", "", undefined]) {
  assert.equal(cliNotice(answer, "en"), null, answer);
}
assert.ok(isUsageLimitActivity({ id: "a", kind: "message", title: "Claude", detail: reached, status: "completed", createdAt: 1, files: [] }), "the 5-hour limit reaches the usage banner");
console.log("CLI notices: ok");
