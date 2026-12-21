import assert from "node:assert/strict";
import { test } from "node:test";
import { WorkspaceStartup } from "../src/lib/workspaceStartup.ts";

function deferred() {
  let resolve;
  let reject;
  const promise = new Promise((done, fail) => { resolve = done; reject = fail; });
  return { promise, resolve, reject };
}

function fixture() {
  const startup = new WorkspaceStartup();
  const calls = [];
  return {
    startup, calls,
    options: {
      ready: async () => { calls.push("ready"); },
      failed: async (reason) => { calls.push(["failed", reason]); },
      onLoaded: () => { calls.push("loaded"); },
      onError: (reason) => { calls.push(["error", reason]); },
      timeoutMessage: "Startup timed out",
      timeoutMs: 500,
    },
  };
}

test("successful startup waits for initialization before acknowledging readiness", async () => {
  const { startup, calls, options } = fixture();
  const loading = deferred();
  const run = startup.run(() => loading.promise, options);
  assert.deepEqual(calls, []);
  loading.resolve();
  await run;
  assert.deepEqual(calls, ["loaded", "ready"]);
  startup.dispose();
});

for (const stage of ["preferences", "listener", "snapshot"]) {
  test(`${stage} failure clears loading and reports the original error`, async () => {
    const { startup, calls, options } = fixture();
    let stopped = 0;
    await startup.run(async () => {
      await startup.subscribe(async () => () => { stopped++; });
      throw new Error(`${stage} unavailable`);
    }, options);
    assert.deepEqual(calls, ["loaded", ["error", `${stage} unavailable`], ["failed", `${stage} unavailable`]]);
    assert.equal(stopped, 1);
    assert.equal(startup.active, false);
    startup.dispose();
    assert.equal(stopped, 1);
  });
}

test("a rejected native acknowledgement is recoverable", async () => {
  const { startup, calls, options } = fixture();
  options.ready = async () => { throw new Error("Native acknowledgement failed"); };
  await startup.run(async () => {}, options);
  assert.deepEqual(calls.at(-1), ["failed", "Native acknowledgement failed"]);
  assert.equal(startup.active, false);
});

test("failed recovery IPC does not leave an unhandled rejection", async () => {
  const { startup, calls, options } = fixture();
  options.failed = async () => { throw new Error("IPC offline"); };
  await startup.run(async () => { throw new Error("Load failed"); }, options);
  assert.deepEqual(calls, ["loaded", ["error", "Load failed"]]);
});

test("startup timeout cannot later acknowledge a stale window", async () => {
  const { startup, calls, options } = fixture();
  const loading = deferred();
  await startup.run(() => loading.promise, { ...options, timeoutMs: 5 });
  assert.deepEqual(calls.at(-1), ["failed", "Startup timed out"]);
  loading.resolve();
  await Promise.resolve();
  assert.ok(!calls.includes("ready"));
});

test("closing during initialization cancels without reporting a spurious error", async () => {
  const { startup, calls, options } = fixture();
  const loading = deferred();
  const run = startup.run(() => loading.promise, options);
  startup.dispose();
  await run;
  loading.resolve();
  await Promise.resolve();
  assert.deepEqual(calls, []);
});

test("a listener registered after disposal is immediately removed", async () => {
  const { startup, options } = fixture();
  const registration = deferred();
  let stopped = 0;
  const run = startup.run(() => startup.subscribe(() => registration.promise), options);
  startup.dispose();
  await run;
  registration.resolve(() => { stopped++; });
  await Promise.resolve();
  await Promise.resolve();
  assert.equal(stopped, 1);
});

test("active subscriptions remain until successful workspace disposal", async () => {
  const { startup, options } = fixture();
  let stopped = 0;
  await startup.run(() => startup.subscribe(async () => () => { stopped++; }), options);
  assert.equal(stopped, 0);
  startup.dispose();
  assert.equal(stopped, 1);
});

