// The recap's heat map of days (ui/heat.js). Run with `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";

const { WEEKS, cellsTo, monthsTo, outlineOf, MINUTES, TOKENS, stepsOf, shadeOf, minutesText } = await import("../ui/heat.js");

test("half a year of days, a column a week, up to today", () => {
  // A Monday: the last column has only it.
  const cells = cellsTo("2026-12-14");
  assert.deepEqual(cells[0], { day: "2026-06-22", col: 0, row: 0 });
  assert.deepEqual(cells.at(-1), { day: "2026-12-14", col: WEEKS - 1, row: 0 });
  assert.equal(cells.length, 7 * (WEEKS - 1) + 1);
  assert.equal(new Set(cells.map((c) => c.day)).size, cells.length);
  // A Sunday: all of it.
  assert.equal(cellsTo("2026-12-13").length, 7 * WEEKS);
  assert.deepEqual(cellsTo("2026-12-13").at(-1), { day: "2026-12-13", col: WEEKS - 1, row: 6 });
});

test("a month's name is over the week it starts in", () => {
  const months = monthsTo("2026-12-14");
  // June has only a week and a bit on the map: July's name takes the place.
  assert.deepEqual(months[0], { first: "2026-07-01", month: 7, col: 1 });
  assert.deepEqual(months.map((m) => m.month), [7, 8, 9, 10, 11, 12]);
  assert.deepEqual(months.at(-1), { first: "2026-12-01", month: 12, col: 23 });
  // With room for it, the month the map starts in keeps its name.
  assert.deepEqual(monthsTo("2026-11-30")[0], { first: "2026-06-01", month: 6, col: 0 });
  for (const day of ["2026-01-05", "2026-03-01", "2028-02-29"]) {
    const cols = monthsTo(day).map((m) => m.col);
    assert.ok(cols.every((col, i) => !i || col - cols[i - 1] >= 2), `${day}: ${cols}`);
  }
});

test("a line goes round the days on show", () => {
  const today = "2026-12-14";
  // A day, and a week with days still to come.
  assert.deepEqual(outlineOf("2026-12-10", "2026-12-10", today), [[24, 3], [25, 3], [25, 4], [24, 4]]);
  assert.deepEqual(outlineOf("2026-12-14", "2026-12-20", today), [[25, 0], [26, 0], [26, 7], [25, 7]]);
  // November, from a Sunday to a Monday: a step down on the left, one up on the right.
  assert.deepEqual(outlineOf("2026-11-01", "2026-11-30", today), [[18, 6], [19, 6], [19, 0], [24, 0], [24, 1], [23, 1], [23, 7], [18, 7]]);
  // December goes on past the map.
  assert.deepEqual(outlineOf("2026-12-01", "2026-12-31", today), [[23, 1], [24, 1], [24, 0], [26, 0], [26, 7], [23, 7]]);
  // Partly, and all of it, from before the map.
  assert.deepEqual(outlineOf("2026-06-01", "2026-06-30", today), [[0, 0], [2, 0], [2, 2], [1, 2], [1, 7], [0, 7]]);
  assert.equal(outlineOf("2026-05-01", "2026-05-31", today), null);
});

test("shades part the days evenly, at round numbers that go up", () => {
  assert.deepEqual(stepsOf([1e6, 2.1e6, 0, 4.8e6, 1.1e7, 4e7], TOKENS), [2e6, 5e6, 1e7]);
  assert.deepEqual(stepsOf([20, 65, 130, 200, 400], MINUTES), [60, 120, 180]);
  // All much the same, a single one, none, more than any number there is: still three steps apart.
  for (const [list, round] of [[[5e6, 5e6, 5e6], TOKENS], [[7], TOKENS], [[], MINUTES], [[1440, 1440], MINUTES], [[9e15], TOKENS]]) {
    const steps = stepsOf(list, round);
    assert.ok(steps.every((s, i) => round.includes(s) && (!i || s > steps[i - 1])), `${list}: ${steps}`);
  }
  const steps = [2e6, 5e6, 1e7];
  assert.deepEqual([0, 1, 2e6, 9e6, 1e7].map((n) => shadeOf(n, steps)), [0, 1, 2, 3, 4]);
  assert.deepEqual([45, 60, 90, 480].map(minutesText), ["45 分钟", "1 小时", "1.5 小时", "8 小时"]);
});
