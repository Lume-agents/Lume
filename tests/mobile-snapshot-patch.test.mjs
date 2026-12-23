// The phone's side of the stream updates, against the same cases the desktop computes them for (mobile_updates.rs).
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { applySnapshotPatch } from "../mobile/src/snapshotPatch.ts";

const { cases } = JSON.parse(readFileSync(new URL("./fixtures/mobile-patches.json", import.meta.url), "utf8"));
for (const { name, base, patch, next } of cases) {
  const before = structuredClone(base);
  assert.deepEqual(applySnapshotPatch(base, patch), next, name);
  assert.deepEqual(base, before, `${name}: the earlier snapshot is not changed`);
}

// What did not change keeps its identity, so its chat is not drawn again.
const [{ base, patch }] = cases;
const applied = applySnapshotPatch(base, patch);
assert.equal(applied.sessions[1], base.sessions[1]);
assert.equal(applied.sessions[0].results, base.sessions[0].results);
assert.equal(applied.sessions[0].activities[1], base.sessions[0].activities[2]);

// A phone that lacks part of the base asks for the whole snapshot instead of showing a hole.
assert.equal(applySnapshotPatch({ ...base, sessions: [base.sessions[0]] }, patch), null);
const shorter = { ...base, sessions: [{ ...base.sessions[0], activities: [] }, base.sessions[1]] };
assert.equal(applySnapshotPatch(shorter, patch), null);
console.log("Mobile snapshot patches: ok");
