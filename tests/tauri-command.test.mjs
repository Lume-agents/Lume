import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, symlinkSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { tauriArguments } from "../scripts/tauri.mjs";

const root = new URL("../", import.meta.url);
const runner = () => "/build/lume-dev-runner";

test("only `tauri dev` on Linux runs cargo under another name", () => {
  assert.deepEqual(tauriArguments(["dev"], "linux", runner), ["dev", "--runner", "/build/lume-dev-runner"]);
  assert.deepEqual(tauriArguments(["dev", "--no-watch", "--", "--release"], "linux", runner), ["dev", "--runner", "/build/lume-dev-runner", "--no-watch", "--", "--release"]);
  for (const given of [["build", "--target", "x"], ["android", "dev"], ["--version"], [], ["dev", "--runner", "cross"], ["dev", "-r", "cross"], ["dev", "--help"]]) {
    assert.deepEqual(tauriArguments(given, "linux", runner), given);
  }
  for (const platform of ["win32", "darwin"]) assert.deepEqual(tauriArguments(["dev"], platform, runner), ["dev"]);
  // Without rustup there is no other name to give, and cargo runs as always.
  assert.deepEqual(tauriArguments(["dev"], "linux", () => null), ["dev"]);
});

test("npm run tauri still is the Tauri CLI", () => {
  assert.equal(JSON.parse(readFileSync(new URL("package.json", root), "utf8")).scripts.tauri, "node scripts/tauri.mjs");
  const version = spawnSync(process.execPath, ["scripts/tauri.mjs", "--version"], { cwd: root, encoding: "utf8" });
  assert.equal(version.status, 0, version.stderr);
  assert.match(version.stdout, /^tauri-cli \d/);
  assert.notEqual(spawnSync(process.execPath, ["scripts/tauri.mjs", "no-such-command"], { cwd: root, encoding: "utf8" }).status, 0);
});

test("it also starts from a folder that is a link to the project", () => {
  const folder = mkdtempSync(join(tmpdir(), "lume-tauri-command-"));
  try {
    const linked = join(folder, "linked");
    symlinkSync(fileURLToPath(root), linked, "junction");
    const version = spawnSync(process.execPath, [join(linked, "scripts/tauri.mjs"), "--version"], { cwd: linked, encoding: "utf8" });
    assert.match(version.stdout, /^tauri-cli \d/, version.stderr);
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
});
