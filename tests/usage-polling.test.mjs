import assert from "node:assert/strict";
import { usagePollInterval } from "../src/lib/usagePolling.ts";

// A running task is read on a timer; an idle or finished one is not, and Codex announces its own changes.
assert.equal(usagePollInterval("claude_code", "running"), 15_000);
assert.equal(usagePollInterval("antigravity", "running"), 30_000);
for (const status of ["waiting_for_input", "completed", "failed", "permission_required", "idle"]) {
  assert.equal(usagePollInterval("claude_code", status), null, status);
}
for (const agent of ["codex", "opencode", "grok", "omp", "gemini", "deepseek"]) {
  assert.equal(usagePollInterval(agent, "running"), null, agent);
}

console.log("Usage polling passed.");
