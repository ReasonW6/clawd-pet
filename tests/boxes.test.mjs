// The sizes of a reply's box (ui/boxes.js). Run with `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";

const { SMALL_ROOM, sizesOn, columnOf, fitting, growsIn } = await import("../ui/boxes.js");

const SCREENS = [
  [1366, 728],
  [1280, 680],
  [1920, 1040],
  [2560, 1388],
  [3840, 2100],
];

test("each size is bigger than the one before, the large one a quarter of the screen at most", () => {
  for (const [w, h] of SCREENS) {
    const [small, medium, large] = sizesOn(w, h);
    assert.ok(small.words < medium.words && medium.words < large.words, `${w}x${h}`);
    assert.ok(SMALL_ROOM <= medium.high && medium.high <= large.high, `${w}x${h}`);
    assert.ok(large.words * large.high <= (w * h) / 4 + w, `${w}x${h}`);
    assert.ok(large.words * large.high >= (w * h) / 8, `${w}x${h}: not much of a large one`);
    assert.ok(columnOf(large) + 16 < w);
  }
});

test("a box waits a little before it gets the next size, longer when it just got this one", () => {
  // Too full just now, long after it got its size; then still so a moment later, and then.
  assert.equal(growsIn(10_000, 1_000, 10_000), 600);
  assert.equal(growsIn(10_400, 1_000, 10_000), 200);
  assert.equal(growsIn(10_700, 1_000, 10_000), 0);
  // It got its size a moment ago: that counts, however full it is.
  assert.equal(growsIn(10_700, 10_000, 10_000), 1_300);
  assert.equal(growsIn(12_000, 10_000, 10_000), 0);
});

test("lines don't get too long to read on a wide screen", () => {
  assert.equal(sizesOn(5120, 1400)[2].words, 800);
});

test("what is in a box gets the smallest size it fits in, or the largest", () => {
  const sizes = sizesOn(1920, 1040);
  // So much text: the wider, the less high.
  const tall = (area) => (i) => area / sizes[i].words;
  const room = (i) => [300, 450, 600][i];
  assert.equal(fitting(sizes, tall(240 * 300), room), 0);
  assert.equal(fitting(sizes, tall(240 * 301), room), 1);
  assert.equal(fitting(sizes, tall(sizes[1].words * 451), room), 2);
  assert.equal(fitting(sizes, tall(1e7), room), 2);
});
