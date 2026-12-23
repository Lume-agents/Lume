// Opens a page made of the app's real components in Chromium, for the tests that need to see them.
import assert from "node:assert/strict";
import { build, transform } from "esbuild";
import { compile, compileModule } from "svelte/compiler";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { spawn } from "node:child_process";
import { dirname, extname, join, sep } from "node:path";
import { tmpdir } from "node:os";
import { fileURLToPath } from "node:url";
import { once } from "node:events";
import { executable, browserArguments } from "./browser.mjs";

const root = dirname(dirname(dirname(fileURLToPath(import.meta.url))));
const types = { ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".png": "image/png", ".woff": "font/woff", ".woff2": "font/woff2" };

/**
 * Bundles `entry`, a module's source as if in the repository's root, and runs `test` on the page once `ready` is true
 * there. `fixture` runs in the page before anything else; `components` replaces components, by path from the root.
 * The page and its screenshots are thrown away when the test passes, unless LUME_KEEP_SCREENSHOTS=1.
 */
export async function onPage({ name, entry, fixture, ready, viewport, components = {}, define = {} }, test) {
  const output = mkdtempSync(join(tmpdir(), `lume-${name}-ui-`));
  const replaced = new Map(Object.entries(components).map(([path, source]) => [join(root, path), source]));
  await build({
    stdin: { contents: entry, resolveDir: root },
    external: ["/fonts/*"], define,
    outfile: join(output, "app.js"), bundle: true, format: "esm", platform: "browser", conditions: ["browser", "svelte"],
    loader: { ".woff2": "file", ".woff": "file", ".png": "file", ".svg": "file" },
    plugins: [{
      name: "svelte-browser-fixture",
      setup(builder) {
        builder.onResolve({ filter: /^\$lib\// }, ({ path }) => {
          // A lower-case name is a module with runes ("mascotChoice.svelte" is mascotChoice.svelte.ts), not a component.
          const module = !extname(path) || /\/[a-z][^/]*\.svelte$/.test(path);
          return { path: join(root, "src/lib", path.slice(5) + (module ? ".ts" : "")) };
        });
        builder.onResolve({ filter: /^\.\/[a-z][^/]*\.svelte$/ }, ({ path, resolveDir }) => ({ path: join(resolveDir, `${path}.ts`) }));
        // One that only exists here has no file for the bundler to find.
        builder.onResolve({ filter: /\.svelte$/ }, ({ path, resolveDir }) => (replaced.has(join(resolveDir, path)) ? { path: join(resolveDir, path) } : undefined));
        builder.onLoad({ filter: /\.svelte$/ }, ({ path }) => ({
          contents: compile(replaced.get(path) ?? readFileSync(path, "utf8"), { filename: path, css: "injected" }).js.code, loader: "js", resolveDir: dirname(path),
        }));
        builder.onLoad({ filter: /\.svelte\.ts$/ }, async ({ path }) => {
          const { code } = await transform(readFileSync(path, "utf8"), { loader: "ts", target: "esnext", tsconfigRaw: { compilerOptions: { useDefineForClassFields: true, verbatimModuleSyntax: false } } });
          return { contents: compileModule(code, { filename: path }).js.code, loader: "js", resolveDir: dirname(path) };
        });
      },
    }],
  });

  const page = '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><link rel="stylesheet" href="/app.css"><body><div id="app"></div><script type="module" src="/app.js"></script>';
  const server = createServer((request, response) => {
    const path = new URL(request.url, "http://localhost").pathname;
    const file = [output, join(root, "static")].map((folder) => ({ folder, path: join(folder, path) })).find(({ folder, path: found }) => found.startsWith(folder + sep) && extname(found) && existsSync(found));
    response.writeHead(200, { "content-type": file ? types[extname(file.path)] ?? "application/octet-stream" : "text/html" });
    response.end(file ? readFileSync(file.path) : page);
  }).listen(0, "127.0.0.1");
  await once(server, "listening");
  const args = browserArguments();
  const browser = spawn(executable, args, { stdio: ["ignore", "ignore", "pipe"] });
  let socket;
  let passed = false;
  try {
    const endpoint = await new Promise((resolve, reject) => {
      let log = "";
      const timer = setTimeout(() => reject(new Error("Chromium startup timeout: " + log.slice(-1000))), 15000);
      browser.stderr.on("data", (chunk) => { log += chunk; const match = log.match(/DevTools listening on (ws:\/\/\S+)/); if (match) { clearTimeout(timer); resolve(match[1]); } });
      browser.once("exit", (code) => { clearTimeout(timer); reject(new Error("Chromium exited: " + code)); });
    });
    socket = new WebSocket(endpoint);
    await once(socket, "open");
    const pending = new Map();
    let sequence = 0;
    const failures = [];
    socket.addEventListener("message", ({ data }) => {
      const message = JSON.parse(data);
      if (message.id) { const callback = pending.get(message.id); pending.delete(message.id); message.error ? callback.reject(new Error(message.error.message)) : callback.resolve(message.result); }
      if (message.method === "Runtime.exceptionThrown") failures.push(message.params.exceptionDetails.exception?.description || message.params.exceptionDetails.text);
    });
    const send = (method, params = {}, sessionId) => new Promise((resolve, reject) => { const id = ++sequence; pending.set(id, { resolve, reject }); socket.send(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) })); });
    const { targetId } = await send("Target.createTarget", { url: "about:blank" });
    const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
    const call = (method, params) => send(method, params, sessionId);
    await call("Runtime.enable");
    await call("Page.enable");
    await call("Emulation.setDeviceMetricsOverride", { deviceScaleFactor: 1, mobile: false, ...viewport });
    // Some machines come with animations turned off, such as the Windows ones of the CI.
    await call("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "no-preference" }] });
    if (fixture) await call("Page.addScriptToEvaluateOnNewDocument", { source: "(" + fixture.toString() + ")()" });
    const evaluate = async (expression) => {
      const result = await call("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
      if (result.exceptionDetails) throw new Error(result.exceptionDetails.exception?.description || result.exceptionDetails.text);
      return result.result.value;
    };
    const delay = (time = 50) => new Promise((resolve) => setTimeout(resolve, time));
    async function screenshot(name) {
      await delay(300);
      const { data } = await call("Page.captureScreenshot", { format: "png" });
      writeFileSync(join(output, name + ".png"), Buffer.from(data, "base64"));
    }
    async function wait(expression, time = 8000) {
      const deadline = Date.now() + time;
      while (Date.now() < deadline) { if (await evaluate(expression)) return; await delay(); }
      await screenshot("failure");
      throw new Error("Timed out: " + expression + "\n" + failures.join("\n") + "\nScreenshots: " + output);
    }

    await call("Page.navigate", { url: "http://127.0.0.1:" + server.address().port });
    await wait(ready);
    await test({ call, evaluate, wait, delay, screenshot });
    assert.deepEqual(failures, []);
    passed = true;
  } finally {
    socket?.close();
    if (browser.exitCode === null) { browser.kill(); await once(browser, "exit"); }
    server.close();
    if (passed && process.env.LUME_KEEP_SCREENSHOTS) console.log("Screenshots: " + output);
    else if (passed) rmSync(output, { recursive: true, force: true });
    // What Chromium started can still write here for a moment after it is gone. A leftover folder is no failed test.
    const profile = args.find((value) => value.startsWith("--user-data-dir=")).slice(16);
    for (let attempt = 0; attempt < 20; attempt += 1) {
      try { rmSync(profile, { recursive: true, force: true }); break; } catch { await new Promise((resolve) => setTimeout(resolve, 150)); }
    }
  }
}
