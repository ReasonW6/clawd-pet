// The pet's sleep windows: which one a time is in, naps and nights, overlaps (ui/sleep.js).
// Run with `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";

const { NAP_MAX_MINUTES, windowMinutes, windowName, windowAt, overlap, overlapText } = await import("../ui/sleep.js");

const at = (hm) => {
  const [h, m] = hm.split(":").map(Number);
  return h * 60 + m;
};

test("a window runs from its start up to its end, past midnight if need be", () => {
  const windows = [
    { start: "23:30", end: "07:30" },
    { start: "13:00", end: "14:00" },
  ];
  assert.deepEqual(windowAt(windows, at("23:30")), { key: "23:30-07:30", start: "23:30", minutes: 480 });
  assert.equal(windowAt(windows, at("03:00"))?.key, "23:30-07:30");
  assert.equal(windowAt(windows, at("07:30")), null);
  assert.equal(windowAt(windows, at("13:59"))?.minutes, 60);
  assert.equal(windowAt(windows, at("12:00")), null);
  assert.equal(windowAt([], at("12:00")), null);
});

test("where windows overlap, the first one listed counts", () => {
  const windows = [
    { start: "12:00", end: "15:00" },
    { start: "13:00", end: "14:00" },
  ];
  assert.equal(windowAt(windows, at("13:30")).key, "12:00-15:00");
  assert.ok(overlap(windows[0], windows[1]));
  assert.ok(overlap({ start: "23:00", end: "01:00" }, { start: "00:30", end: "02:00" }));
  assert.ok(!overlap({ start: "23:00", end: "01:00" }, { start: "01:00", end: "02:00" }));
  assert.ok(!overlap({ start: "12:00", end: "13:00" }, { start: "13:00", end: "14:00" }));
});

test("up to three hours is a nap, longer the night", () => {
  assert.equal(NAP_MAX_MINUTES, 180);
  assert.equal(windowMinutes({ start: "22:00", end: "01:00" }), 180);
  assert.equal(windowName({ start: "22:00", end: "01:00" }), "午睡");
  assert.equal(windowName({ start: "22:00", end: "01:01" }), "夜里");
  assert.equal(windowName({ start: "13:00", end: "14:00" }), "午睡");
});

test("the settings page says of the first window never on, or else the first two that overlap", () => {
  const w = (start, end) => ({ start, end });
  assert.equal(overlapText([]), "");
  assert.equal(overlapText([w("23:30", "07:30"), w("12:30", "13:30")]), "");
  assert.equal(overlapText([w("23:30", "07:30"), w("06:00", "08:00")]), "第 1 段和第 2 段时间重叠了，重叠的那会儿按第 1 段算");
  assert.equal(overlapText([w("12:30", "13:30"), w("23:30", "07:30"), w("07:00", "09:00")]), "第 2 段和第 3 段时间重叠了，重叠的那会儿按第 2 段算");
  // One that is never on is said before any overlap.
  assert.equal(overlapText([w("23:30", "07:30"), w("06:00", "08:00"), w("12:00", "12:00")]), "第 3 段开始和结束是同一个时间，这段不会生效");
});
