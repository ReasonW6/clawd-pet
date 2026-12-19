// The fire in the reasoning slider on the settings page (settings-effort.js): a mosaic in the
// track that churns the faster and hotter the harder the model is to think, flames on top of it
// from xhigh up, and the pixels that fly off as the knob snaps into a level. On two small
// canvases, with one pixel of theirs to a cell of the mosaic and to a flying pixel, which the page
// blows up: little to draw, as the window does without the GPU.

/** How wide a cell of the mosaic is, and a pixel of what flies, in CSS px. */
const CELL = 4;
const PIXEL = 2;
/** The room round the track for what flies out of it, in CSS px. */
export const ROOM = { side: 28, above: 56, below: 36 };

/** How hot each level burns. By name: "high" looks the same whatever else a model takes. */
export const HEAT = { off: 0, minimal: 0.12, low: 0.25, medium: 0.45, high: 0.65, xhigh: 0.85, max: 1 };

/** From this hot on there are flames. */
const FLAMES = 0.7;

/** The colors at some heats, from the deepest to the lightest: ash, the pet's orange getting
 *  hotter, red, and violet at the very top. */
const COLORS = [
  [0, [203, 192, 175], [216, 206, 190], [233, 225, 211]],
  [0.25, [231, 144, 102], [240, 172, 137], [253, 222, 203]],
  [0.45, [212, 98, 52], [228, 130, 84], [255, 200, 156]],
  [0.65, [194, 60, 22], [232, 100, 42], [255, 198, 92]],
  [0.85, [164, 18, 46], [228, 50, 56], [255, 160, 66]],
  [1, [86, 32, 206], [176, 48, 232], [255, 128, 196]],
];
const WHITE = [255, 255, 255];
/** What max shimmers in besides. */
const BLUE = [52, 120, 255];
const ROSE = [255, 74, 128];

const mix = (a, b, k) => [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k];
export const css = ([r, g, b]) => `rgb(${Math.round(r)}, ${Math.round(g)}, ${Math.round(b)})`;

/** The three colors at `heat`. */
export function colorsAt(heat) {
  const i = Math.max(1, COLORS.findIndex(([at]) => at >= heat));
  const [from, to] = [COLORS[i - 1], COLORS[i]];
  const k = Math.max(0, Math.min(1, (heat - from[0]) / (to[0] - from[0])));
  return [1, 2, 3].map((c) => mix(from[c], to[c], k));
}

/** The color of `shade` among three: 0 the deepest, 1 the lightest, 2 white. */
export function shadeOf([deep, main, light], shade) {
  if (shade < 0.5) return mix(deep, main, Math.max(0, shade) * 2);
  return shade < 1 ? mix(main, light, shade * 2 - 1) : mix(light, WHITE, Math.min(1, shade - 1));
}

/** The color letter `i` of "max" has, and how far up it has hopped, in px: one after the other. */
export function dance(phase, i) {
  const beat = phase * 0.42 - i * 0.85;
  return { color: css(shadeOf([[106, 43, 217], [178, 36, 200], [216, 38, 95]], 0.5 + 0.5 * Math.sin(beat * 0.6))), up: 3.5 * Math.max(0, Math.sin(beat)) };
}

/** A number from 0 to 1 that is always the same for the same three: noise that can be drawn again. */
function noise(a, b, c) {
  const n = Math.sin(a * 127.1 + b * 311.7 + c * 74.7) * 43758.5453;
  return n - Math.floor(n);
}

const between = (from, to) => from + Math.random() * (to - from);

export class Blaze {
  /** `track`: the canvas in the track; `air`: the one over it and round it. */
  constructor(track, air) {
    this.track = track.getContext("2d");
    this.air = air.getContext("2d");
    /** How hot it is and is to be; `lit`: how much of it is there at all, none on the default. */
    this.heat = 0;
    this.heatTo = 0;
    this.lit = 0;
    this.litTo = 0;
    /** How far it has churned: the hotter, the faster. */
    this.phase = 0;
    this.rings = [];
    this.bits = [];
    /** Parts of an ember and of a pixel of the trail still to come. */
    this.owed = { ember: 0, trail: 0 };
    this.size(0, 0);
  }

  /** The track is `width` by `height` CSS px. */
  size(width, height) {
    [this.width, this.height] = [width, height];
    const fit = ({ canvas }, w, h, px) => {
      [canvas.width, canvas.height] = [Math.ceil(w / px), Math.ceil(h / px)];
      [canvas.style.width, canvas.style.height] = [`${canvas.width * px}px`, `${canvas.height * px}px`];
    };
    fit(this.track, width, height, CELL);
    fit(this.air, width + 2 * ROOM.side, height + ROOM.above + ROOM.below, PIXEL);
  }

  /** A ring of light running out through the track from `x`. */
  ring(x, power) {
    this.rings.push({ x, power, age: 0 });
  }

  /** `n` pixels flying off at `x`. */
  burst(x, n, power) {
    for (let i = 0; i < n; i++) {
      const way = -Math.PI / 2 + between(-2.2, 2.2);
      const speed = between(50, 250) * power;
      this.bits.push({
        x: x + between(-4, 4),
        y: this.height / 2 + between(-6, 6),
        vx: Math.cos(way) * speed,
        vy: Math.sin(way) * speed,
        pull: 460,
        age: 0,
        life: between(0.3, 0.8),
        big: Math.random() < 0.35,
        shade: between(0.6, 1.9),
      });
    }
  }

  /** What burned as far as `x` falls apart. */
  scatter(x) {
    for (let at = 2; at < x; at += CELL) {
      for (let y = 2; y < this.height; y += CELL) {
        if (Math.random() < 0.4) continue;
        this.bits.push({ x: at, y, vx: between(-70, 70), vy: between(-150, 10), pull: 640, age: 0, life: between(0.35, 0.8), big: true, shade: between(0, 1.2) });
      }
    }
  }

  /** A puff of smoke at `x`, as it goes out. */
  smoke(x) {
    for (let i = 0; i < 16; i++) {
      this.bits.push({ x: x + between(-7, 7), y: between(-4, 6), vx: between(-16, 16), vy: between(-62, -18), pull: -14, age: 0, life: between(0.5, 1.2), big: Math.random() < 0.6, gray: true, shade: between(0, 1) });
    }
  }

  /** Goes on for `ms`, with the knob at `x` going at `speed` (px/s), and draws it. Whether there
   *  is anything left that moves. */
  step(ms, x, speed) {
    const dt = Math.min(ms, 50) / 1000;
    const ease = (from, to, rate) => (Math.abs(to - from) < 0.004 ? to : from + (to - from) * (1 - Math.exp(-dt * rate)));
    this.heat = ease(this.heat, this.heatTo, 11);
    this.lit = ease(this.lit, this.litTo, 18);
    // Gone out, it starts from cold the next time.
    if (!this.lit && !this.litTo) this.heat = this.heatTo = 0;
    this.phase += dt * (2.6 + 13 * this.heat ** 1.4);

    for (const ring of this.rings) ring.age += dt;
    this.rings = this.rings.filter((ring) => ring.age < 0.7);

    // Embers rise off the track, most of them by the knob; on the move it leaves a trail.
    const hot = (Math.max(0, this.heat - 0.3) / 0.7) * this.lit;
    this.owed.ember += dt * 120 * hot * hot;
    for (; this.owed.ember >= 1; this.owed.ember--) {
      const at = x * Math.sqrt(Math.random());
      this.bits.push({ x: at, y: between(-2, 4), vx: between(-14, 22), vy: between(-95, -35), pull: -20, age: 0, life: between(0.35, 0.95), big: Math.random() < 0.25, shade: between(0.5, 1.7) });
    }
    this.owed.trail += this.lit * Math.min(5, (Math.abs(speed) * dt) / 7);
    for (; this.owed.trail >= 1; this.owed.trail--) {
      this.bits.push({ x, y: between(-4, this.height + 4), vx: -speed * between(0.04, 0.2), vy: between(-50, 30), pull: 120, age: 0, life: between(0.18, 0.5), big: Math.random() < 0.3, shade: between(0.4, 1.6) });
    }

    const slow = Math.exp(-dt * 2.2);
    for (const bit of this.bits) {
      bit.age += dt;
      bit.vy += bit.pull * dt;
      bit.vx *= slow;
      bit.x += bit.vx * dt;
      bit.y += bit.vy * dt;
    }
    this.bits = this.bits.filter((bit) => bit.age < bit.life);

    this.draw(x);
    const steady = this.heat === this.heatTo && this.lit === this.litTo;
    return !steady || !!this.bits.length || !!this.rings.length || (this.lit > 0 && this.heat > 0);
  }

  /** As it is at rest, for who wants nothing to move. */
  still(x) {
    [this.heat, this.lit, this.rings, this.bits] = [this.heatTo, this.litTo, [], []];
    this.draw(x);
  }

  draw(x) {
    if (!this.width) return;
    const colors = colorsAt(this.heat);
    this.drawTrack(x, colors);
    this.drawAir(x, colors);
  }

  drawTrack(x, colors) {
    const { heat, phase, lit } = this;
    const { width: cols, height: rows } = this.track.canvas;
    const image = this.track.createImageData(cols, rows);
    const churn = 0.22 + 0.3 * heat;
    // Bands of light run to the knob, one after the other.
    const band = (at) => {
      const off = ((at - phase * 24) % 120 + 120) % 120;
      return Math.exp(-((off - 60) ** 2) / 90);
    };
    const flick = Math.floor(phase * 1.6);
    // Only at the very top does it shimmer in other colors too.
    const shimmer = Math.max(0, heat - 0.86) * 4;
    for (let c = 0; c < cols && (c + 0.5) * CELL < x; c++) {
      const at = (c + 0.5) * CELL;
      let light = 0.3 * Math.max(0, 1 - (x - at) / 26) + (heat && 0.34 + 0.2 * heat) * band(at);
      for (const ring of this.rings) {
        const off = Math.abs(at - ring.x) - ring.age * 460;
        light += ring.power * Math.exp(-(off * off) / 260) * (1 - ring.age / 0.7);
      }
      const tint = Math.sin(c * 0.13 - phase * 0.42) * 0.6 + Math.sin(c * 0.05 + phase * 0.23) * 0.4;
      for (let r = 0; r < rows; r++) {
        const wave = Math.sin(c * 0.46 - phase + r * 0.9) * 0.5 + Math.sin(c * 0.19 - phase * 0.63 - r * 1.4) * 0.5;
        const glint = noise(c, r, flick) > 0.985 - 0.085 * heat ? 0.75 * heat + 0.1 : 0;
        let color = shadeOf(colors, 0.45 + churn * wave + (noise(c, r, 7) - 0.5) * 0.22 + light + glint);
        if (shimmer) color = mix(color, tint < 0 ? BLUE : ROSE, Math.min(0.62, shimmer * Math.abs(tint)));
        image.data.set([...color, 255 * lit], (r * cols + c) * 4);
      }
    }
    this.track.putImageData(image, 0, 0);
  }

  drawAir(x, colors) {
    const { air, heat, phase, lit } = this;
    air.clearRect(0, 0, air.canvas.width, air.canvas.height);
    const left = ROOM.side / PIXEL;
    const top = ROOM.above / PIXEL;

    // Flames along the top of the track, higher towards the knob.
    const high = Math.max(0, (heat - FLAMES) / (1 - FLAMES)) * lit * 25;
    for (let c = 3; high && c * PIXEL < x - 3; c++) {
      const lick = 0.5 + 0.5 * Math.sin(c * 0.37 - phase * 1.15 + 2.2 * Math.sin(c * 0.12 + phase * 0.31));
      const tall = Math.round((high * (0.2 + 0.8 * ((c * PIXEL) / x) ** 1.4) * (lick * 0.75 + 0.45 * noise(c >> 1, Math.floor(phase * 1.3), 3))) / PIXEL);
      for (let up = 0; up < tall; up++) {
        air.globalAlpha = 1 - (up / tall) * 0.55;
        air.fillStyle = css(shadeOf(colors, 0.35 + (up / tall) * 1.1));
        air.fillRect(left + c, top - 1 - up, 1, 1);
      }
    }

    for (const bit of this.bits) {
      const gone = bit.age / bit.life;
      air.globalAlpha = Math.min(1, 2.4 * (1 - gone)) * (bit.gray ? 0.6 : 1);
      // It cools as it flies.
      air.fillStyle = css(shadeOf(bit.gray ? COLORS[0].slice(1) : colors, bit.shade * (1 - gone * 0.7)));
      const px = bit.big ? 2 : 1;
      air.fillRect(Math.round(left + bit.x / PIXEL), Math.round(top + bit.y / PIXEL), px, px);
    }
    air.globalAlpha = 1;
  }
}
