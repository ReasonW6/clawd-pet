// The settings page's reasoning slider, on the provider page (settings.html `ai-effort`), which
// settings-ai.js shows the levels of the model in use on. It goes in notches: held back in each,
// the knob strains and then snaps over into the next (`notch` in levels.js), and max takes the
// most. The track burns the hotter the higher it is (blaze.js). The model's own default is no
// place on it: a chip of its own, and no knob while it is on. A range input under it takes the
// keyboard, and is what a screen reader reads.

import { el } from "./util.js";
import { $ } from "./settings-kit.js";

/** As wide as settings.css draws the knob, and as high as the track, in px. */
const KNOB = 20;
const TRACK = 16;
/** `list`: the levels; `stops`: where they are; `at`: the one picked, -1 for the default;
 *  `shown`: the one the knob is at, another than that only while it is held. The knob belongs at
 *  `to`, and is off from there by what is left of a spring (`off`); `x`: where it was drawn last.
 *  `aim`: the level it is on its way to and hasn't hit yet. `grip`: where on it the mouse has it,
 *  null while it isn't held; `strain`, `end`: as `notch` tells. `grown`: its size, 0 for none;
 *  `kick`: what is left of the last jolt. `frame`: the frame asked for, or with nothing but the fire to
 *  draw the wait before it (`wait`); `seen`: whether the slider is in view, drawn only then. */
const effort = { list: [], stops: [], width: 0, at: -1, shown: -1, to: 0, x: 0, off: { x: 0, v: 0 }, spring: null, aim: -1, grip: null, left: 0, strain: 0, end: false, grown: 0, kick: 0, frame: 0, wait: 0, time: 0, calm: true, seen: true };
let blaze;
const still = matchMedia("(prefers-reduced-motion: reduce)");

const rail = () => $("ai-effort").querySelector(".effort-rail");
/** Nothing flies: not wanted, or there is no slider to be seen. */
const unlit = () => still.matches || effort.list.length < 2;

/** levels.js and blaze.js, as settings-ai.js has them; and what it does with a level picked. */
let levelKit;
let blazeKit;
let onPicked = () => {};

/** Sets the slider going in the provider page; `kits`: levels.js and blaze.js; `onPick`: what to
 *  do once the user picks a level (by its name, "" for the model's own default). */
export function initEffort(kits, onPick) {
  [levelKit, blazeKit] = kits;
  onPicked = onPick;
  const box = rail();
  const input = box.querySelector("input");
  const tip = box.querySelector(".effort-tip");
  blaze = new blazeKit.Blaze(...box.querySelectorAll("canvas"));
  effort.spring = levelKit.LET_GO;
  // Scrolled out of sight, or on another page, it isn't drawn; back, it goes on where it was.
  new IntersectionObserver(([entry]) => {
    effort.seen = entry.isIntersecting;
    if (effort.seen) resume();
  }).observe(box);
  // Motion wanted again, or no longer: from where it is.
  still.addEventListener("change", () => {
    pause();
    // The letters of max stay where they danced to otherwise.
    for (const letter of $("ai-effort-word").children) [letter.style.color, letter.style.translate] = ["", ""];
    putKnob();
  });
  // Also once the page is shown: there is no width to lay it out in before.
  new ResizeObserver(() => {
    if (box.clientWidth === effort.width) return;
    effort.width = box.clientWidth;
    blaze.size(effort.width, TRACK);
    layStops();
    putKnob();
  }).observe(box);

  box.onpointerdown = (e) => {
    if (e.button !== 0) return;
    // Not the selection or focus a press starts: the focus goes to the input. Given by the page,
    // it would show as it does from the keyboard.
    e.preventDefault();
    box.classList.add("by-mouse");
    input.focus();
    box.setPointerCapture(e.pointerId);
    effort.left = box.getBoundingClientRect().left;
    const x = e.clientX - effort.left;
    // Taken by the knob, or called to the stop closest to the mouse; from there on it is dragged.
    const i = effort.shown >= 0 && Math.abs(x - effort.x) <= KNOB / 2 + 2 ? effort.shown : levelKit.nearest(effort.stops, x);
    effort.grip = x - effort.stops[i];
    box.classList.add("held");
    tip.classList.remove("on");
    goTo(i);
  };
  box.onpointermove = (e) => {
    if (effort.grip !== null) return dragKnob(e.clientX - effort.left - effort.grip);
    // Over the track, what the stop closest to the mouse is called.
    const i = levelKit.nearest(effort.stops, e.clientX - box.getBoundingClientRect().left);
    tip.textContent = levelKit.levelTip(effort.list[i]);
    // Over the stop, or as near it as keeps it within the card.
    tip.style.left = `${Math.min(effort.stops[i], effort.width + 8 - tip.offsetWidth / 2)}px`;
    tip.classList.add("on");
  };
  box.onpointerleave = () => tip.classList.remove("on");
  box.onlostpointercapture = () => {
    if (effort.grip === null) return;
    [effort.grip, effort.strain, effort.end] = [null, 0, false];
    box.classList.remove("held");
    if (effort.aim < 0) sendKnob(effort.stops[effort.shown], levelKit.LET_GO);
    pickLevel(effort.shown);
  };
  input.onblur = () => box.classList.remove("by-mouse");
  input.oninput = () => pickLevel(Number(input.value));
  // The input has a value even on the default: from there the arrows go to the first level.
  input.onkeydown = (e) => {
    box.classList.remove("by-mouse");
    if (effort.at >= 0 || !["ArrowRight", "ArrowUp", "ArrowLeft", "ArrowDown"].includes(e.key)) return;
    e.preventDefault();
    pickLevel(0);
  };
}

/** Picks level `i` of those on show, -1 for the model's own default. */
function pickLevel(i) {
  goTo(i);
  if (i === effort.at) return;
  effort.at = i;
  onPicked(effort.list[i]?.name ?? "");
}

/** Puts the levels on the slider, with the knob at `picked`; a single one is a chip beside the
 *  default's, there being nothing to slide between. */
export function showEffort(list, picked) {
  // Nothing to put them on before initEffort.
  if (!levelKit) return;
  const side = $("ai-effort");
  const box = rail();
  const input = box.querySelector("input");
  const names = (l) => l.map(({ name }) => name).join();
  const anew = names(list) !== names(effort.list);
  effort.list = list;
  effort.at = list.findIndex((l) => l.name === picked);
  side.hidden = !list.length;
  side.querySelector(".effort").hidden = list.length < 2;
  if (anew) {
    // The model's own default isn't a level that is sent, so it is called what it is.
    const chips = ["默认", ...(list.length === 1 ? [list[0].name] : [])].map((name, i) => {
      const chip = el("button", "", name);
      chip.onclick = () => pickLevel(i - 1);
      return chip;
    });
    side.querySelector(".chips").replaceChildren(...chips);
    box.querySelector(".effort-dots").replaceChildren(...list.map(() => el("i")));
    input.max = Math.max(0, list.length - 1);
    layStops();
  }
  input.value = Math.max(0, effort.at);
  input.setAttribute("aria-valuetext", effort.at < 0 ? "默认，按模型自己的" : levelKit.levelTip(list[effort.at]));
  // Other levels are another slider: the knob is simply there.
  if (anew) putKnob();
  else if (effort.grip === null) goTo(effort.at);
}

/** Puts the stops in the width there is. */
function layStops() {
  effort.stops = levelKit.stopsOf(effort.width, effort.list.length, KNOB);
  [...rail().querySelector(".effort-dots").children].forEach((dot, i) => (dot.style.left = `${effort.stops[i]}px`));
}

const levelHeat = (i) => blazeKit.HEAT[effort.list[i]?.name] ?? 0;

/** Has the knob at the level picked, at once and without a spark. */
function putKnob() {
  [effort.shown, effort.aim, effort.kick] = [effort.at, -1, 0];
  [effort.off.x, effort.off.v] = [0, 0];
  if (effort.shown >= 0) effort.x = effort.to = effort.stops[effort.shown];
  effort.grown = effort.shown < 0 ? 0 : 1;
  nameLevel(false);
  run();
}

/** Has the knob go to level `i`; to -1, the default, there is none. */
function goTo(i) {
  if (i === effort.shown) return;
  const was = effort.shown;
  effort.shown = i;
  nameLevel();
  if (i < 0) {
    effort.aim = -1;
    if (!unlit()) blaze.scatter(effort.x);
  } else if (was < 0) {
    // Off the default it shows up in place, without coming from where it was last.
    [effort.off.x, effort.off.v] = [0, 0];
    effort.x = effort.to = effort.stops[i];
    strike(i);
  } else {
    effort.aim = i;
    return sendKnob(effort.stops[i], Math.abs(i - was) === 1 ? levelKit.SNAP : levelKit.SENT);
  }
  run();
}

/** Has the knob follow the mouse, at `x` on the track, from notch to notch. */
function dragKnob(x) {
  const was = effort.shown;
  const heavy = effort.list.findIndex(({ name }) => name === "max");
  const held = levelKit.notch(effort.stops, was, x, heavy);
  [effort.strain, effort.end, effort.shown] = [held.strain, held.end, held.at];
  if (held.at !== was) {
    effort.aim = -1;
    nameLevel();
    // Through several at once, the ones in between only flash by.
    for (let i = was; i !== held.at; i += Math.sign(held.at - was)) if (i !== was) blaze.ring(effort.stops[i], 0.6);
    strike(held.at);
  }
  // Still on its way to where it was called, it stays at that.
  sendKnob(held.to, effort.aim < 0 ? levelKit.SNAP : levelKit.SENT);
}

/** Has the knob go to `to` by `spring`, from wherever it is. */
function sendKnob(to, spring) {
  effort.off.x += effort.to - to;
  effort.to = to;
  effort.spring = spring;
  run();
}

/** The knob hits level `i`: the higher, the harder. */
function strike(i) {
  if (unlit()) return;
  const heat = levelHeat(i);
  const x = effort.stops[i];
  effort.kick = 0.55 + 0.75 * heat;
  blaze.ring(x, 0.5 + heat);
  blaze.burst(x, Math.round(7 + 34 * heat), 0.55 + 0.6 * heat);
  if (!heat) blaze.smoke(x);
  const jolt = (px, ms) => {
    const shakes = Array.from({ length: 9 }, (_, n) => ({ translate: `${(n % 2 ? -1 : 1) * px * (1 - n / 8)}px ${((n * 5) % 3) * px * 0.3 * (1 - n / 8)}px` }));
    rail().animate(shakes, { duration: ms });
  };
  if (effort.list[i].name !== "max") return heat > 0.5 && jolt(2 * heat, 160);
  // All the way up: it blows.
  blaze.burst(x, 90, 1.7);
  blaze.ring(x, 2.2);
  setTimeout(() => blaze.ring(x, 1.4), 110);
  jolt(5, 420);
}

/** Draws from now on, for as long as anything moves. */
function run() {
  if (effort.list.length < 2) return;
  if (effort.frame || effort.wait) {
    effort.calm = false;
    // Waiting with only the fire to draw: something moves now, so at the next frame.
    if (effort.wait) {
      pause();
      resume();
    }
    return;
  }
  if (still.matches) {
    [effort.off.x, effort.off.v, effort.aim] = [0, 0, -1];
    effort.x = effort.to;
    effort.grown = effort.shown < 0 ? 0 : 1;
    heatUp();
    blaze.still(effort.x);
    return drawKnob(0);
  }
  effort.calm = false;
  resume();
}

/** Goes on drawing, if it isn't already: once in view again, it is just where it left off. */
function resume() {
  if (effort.frame || effort.wait || still.matches || !effort.seen || effort.list.length < 2) return;
  effort.time = performance.now();
  effort.frame = requestAnimationFrame(burn);
}

/** Stops drawing, for now. */
function pause() {
  cancelAnimationFrame(effort.frame);
  clearTimeout(effort.wait);
  [effort.frame, effort.wait] = [0, 0];
}

/** How hot the track is to be: as the level shown, and on the way to the next one hotter. */
function heatUp() {
  const { shown, strain, end } = effort;
  blaze.litTo = shown < 0 ? 0 : 1;
  // Going out, it keeps its color.
  if (shown < 0) return;
  const next = end ? levelHeat(shown) : levelHeat(shown + Math.sign(strain));
  blaze.heatTo = levelHeat(shown) + (next - levelHeat(shown)) * 0.55 * strain * strain;
}

function burn(t) {
  effort.frame = 0;
  if (still.matches) return run();
  // The first frame may be stamped from before it was asked for.
  const ms = Math.max(0, t - effort.time);
  effort.time = t;
  const was = effort.x;
  const rested = levelKit.springStep(effort.off, ms, effort.spring);
  effort.x = Math.max(effort.stops[0], Math.min(effort.stops.at(-1), effort.to + effort.off.x));
  const speed = ms > 0 ? ((effort.x - was) / Math.min(ms, 64)) * 1000 : 0;
  // Past other levels on its way, until it hits the one it is for.
  effort.stops.forEach((stop, i) => {
    if (effort.aim >= 0 && i !== effort.aim && (stop - was) * (stop - effort.x) < 0) blaze.ring(stop, 0.5);
  });
  if (effort.aim >= 0 && Math.abs(effort.x - effort.stops[effort.aim]) < 2) {
    strike(effort.aim);
    effort.aim = -1;
  }
  const size = effort.shown < 0 ? 0 : effort.grip === null ? 1 : 1.1;
  effort.grown += (size - effort.grown) * (1 - Math.exp(-ms / 40));
  effort.kick *= Math.exp(-ms / 75);
  heatUp();
  const burning = blaze.step(ms, effort.x, speed);
  drawKnob(speed);
  // With the fire rather than by CSS, which would draw it anew at every refresh of the screen.
  if (effort.list[effort.shown]?.name === "max") {
    [...$("ai-effort-word").children].forEach((letter, i) => {
      const { color, up } = blazeKit.dance(blaze.phase, i);
      letter.style.color = color;
      letter.style.translate = `0 ${-up}px`;
    });
  }
  effort.calm = rested && effort.grip === null && effort.kick < 0.02 && Math.abs(size - effort.grown) < 0.01;
  if (!effort.width || effort.list.length < 2 || !effort.seen || !(burning || !effort.calm)) return;
  // On the move, every frame. With only the fire left to draw, some thirty times a second will do,
  // behind another window ten: waited for apart, so as not to wake at every refresh of the screen.
  if (!effort.calm) effort.frame = requestAnimationFrame(burn);
  else
    effort.wait = setTimeout(
      () => {
        effort.wait = 0;
        effort.frame = requestAnimationFrame(burn);
      },
      document.hasFocus() ? 33 : 100,
    );
}

/** Draws the knob where it is: drawn out by how fast it goes or how hard it is pulled, flat where
 *  it has hit, trembling before it gives way. */
function drawKnob(speed) {
  const box = rail();
  const { x, grown, kick, strain, grip } = effort;
  const pulled = grip === null ? 0 : Math.abs(strain);
  const long = Math.min(0.55, Math.abs(speed) / 2600) + 0.2 * pulled;
  // Not where nothing is to move: there it is simply drawn where it is.
  const shiver = pulled > 0.55 && !still.matches ? (Math.random() - 0.5) * 3.2 * (pulled - 0.55) * (1 + blaze.heat) : 0;
  const set = (name, value) => box.style.setProperty(name, value);
  set("--x", `${x}px`);
  set("--shiver", `${shiver}px`);
  set("--wide", grown * (1 + long - 0.2 * kick));
  set("--tall", grown * (1 - 0.4 * long + 0.3 * kick));
  const [deep, main] = blazeKit.colorsAt(blaze.heat);
  set("--deep", blazeKit.css(deep));
  set("--main", blazeKit.css(main));
  set("--glow", blaze.lit * blaze.heat * (1 + kick));
  // Pulled against the end, the whole track gives a little.
  const past = effort.end ? Math.sign(strain) * (1 - (1 - Math.abs(strain)) ** 2) : 0;
  box.style.transformOrigin = past < 0 ? "right" : "left";
  box.style.scale = past ? `${1 + (9 * Math.abs(past)) / effort.width} ${1 - 0.1 * Math.abs(past)}` : "";
  [...box.querySelector(".effort-dots").children].forEach((dot, i) => dot.classList.toggle("past", effort.shown >= 0 && effort.stops[i] <= x));
}

/** Says which level is shown: the word beside the title, slammed in the harder the higher it is
 *  (unless not `loud`), and the chips. */
function nameLevel(loud = true) {
  const name = effort.list[effort.shown]?.name ?? "";
  const word = $("ai-effort-word");
  rail().classList.toggle("set", effort.shown >= 0);
  rail().classList.toggle("max", name === "max");
  [...$("ai-effort").querySelector(".chips").children].forEach((chip, i) => {
    chip.ariaPressed = String(effort.shown === i - 1);
    chip.classList.toggle("active", effort.shown === i - 1);
  });
  if (word.dataset.level === name) return;
  word.dataset.level = name;
  // Letter by letter: at max they dance (burn).
  word.replaceChildren(...[...name].map((letter) => el("i", "", letter)));
  if (!loud || !name || still.matches) return;
  const heat = levelHeat(effort.shown);
  word.animate([{ scale: 1.35 + 1.1 * heat, opacity: 0 }, { scale: 0.9, opacity: 1, offset: 0.55 }, { scale: 1 }], { duration: 200 + 120 * heat, easing: "cubic-bezier(0.22, 0.8, 0.36, 1)" });
}
