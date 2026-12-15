// The fire in the reasoning slider on the settings page.
import assert from "node:assert/strict";
import test from "node:test";
import { Blaze, HEAT, colorsAt, css, shadeOf } from "../ui/blaze.js";
import { ORDER } from "../ui/levels.js";

/** A canvas that takes what is drawn on it and keeps the last picture put in it. */
function canvas() {
  const c = { width: 0, height: 0, style: {} };
  const ctx = {
    canvas: c,
    clearRect() {},
    fillRect(...at) {
      assert.ok(at.every(Number.isFinite), `fillRect(${at})`);
    },
    createImageData: (w, h) => ({ width: w, height: h, data: new Uint8ClampedArray(w * h * 4) }),
    putImageData: (image) => (c.image = image),
  };
  c.getContext = () => ctx;
  return c;
}

function lit(level) {
  const track = canvas();
  const fire = new Blaze(track, canvas());
  fire.size(240, 16);
  [fire.heatTo, fire.litTo] = [HEAT[level], 1];
  return { fire, track };
}

test("every level has its heat, each hotter than the one before", () => {
  const heats = ORDER.map((name) => HEAT[name]);
  assert.deepEqual(heats, [...heats].sort((a, b) => a - b));
  assert.equal(new Set(heats).size, ORDER.length);
  assert.deepEqual([heats[0], heats.at(-1)], [0, 1]);
});

test("the colors run from the deepest to white at any heat", () => {
  const bright = ([r, g, b]) => r * 0.3 + g * 0.59 + b * 0.11;
  for (let heat = 0; heat <= 1; heat += 0.05) {
    const colors = colorsAt(heat);
    const shades = [0, 0.5, 1, 1.5, 2].map((s) => bright(shadeOf(colors, s)));
    assert.deepEqual(shades, [...shades].sort((a, b) => a - b), `${heat}`);
    assert.match(css(colors[0]), /^rgb\(\d+, \d+, \d+\)$/);
  }
  assert.deepEqual(shadeOf(colorsAt(1), 9), [255, 255, 255]);
});

test("it burns on while it is hot, and is at rest at off and on the default", () => {
  const { fire } = lit("max");
  let moves;
  for (let i = 0; i < 300; i++) moves = fire.step(16, 230, 0);
  assert.ok(moves && fire.bits.length);

  fire.heatTo = HEAT.off;
  for (let i = 0; i < 300 && moves; i++) moves = fire.step(16, 10, 0);
  assert.equal(moves, false);

  [fire.heatTo, fire.litTo] = [HEAT.high, 0];
  moves = true;
  for (let i = 0; i < 300 && moves; i++) moves = fire.step(16, 10, 0);
  assert.equal(moves, false);
});

test("the track is drawn as far as the knob, and no further", () => {
  const { fire, track } = lit("max");
  fire.burst(120, 40, 1);
  fire.ring(120, 1);
  for (let i = 0; i < 60; i++) fire.step(16, 120, 900);
  const { width, data } = track.image;
  const alpha = (c) => data[(width + c) * 4 + 3];
  assert.deepEqual([alpha(0), alpha(29), alpha(30), alpha(width - 1)], [255, 255, 0, 0]);
  // Not black, as a number gone wrong would have it.
  assert.ok(data[width * 4] + data[width * 4 + 1] + data[width * 4 + 2] > 60);
});
