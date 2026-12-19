// The Claude plan's windows as the pet works them out (ui/quota.js). Run with `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";

process.env.TZ = "Asia/Shanghai";
const { quotaWindow, quotaWarning, quotaLook, resetText, untilText, agoText, whenShort, QUOTA_STALE_MS } = await import("../ui/quota.js");

const MIN = 60 * 1000;
// Monday 2026-11-30 10:00 in Shanghai.
const T = Date.UTC(2026, 10, 30, 2, 0);

test("no numbers, no window", () => {
  assert.equal(quotaWindow({ desktop: null, cli: null }, "five", T), null);
});

test("the fresher number wins, and only the terminal knows the reset", () => {
  const resets = (T + 90 * MIN) / 1000;
  const quota = { desktop: { t: T - MIN, five: 40, week: 10 }, cli: { t: T - 5 * MIN, five: { pct: 30, resets }, week: null } };
  assert.deepEqual(quotaWindow(quota, "five", T), { pct: 40, at: T - MIN, resets: resets * 1000, rough: false, over: false, reset: false, src: "desktop" });
  assert.deepEqual(quotaWindow(quota, "week", T), { pct: 10, at: T - MIN, resets: null, rough: false, over: false, reset: false, src: "desktop" });
});

test("a reset that came since the numbers starts the window over", () => {
  const quota = { desktop: { t: T - 60 * MIN, five: 90 }, cli: { t: T - 50 * MIN, five: { pct: 92, resets: (T - 10 * MIN) / 1000 } } };
  assert.deepEqual(quotaWindow(quota, "five", T), { pct: 0, at: T - 10 * MIN, resets: null, rough: false, over: false, reset: true, src: "cli" });
  // Numbers from after the reset stand.
  quota.desktop.t = T - 5 * MIN;
  assert.equal(quotaWindow(quota, "five", T).pct, 90);
});

test("without the terminal, the reset is about when the desktop app's numbers have it", () => {
  const guess = T + 150 * MIN;
  const quota = { desktop: { t: T - MIN, five: 40, week: 10, five_resets: guess, week_resets: null }, cli: null };
  const five = quotaWindow(quota, "five", T);
  assert.deepEqual([five.resets, five.rough], [guess, true]);
  assert.equal(resetText(five, T), "约 2 小时 30 分后重置 · 12:30");
  assert.equal(resetText(quotaWindow(quota, "week", T), T), "重置时间暂时估不准");
  // Over by now, with nothing newer: most likely started over, its old number no longer counting.
  const over = quotaWindow(quota, "five", guess + MIN);
  assert.deepEqual([over.resets, over.over, over.pct], [null, true, 40]);
  assert.equal(resetText(over, guess + MIN), "约已重置");
  assert.equal(quotaLook({ ...over, pct: 96 }, guess + MIN), "stale");
  assert.equal(quotaWarning({ five: { ...over, pct: 96 }, week: null }, {}, false, guess + MIN).worst, null);
  // Numbers from after it stand as they are.
  const since = { ...quota, desktop: { ...quota.desktop, t: guess + MIN } };
  assert.equal(quotaWindow(since, "five", guess + 2 * MIN).over, false);
  // The terminal knows.
  quota.cli = { t: T - 5 * MIN, five: { pct: 30, resets: (T + 90 * MIN) / 1000 }, week: null };
  assert.equal(resetText(quotaWindow(quota, "five", T), T), "1 小时 30 分后重置 · 11:30");
});

test("a bar is blue, yellow from 75% as it reads, red from 90%, and grey with old numbers or none", () => {
  const look = (pct, at = T) => quotaLook({ pct, at }, T);
  assert.deepEqual([0, 74.4, 74.6, 89.4, 89.6, 100].map((p) => look(p)), ["", "", "hot", "hot", "full", "full"]);
  assert.equal(look(95, T - QUOTA_STALE_MS - MIN), "stale");
  assert.equal(quotaLook(null, T), "stale");
});

test("times read short", () => {
  assert.equal(whenShort(T + 3 * 60 * MIN, T), "13:00");
  assert.equal(whenShort(T + 3 * 24 * 60 * MIN, T), "周四 10:00");
  // Past midnight, within a day: tomorrow, not later today.
  assert.equal(whenShort(T + 15 * 60 * MIN, T), "明天 01:00");
  assert.equal(untilText(T + 15 * 60 * MIN, T), "15 小时 0 分后重置 · 明天 01:00");
  assert.equal(untilText(T + 20 * MIN, T), "20 分钟后重置");
  assert.equal(untilText(T + 150 * MIN, T), "2 小时 30 分后重置 · 12:30");
  assert.equal(untilText(T + 3 * 24 * 60 * MIN, T), "周四 10:00 重置 · 还有 3 天");
  assert.equal(agoText(T - 20 * 1000, T), "刚刚");
  assert.equal(agoText(T - 5 * 60 * MIN, T), "5 小时前");
});

const win = (pct, over = {}) => ({ pct, at: T - MIN, resets: null, reset: false, src: "desktop", ...over });

test("each level is warned about once, the more urgent first", () => {
  let r = quotaWarning({ five: win(85), week: win(96) }, {}, false, T);
  assert.equal(r.worst.key, "week");
  assert.equal(r.text, "本周额度快见底了，用掉 96%");
  assert.deepEqual(r.warned, { five: 1, week: 2 });
  r = quotaWarning({ five: win(88), week: win(97) }, r.warned, false, T);
  assert.equal(r.worst, null);
  assert.equal(r.changed, false);
});

test("quiet, nothing is marked as warned; well down again, it starts over", () => {
  let r = quotaWarning({ five: win(82), week: null }, {}, true, T);
  assert.deepEqual([r.worst, r.changed, r.warned], [null, false, {}]);
  r = quotaWarning({ five: win(82, { resets: T + 30 * MIN }), week: null }, {}, false, T);
  assert.equal(r.text, "5 小时额度用掉 82% 了\n10:30 重置");
  r = quotaWarning({ five: win(20), week: null }, r.warned, false, T);
  assert.deepEqual([r.changed, r.warned], [true, { five: 0 }]);
});

test("stale or reset numbers warn of nothing", () => {
  const r = quotaWarning({ five: win(99, { at: T - QUOTA_STALE_MS - MIN }), week: win(0, { reset: true }) }, {}, false, T);
  assert.equal(r.worst, null);
});

test("near out, the text says when the window resets", () => {
  const r = quotaWarning({ five: null, week: win(96, { resets: T + 3 * 24 * 60 * MIN }) }, {}, false, T);
  assert.equal(r.text, "本周额度快见底了，用掉 96%\n周四 10:00 重置");
});

test("a reset that is only a guess is said to be", () => {
  const r = quotaWarning({ five: win(82, { resets: T + 30 * MIN, rough: true }), week: null }, {}, false, T);
  assert.equal(r.text, "5 小时额度用掉 82% 了\n约 10:30 重置");
});

test("the warned levels passed in are left as they were", () => {
  const warned = Object.freeze({ five: 1, week: 0 });
  const r = quotaWarning({ five: win(97), week: win(20) }, warned, false, T);
  assert.deepEqual(warned, { five: 1, week: 0 });
  assert.deepEqual(r.warned, { five: 2, week: 0 });
  assert.notEqual(r.warned, warned);
});
