import test from "node:test";
import assert from "node:assert/strict";
import {
  AUTOMATION_PRESETS,
  automationDiffers,
  createScheduledTaskDraft,
  describeSchedule,
  formatAgo,
  formatNextRun,
  fromDateTimeLocalValue,
  intervalLabel,
  nameFromPrompt,
  toDateTimeLocalValue,
  toggledWeekdays,
  upcomingRuns,
  withEdits,
} from "../src/lib/scheduledTasks.ts";

test("describeSchedule formats interval, daily, weekly and once schedules in PT-BR and EN", () => {
  const interval = createScheduledTaskDraft({ language: "pt-BR" });
  interval.scheduleKind = "interval";
  interval.intervalMinutes = 120;
  assert.equal(describeSchedule(interval, "pt-BR"), "A cada 2 horas");
  assert.equal(describeSchedule(interval, "en"), "Every 2 hours");

  const daily = createScheduledTaskDraft({ language: "pt-BR" });
  daily.scheduleKind = "daily";
  daily.timeOfDay = "08:30";
  assert.equal(describeSchedule(daily, "pt-BR"), "Todo dia às 08:30");
  assert.equal(describeSchedule(daily, "en"), "Daily at 08:30");

  const weekly = createScheduledTaskDraft({ language: "pt-BR" });
  weekly.scheduleKind = "weekly";
  weekly.weekdays = [1, 2, 3, 4, 5];
  weekly.timeOfDay = "09:00";
  assert.equal(describeSchedule(weekly, "pt-BR"), "Seg–Sex às 09:00");
  assert.equal(describeSchedule(weekly, "en"), "Mon–Fri at 09:00");

  weekly.weekdays = [1, 3];
  assert.equal(describeSchedule(weekly, "pt-BR"), "Seg, Qua às 09:00");
});

test("formatNextRun produces concise relative countdowns", () => {
  const now = 1_700_000_000_000;
  assert.equal(formatNextRun(null, now, "pt-BR"), "Pausada");
  assert.equal(formatNextRun(now - 5_000, now, "pt-BR"), "Agora");
  assert.equal(formatNextRun(now + 15 * 60_000, now, "pt-BR"), "em 15 min");
  assert.equal(formatNextRun(now + 2 * 3_600_000, now, "pt-BR"), "em 2h");
  assert.equal(formatNextRun(now + 3 * 86_400_000, now, "en"), "in 3 days");
});

test("presets produce valid drafts and datetime-local round-trips cleanly", () => {
  for (const preset of AUTOMATION_PRESETS) {
    const draft = createScheduledTaskDraft({
      preset,
      language: "pt-BR",
      workingDirectory: "/work/lume",
    });
    assert.ok(draft.name.length > 0);
    assert.ok(draft.prompt.length > 0);
    assert.equal(draft.notifyMobile, true);
    assert.equal(draft.workingDirectory, "/work/lume");
  }

  const ts = new Date(2026, 11, 20, 14, 45, 0, 0).getTime();
  const formatted = toDateTimeLocalValue(ts);
  assert.equal(formatted, "2026-12-20T14:45");
  assert.equal(fromDateTimeLocalValue(formatted), ts);
});

test("upcomingRuns lists the runs inside a window in local time", () => {
  const monday = new Date(2026, 11, 14, 8, 0, 0, 0).getTime();
  const day = 86_400_000;
  const weekly = createScheduledTaskDraft();
  weekly.scheduleKind = "weekly";
  weekly.timeOfDay = "09:30";
  weekly.weekdays = [1, 3];
  assert.deepEqual(
    upcomingRuns(weekly, monday, monday + 3 * day).map((at) => new Date(at).getDay()),
    [1, 3],
  );
  assert.deepEqual(upcomingRuns({ ...weekly, enabled: false }, monday, monday + 3 * day), []);

  const interval = createScheduledTaskDraft();
  interval.scheduleKind = "interval";
  interval.intervalMinutes = 120;
  interval.nextRunAt = monday - 30 * 60_000;
  const steps = upcomingRuns(interval, monday, monday + 6 * 3_600_000);
  assert.equal(steps.length, 3);
  assert.equal(steps[0], monday + 90 * 60_000);

  const once = createScheduledTaskDraft();
  once.scheduleKind = "once";
  once.runAt = monday + 3_600_000;
  assert.deepEqual(upcomingRuns(once, monday, monday + day), [monday + 3_600_000]);
  assert.deepEqual(upcomingRuns(once, monday + 2 * 3_600_000, monday + day), []);
});

test("formatAgo gives short past labels", () => {
  const now = 1_700_000_000_000;
  assert.equal(formatAgo(null, now, "pt-BR"), "nunca");
  assert.equal(formatAgo(now - 20_000, now, "en"), "just now");
  assert.equal(formatAgo(now - 5 * 60_000, now, "pt-BR"), "há 5 min");
  assert.equal(formatAgo(now - 3 * 3_600_000, now, "en"), "3h ago");
  assert.equal(formatAgo(now - 2 * 86_400_000, now, "pt-BR"), "há 2 dias");
});

test("every template has an icon", () => {
  for (const preset of AUTOMATION_PRESETS) assert.ok(preset.icon);
});

test("an edited automation keeps what the computer changed meanwhile", () => {
  const opened = { ...createScheduledTaskDraft({ language: "pt-BR", workingDirectory: "/work/lume" }), id: "a", name: "Testes" };
  const ran = { ...opened, enabled: false, lastRunAt: 5, updatedAt: 5 };
  assert.equal(automationDiffers(opened, ran), false, "a run or a pause is not an edit");
  const draft = { ...opened, prompt: "Outro pedido", weekdays: [1] };
  assert.equal(automationDiffers(draft, opened), true);
  assert.deepEqual(withEdits(ran, draft), { ...ran, prompt: "Outro pedido", weekdays: [1] });
});

test("the editor's helpers name automations, label intervals and keep one weekday on", () => {
  assert.equal(nameFromPrompt("  Rode os testes  "), "Rode os testes");
  assert.equal(nameFromPrompt("Rode os testes e conserte o que falhar"), "Rode os testes e conserte o…");
  assert.deepEqual([intervalLabel(30, "pt-BR"), intervalLabel(60, "pt-BR"), intervalLabel(120, "en")], ["30 min", "1 hora", "2 hours"]);
  assert.deepEqual(toggledWeekdays([5, 1], 3), [1, 3, 5]);
  assert.deepEqual(toggledWeekdays([1, 3], 3), [1]);
  assert.deepEqual(toggledWeekdays([1], 1), [1]);
});
