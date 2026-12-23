// The `npm run tauri` command: the Tauri CLI, with one difference for `dev` on Linux.
//
// `cargo run` turns into the app it built, in the same process. Pop!_OS gives anything called cargo the lowest priority
// of all, so an app started that way keeps it for good and stalls as soon as something else wants the processor. Under
// another name cargo is left alone, while the compiler it calls still gives way.
import { spawn, spawnSync } from "node:child_process";
import { copyFileSync, linkSync, mkdirSync, realpathSync, rmSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

/** Cargo under another name in the build folder, or null when there is no telling where cargo is. */
export function renamedCargo(folder) {
  const found = spawnSync("rustup", ["which", "cargo"], { encoding: "utf8" });
  const cargo = found.status === 0 ? found.stdout.trim() : "";
  if (!cargo) return null;
  const path = join(folder, "lume-dev-runner");
  try {
    mkdirSync(folder, { recursive: true });
    rmSync(path, { force: true });
    // A link of the same file when both are on one disk; the name it is started by is what counts.
    try { linkSync(cargo, path); } catch { copyFileSync(cargo, path); }
    return path;
  } catch {
    return null;
  }
}

/** The arguments for the Tauri CLI. */
export function tauriArguments(given, platform, runner) {
  const own = given.slice(0, given.includes("--") ? given.indexOf("--") : undefined);
  if (platform !== "linux" || given[0] !== "dev" || own.some((value) => /^(-r|--runner)(=|$)|^(-h|--help)$/.test(value))) return given;
  const path = runner();
  return path ? ["dev", "--runner", path, ...given.slice(1)] : given;
}

// Node resolves links in the address of a module but not in what was typed, so a linked folder has to be resolved here.
if (process.argv[1] && realpathSync(process.argv[1]) === realpathSync(fileURLToPath(import.meta.url))) {
  const root = join(dirname(fileURLToPath(import.meta.url)), "..");
  const cli = join(dirname(createRequire(import.meta.url).resolve("@tauri-apps/cli/package.json")), "tauri.js");
  const child = spawn(process.execPath, [cli, ...tauriArguments(process.argv.slice(2), process.platform, () => renamedCargo(join(root, "src-tauri", "target")))], { stdio: "inherit" });
  // Ctrl+C reaches the CLI by itself, since both are in the terminal's group; this one only waits for it to finish.
  process.on("SIGINT", () => undefined);
  for (const signal of ["SIGTERM", "SIGHUP"]) process.on(signal, () => child.kill(signal));
  child.on("exit", (code, signal) => process.exit(signal ? 1 : code ?? 0));
}
