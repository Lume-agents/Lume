// Browser test of the goal, plan and to-do bookmarks at the side of a chat: the rail stays out of the messages' way and
// does not move, each bookmark opens its own panel, and none of them claims progress it does not know.
import assert from "node:assert/strict";
import { onPage } from "./support/page.mjs";

const fixture = `<script>
  import WorkspaceWorkBookmarks from "./src/lib/WorkspaceWorkBookmarks.svelte";
  let session = $state(window.__session());
  let width = $state(700);
  window.__set = (status, work) => { session = { ...session, status, workSummary: { ...session.workSummary, ...work } }; };
  window.__width = (value) => { width = value; };
</script>
<main class="workspace-shell dark" data-appearance="lume" style:width={width + "px"}><WorkspaceWorkBookmarks {session} language="en" /></main>
<style>main { position: relative; height: 640px; overflow: hidden; background: #0f1011; --workspace-raised: #26292c; --workspace-strong: #fff; --workspace-text: #ddd; --workspace-muted: #999; --workspace-line: #444; --workspace-subtle: #333; --workspace-accent: #4cc38a; }</style>`;

const tasks = (...states) => ({ updatedAt: Date.now(), items: states.map((status, index) => ({ label: `Task ${index + 1}`, status })) });

await onPage({
  name: "work-bookmarks", viewport: { width: 760, height: 680 }, ready: "document.querySelectorAll('.bookmark-trigger').length === 3",
  entry: `import "./src/app.css"; import Fixture from "./BookmarksFixture.svelte"; import { mount } from "svelte"; mount(Fixture, { target: document.getElementById("app") });`,
  components: { "BookmarksFixture.svelte": fixture },
  fixture: () => {
    const now = Date.now(), items = ["completed", "completed", "in_progress", "pending"].map((status, index) => ({ label: `Task ${index + 1}`, status }));
    const parts = ["Context", "Approach", "Files", "Verification"];
    window.__session = () => ({
      id: "one", status: "running",
      workSummary: {
        goal: { objective: "Make the navigation work on every screen size.", status: "active", startedAt: now - 47 * 60_000, updatedAt: now },
        plan: { items: parts.map((label) => ({ label, status: "pending" })), content: "# Responsive navigation\n\n" + parts.map((label) => `## ${label}\n\n${"A line about it.\n\n".repeat(14)}`).join(""), updatedAt: now },
        todo: { items, updatedAt: now },
      },
    });
  },
}, async ({ evaluate, wait, delay, call }) => {
  const open = (kind) => evaluate(`document.querySelector(".bookmark-trigger.kind-${kind}").click()`);
  const text = (selector) => evaluate(`document.querySelector(${JSON.stringify(selector)})?.textContent.replace(/\\s+/g, " ").trim() ?? null`);
  const box = (selector) => evaluate(`(() => { const { left, right, top, bottom, width } = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect(); return { left, right, top, bottom, width }; })()`);

  // A task under way opens the to-do by itself.
  await wait(`document.querySelector(".bookmark-trigger.kind-todo").getAttribute("aria-expanded") === "true"`);
  await delay(300);
  const rail = await box(".bookmark-rail"), page = await box("main");
  assert.ok(rail.width <= 28 && Math.abs(rail.right - page.right) < 1, `the rail fits in the margin of the messages (${JSON.stringify(rail)})`);
  assert.equal(await evaluate(`document.querySelectorAll(".task-list li:not(.sr-only)").length`), 4);
  assert.equal(await text(".panel-head"), "To-do list 2 of 4");

  await open("goal"); await delay(350);
  assert.deepEqual(await box(".bookmark-rail"), rail, "opening a bookmark moved the rail");
  assert.ok((await box(".bookmark-panel")).right < rail.left, "the panel opens beside the rail, not over it");
  assert.equal(await text(".goal-state"), "In progress");
  assert.equal(await text(".panel-head > small"), "47 min");
  assert.equal(await evaluate(`Number(getComputedStyle(document.querySelector(".goal-trail")).getPropertyValue("--way"))`), 0.625, "two tasks done and half of the third");
  assert.equal(await text(".goal-now"), "Task 3 2 of 4");

  await evaluate(`window.__set("idle", { goal: { ...window.__session().workSummary.goal, status: "complete" } })`); await delay(900);
  assert.equal(await text(".goal-state"), "Done");
  const flag = await box(".trail-flag"), mascot = await box(".trail-mascot");
  assert.ok(mascot.right <= flag.left + 8, "the mascot stops at the flag instead of covering it");
  assert.equal(await evaluate(`!!document.querySelector(".goal-now")`), false);

  await evaluate(`window.__set("idle", { goal: window.__session().workSummary.goal, todo: undefined })`); await delay(300);
  assert.equal(await evaluate(`!!document.querySelector(".goal-trail")`), false, "a goal without tasks has no progress to show");
  assert.equal(await text(".goal-state"), "Open");
  assert.equal(await evaluate(`!!document.querySelector(".panel-head > small")`), false, "no time runs while nobody works on the goal");

  await open("plan"); await delay(350);
  assert.equal(await text(".plan-title"), "Responsive navigation");
  assert.equal(await text(".panel-head"), "Plan 4 steps");
  assert.equal(await evaluate(`document.querySelectorAll(".plan-route .next, .plan-route .done").length`), 0, "a plan that does not mark its steps says none is done or next");
  await evaluate(`document.querySelectorAll(".plan-route button")[2].click()`); await delay(400);
  const part = await evaluate(`(() => { const body = document.querySelector(".panel-content"), heading = [...body.querySelectorAll("h2")].find((node) => node.textContent === "Files"); return { scrolled: body.scrollTop, away: heading.getBoundingClientRect().top - body.getBoundingClientRect().top }; })()`);
  assert.ok(part.scrolled > 100 && part.away >= 0 && part.away < 40, `a step opens the plan at its own part (${JSON.stringify(part)})`);
  await evaluate(`document.querySelector(".panel-back").click()`); await delay(100);
  assert.equal(await evaluate(`document.querySelectorAll(".plan-route li").length`), 4);

  await open("plan"); await delay(500);
  assert.equal(await evaluate(`getComputedStyle(document.querySelector(".bookmark-panel")).visibility`), "hidden");
  assert.equal(await evaluate(`document.querySelector(".bookmark-panel").childElementCount`), 0, "a closed panel keeps nothing moving");

  await evaluate(`window.__set("running", { todo: ${JSON.stringify(tasks("completed", "in_progress"))} })`);
  await wait(`document.querySelector(".bookmark-trigger.kind-todo").getAttribute("aria-expanded") === "true"`);
  await evaluate(`window.__width(390)`); await delay(350);
  const narrow = await box("main"), panel = await box(".bookmark-panel");
  assert.ok(panel.left >= narrow.left && panel.right < narrow.right - 28, `the panel fits a phone (${JSON.stringify(panel)})`);

  // Pulled out by its bookmark, as well as clicked.
  await open("todo"); await delay(400);
  const grip = await box(".bookmark-trigger.kind-plan"), x = (grip.left + grip.right) / 2, y = (grip.top + grip.bottom) / 2;
  await call("Input.dispatchMouseEvent", { type: "mousePressed", x, y, button: "left", clickCount: 1 });
  for (const away of [20, 60, 120]) await call("Input.dispatchMouseEvent", { type: "mouseMoved", x: x - away, y, button: "left" });
  await call("Input.dispatchMouseEvent", { type: "mouseReleased", x: x - 120, y, button: "left", clickCount: 1 });
  await delay(350);
  assert.equal(await evaluate(`document.querySelector(".bookmark-trigger.kind-plan").getAttribute("aria-expanded")`), "true");
});
console.log("work bookmarks: ok");
