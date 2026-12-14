// The sizes of a reply's box (ui/boxes.js). Run with `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";

const { SMALL_ROOM, sizesOn, columnOf, fitting } = await import("../ui/boxes.js");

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
