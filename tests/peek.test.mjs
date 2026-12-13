// Where the card over the chat goes (ui/peek.js), by what it is about. Run with `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";

const { cardSpot, within } = await import("../ui/peek.js");

const NONE = { left: 0, top: 0, right: 0, bottom: 0 };
const rect = (left, top, width, height) => ({ left, top, width, height, right: left + width, bottom: top + height });
const ALL = { top: -Infinity, bottom: Infinity };
const spot = (at, more = {}) => cardSpot({ at, seen: ALL, off: NONE, w: 200, h: 100, width: 800, height: 600, ...more });

test("the card goes over what it is about where there is room, under it where there isn't", () => {
  const over = spot(rect(300, 300, 40, 16));
  assert.equal(over.above, true);
  assert.equal(over.edge, 300);
  const under = spot(rect(300, 40, 40, 16));
  assert.equal(under.above, false);
  assert.equal(under.edge, 56);
});

test("the card stays on the screen, top and bottom, left and right", () => {
  // Near the top with little room either way: over it, but not past the top.
  const high = spot(rect(300, 60, 40, 500), { height: 600 });
  assert.equal(high.above, true);
  assert.equal(high.edge, 106);
  // Under something tall that runs off the bottom: kept up from the bottom.
  const low = spot(rect(300, 10, 40, 570));
  assert.equal(low.above, false);
  assert.equal(low.edge, 494);
  // Part of the window off the screen counts as gone.
  const off = spot(rect(300, 10, 40, 470), { off: { ...NONE, bottom: 100 } });
  assert.equal(off.edge, 394);
  // Sideways: by the window's edges, its point still at the thing.
  const left = spot(rect(0, 300, 20, 16));
  assert.equal(left.x, 6);
  assert.equal(left.arrow, 16);
  const right = spot(rect(780, 300, 20, 16));
  assert.equal(right.x, 594);
  assert.equal(right.arrow, 184);
});

test("scrolled out of what it is in, or off the screen, there is nothing to point at", () => {
  const seen = within([rect(0, 100, 800, 300), rect(0, 0, 800, 600)]);
  assert.deepEqual(seen, { top: 100, bottom: 400 });
  assert.equal(spot(rect(300, 80, 40, 16), { seen }), null);
  assert.equal(spot(rect(300, 400, 40, 16), { seen }), null);
  assert.notEqual(spot(rect(300, 90, 40, 16), { seen }), null);
  assert.equal(spot(rect(300, 520, 40, 16), { off: { ...NONE, bottom: 100 } }), null);
  assert.deepEqual(within([]), ALL);
});
