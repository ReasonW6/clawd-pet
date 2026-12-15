// The tokens in the recap (ui/tokens.js). Run with `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";

const { daysOf, sumOf, countText } = await import("../ui/tokens.js");

/** The quarter of an hour a time on this computer's clock is in. */
const at = (...when) => Math.floor(new Date(...when).getTime() / 900e3);

test("tokens go into the user's own days, which start at five", () => {
  const { days, first } = daysOf([
    [at(2026, 11, 14, 14, 0), 1, 2, 3, 4],
    [at(2026, 11, 14, 14, 45), 10, 20, 30, 40],
    [at(2026, 11, 15, 2, 30), 0, 0, 0, 7],
    [at(2026, 11, 15, 5, 0), 0, 0, 0, 9],
  ]);
  assert.deepEqual([...days.keys()], ["2026-12-14", "2026-12-15"]);
  assert.deepEqual(days.get("2026-12-14"), { sent: 11, written: 22, read: 33, back: 51, all: 117 });
  assert.equal(days.get("2026-12-15").all, 9);
  assert.equal(first, "2026-12-14");
  assert.equal(sumOf([days.get("2026-12-14"), undefined, days.get("2026-12-15")]).all, 126);
});

test("with nothing counted there is nothing known", () => {
  const { days, first } = daysOf([]);
  assert.deepEqual([days.size, first], [0, null]);
  assert.equal(sumOf([undefined, null]).all, 0);
});

test("numbers are said as they are read", () => {
  assert.deepEqual([0, 850, 12_000, 32_400, 6_400_000, 99_990_000, 99_999_999, 124_000_000, 5_946_882_918].map(countText), ["0", "850", "1.2 万", "3.2 万", "640 万", "9999 万", "1 亿", "1.2 亿", "59 亿"]);
});
