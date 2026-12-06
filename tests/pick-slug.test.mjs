// What the pet shows, in order of priority (ui/slug.js). Run with `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { pickSlug } from "../ui/slug.js";

const anims = {
  permission: ["perm"],
  waiting: ["wait"],
  compacting: ["compact"],
  subagents: ["squad"],
  thinking: ["think"],
  gaze: ["g0", "g1", "g2", "g3", "g4", "g5", "g6", "g7", "g8"],
};

/** Nothing going on: idle, awake, nobody looking. Functions that shouldn't be reached throw. */
function idle(over = {}) {
  const never = (name) => () => assert.fail(`${name} asked for although its branch didn't win`);
  return {
    anims,
    leaving: null,
    dragging: false,
    dragAnim: "drag",
    perms: [],
    tucked: false,
    peekSlug: never("peekSlug"),
    lead: null,
    oneShot: null,
    chat: false,
    chatSlug: never("chatSlug"),
    patient: never("patient"),
    asleep: false,
    dreamSlug: never("dreamSlug"),
    sleepAnim: "sleep",
    gazing: false,
    gazeDir: 0,
    idleBase: "base",
    ...over,
  };
}

const busy = (state, more = {}) => ({ state, subagents: 0, anim: null, ...more });

test("idle shows its base, or follows the cursor once gazing", () => {
  assert.equal(pickSlug(idle()), "base");
  assert.equal(pickSlug(idle({ gazing: true, gazeDir: 3 })), "g3");
});

test("leaving as the app quits beats everything, dragging all the rest", () => {
  const perms = [{ ask: null }];
  assert.equal(pickSlug(idle({ leaving: "out", dragging: true, perms, tucked: true, oneShot: { slug: "wave", force: true } })), "out");
  assert.equal(pickSlug(idle({ dragging: true, perms, chat: true })), "drag");
});

test("dragging beats everything, a permission request beats the rest", () => {
  const perms = [{ ask: null }];
  assert.equal(pickSlug(idle({ dragging: true, perms, chat: true })), "drag");
  assert.equal(pickSlug(idle({ perms, chat: true, lead: busy("working") })), "perm");
  // Each request keeps the one picked for it.
  assert.equal(pickSlug(idle({ perms: [{ ask: null, anim: "knock" }, { ask: null, anim: "please" }] })), "knock");
  // A question card has an animation of its own.
  assert.equal(pickSlug(idle({ perms: [{ ask: { anim: "ask" } }, { ask: null }] })), "ask");
});

test("tucked behind the edge, it peeks", () => {
  assert.equal(pickSlug(idle({ tucked: true, peekSlug: () => "peek", chat: true })), "peek");
});

test("a forced one-shot beats the chat; the chat beats Claude's work", () => {
  const chatSlug = () => "chat";
  assert.equal(pickSlug(idle({ oneShot: { slug: "wave", force: true }, chat: true, chatSlug })), "wave");
  assert.equal(pickSlug(idle({ chat: true, chatSlug, lead: busy("working", { anim: "type" }) })), "chat");
});

test("a one-shot plays only while Claude has nothing going on", () => {
  assert.equal(pickSlug(idle({ oneShot: { slug: "wave" } })), "wave");
  assert.equal(pickSlug(idle({ oneShot: { slug: "wave" }, lead: busy("thinking") })), "think");
});

test("the leading session's state picks the busy animation", () => {
  assert.equal(pickSlug(idle({ lead: busy("waiting", { waitAnim: "tap" }), patient: () => true })), "tap");
  assert.equal(pickSlug(idle({ lead: busy("waiting", { waitAnim: "tap" }), patient: () => false })), "wait");
  assert.equal(pickSlug(idle({ lead: busy("compacting", { subagents: 2 }) })), "compact");
  assert.equal(pickSlug(idle({ lead: busy("working", { subagents: 2, anim: "type" }) })), "squad");
  // The ones the session picked as it started waiting, compacting, sending out a squad.
  assert.equal(pickSlug(idle({ lead: busy("waiting", { waitAnim: "tap", impatientAnim: "watch" }), patient: () => false })), "watch");
  assert.equal(pickSlug(idle({ lead: busy("compacting", { compactAnim: "suitcase" }) })), "suitcase");
  assert.equal(pickSlug(idle({ lead: busy("working", { subagents: 1, squadAnim: "walkie", anim: "type" }) })), "walkie");
  assert.equal(pickSlug(idle({ lead: busy("working", { anim: "type" }) })), "type");
  assert.equal(pickSlug(idle({ lead: busy("thinking") })), "think");
});

test("asleep it dreams when there is a dream, else sleeps; a busy Claude wakes it", () => {
  assert.equal(pickSlug(idle({ asleep: true, dreamSlug: () => "dream", gazing: true })), "dream");
  assert.equal(pickSlug(idle({ asleep: true, dreamSlug: () => null })), "sleep");
  assert.equal(pickSlug(idle({ asleep: true, lead: busy("thinking") })), "think");
});

test("each step of the order beats the one below it", () => {
  const perms = [{ ask: null }];
  const peekSlug = () => "peek";
  const chatSlug = () => "chat";
  const tucked = { tucked: true, peekSlug };
  // Dragging and a permission request beat the edge.
  assert.equal(pickSlug(idle({ ...tucked, dragging: true })), "drag");
  assert.equal(pickSlug(idle({ ...tucked, perms })), "perm");
  // Tucked behind the edge beats a forced one-shot and a busy Claude.
  assert.equal(pickSlug(idle({ ...tucked, oneShot: { slug: "wave", force: true } })), "peek");
  assert.equal(pickSlug(idle({ ...tucked, lead: busy("working", { anim: "type" }) })), "peek");
  // A forced one-shot beats a busy Claude too.
  assert.equal(pickSlug(idle({ oneShot: { slug: "wave", force: true }, lead: busy("working", { anim: "type" }) })), "wave");
  // The chat beats a one-shot that isn't forced.
  assert.equal(pickSlug(idle({ chat: true, chatSlug, oneShot: { slug: "wave" } })), "chat");
  // A one-shot plays over sleep.
  assert.equal(pickSlug(idle({ oneShot: { slug: "wave" }, asleep: true })), "wave");
});

test("a question card without an animation of its own shows the permission one", () => {
  assert.equal(pickSlug(idle({ perms: [{ ask: {} }] })), "perm");
});
