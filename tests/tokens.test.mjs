// The recap's heat map of tokens (ui/tokens.js). Run with `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";

const { daysOf, sumOf, stepsOf, shadeOf, countText, stepTexts } = await import("../ui/tokens.js");

/** The quarter of an hour a time on this computer's clock is in. */
const at = (...when) => Math.floor(new Date(...when).getTime() / 900e3);

test("tokens go into the user's own hours, and a day starts at five", () => {
  const { days, first } = daysOf([
    [at(2026, 11, 14, 14, 0), 1, 2, 3, 4],
    [at(2026, 11, 14, 14, 45), 10, 20, 30, 40],
    [at(2026, 11, 15, 2, 30), 0, 0, 0, 7],
    [at(2026, 11, 15, 5, 0), 0, 0, 0, 9],
  ]);
  assert.deepEqual([...days.keys()], ["2026-12-14", "2026-12-15"]);
  assert.deepEqual(days.get("2026-12-14")[14], { sent: 11, written: 22, read: 33, back: 44, all: 110 });
  assert.equal(days.get("2026-12-14")[2].all, 7);
  assert.equal(days.get("2026-12-14")[15], null);
  assert.equal(days.get("2026-12-15")[5].all, 9);
  assert.deepEqual([first.day, first.hour], ["2026-12-14", 14]);
  assert.equal(sumOf(days.get("2026-12-14")).all, 117);
});

test("with nothing counted there is nothing known", () => {
  const { days, first } = daysOf([]);
  assert.deepEqual([days.size, first], [0, null]);
  assert.equal(stepsOf(days).length, 3);
  assert.equal(sumOf([null, null]).all, 0);
});

test("shades part the hours evenly, at round numbers that go up", () => {
  const hours = (list) => new Map([["d", list.map((all) => ({ all }))]]);
  assert.deepEqual(stepsOf(hours([1e6, 2.1e6, 4.8e6, 1.1e7, 4e7])), [2e6, 5e6, 1e7]);
  // All much the same, or a single one: still three steps apart.
  for (const list of [[5e6, 5e6, 5e6, 5e6], [7]]) {
    const [a, b, c] = stepsOf(hours(list));
    assert.ok(a < b && b < c, `${a} ${b} ${c}`);
  }
  const steps = [2e6, 5e6, 1e7];
  assert.deepEqual([0, 1, 2e6, 9e6, 1e7].map((n) => shadeOf(n, steps)), [0, 1, 2, 3, 4]);
});

test("numbers are said as they are read", () => {
  assert.deepEqual([0, 850, 12_000, 32_400, 6_400_000, 99_990_000, 99_999_999, 124_000_000, 5_946_882_918].map(countText), ["0", "850", "1.2 万", "3.2 万", "640 万", "9999 万", "1 亿", "1.2 亿", "59 亿"]);
  assert.deepEqual(stepTexts([2e6, 5e6, 1e7]), { texts: ["<200", "200–500", "500–1000", "1000+"], unit: "万" });
  assert.deepEqual(stepTexts([5e3, 1e4, 2e4]), { texts: ["<5000", "5000–10000", "10000–20000", "20000+"], unit: "个" });
});
