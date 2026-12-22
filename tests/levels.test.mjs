// The reasoning levels on the settings page: which a model takes, the user's own, the slider.
import assert from "node:assert/strict";
import test from "node:test";
import { LET_GO, ORDER, SENT, SNAP, inOrder, levelTip, levelsOf, nearest, nextLevel, notch, pickedOf, renamed, ruleFor, sameLevels, springStep, stopsOf, tokensOf, valueOf } from "../ui/levels.js";

const rules = [
  { prefix: "deepseek/deepseek-v4-pro", levels: ["off", "high", "xhigh"], guess: false },
  { prefix: "gpt-6.1-sol", levels: ["low", "medium", "high", "xhigh", "max"], guess: false },
  { prefix: "deepseek-v4", levels: ["off", "low", "high", "max"], guess: false },
  { prefix: "qwen3.7", levels: ["off", "1k", "4k", "16k"], guess: false },
  { prefix: "kimi-k2.7", levels: [], guess: false },
  { prefix: "qwen3.8", levels: ["off", "low", "medium", "xhigh"], guess: false },
  { prefix: "gpt-5.2", levels: ["off", "low", "medium", "high", "xhigh"], guess: false },
  { prefix: "gpt-5", levels: ["minimal", "low", "medium", "high"], guess: false },
  { prefix: "", levels: ["low", "medium", "high"], guess: true },
];
const names = (model, profile = {}) => levelsOf(rules, profile, model).list.map((l) => l.name);
const own = (...list) => list.map((name) => ({ name, value: "" }));

test("a model goes by its own rule, with or without a vendor before it", () => {
  assert.deepEqual(names("deepseek-v4.1-flash"), ["off", "low", "high", "max"]);
  assert.deepEqual(names("DeepSeek/DeepSeek-V4-1-Flash:free"), ["off", "low", "high", "max"]);
  assert.deepEqual(names("openai/gpt-6-1-sol"), ["low", "medium", "high", "xhigh", "max"]);
  assert.deepEqual(names("deepseek/deepseek-v4-pro"), ["off", "high", "xhigh"]);
  assert.deepEqual(names("kimi-k2.7-code"), []);
  assert.equal(ruleFor(rules, "codestral-9").guess, true);
  assert.equal(ruleFor([], "hunyuan-t2"), undefined);
  assert.deepEqual(levelsOf([], {}, "hunyuan-t2"), { list: [], given: [], mine: false, guess: false, budget: false });
});

test("a number a rule ends in ends there in the model's name too", () => {
  // Not Qwen 3.8, nor GPT-5.2, with the dots made dashes.
  assert.equal(ruleFor(rules, "qwen3-8b").guess, true);
  assert.deepEqual(names("qwen3.8-flash"), ["off", "low", "medium", "xhigh"]);
  assert.deepEqual(names("gpt-5-2025-08-07"), ["minimal", "low", "medium", "high"]);
  assert.deepEqual(names("openai/gpt-5.2-2026-01-15"), ["off", "low", "medium", "high", "xhigh"]);
});

test("a thinking budget is read as the backend reads it", () => {
  assert.deepEqual(["4k", "4000", "8K", "8 k", "8,000", "4.5k", " 16k ", "0"].map(tokensOf), [4000, 4000, 8000, 8000, 8000, 4500, 16000, 0]);
  assert.deepEqual(["low", "k", "1e3", "-1", "4.5", "1.2.3k", ".k", "9999999k", ""].map(tokensOf), [null, null, null, null, null, null, null, null, null]);
});

test("a level renamed where budgets are sent gets one, unless it has its own", () => {
  const list = [{ name: "off", value: "" }, { name: "medium", value: "4k" }, { name: "high", value: "" }];
  assert.deepEqual(renamed(list, 0, "low", true)[0], { name: "low", value: "1k" });
  assert.deepEqual(renamed(list, 1, "high", true)[1], { name: "high", value: "4k" });
  assert.deepEqual(renamed(list, 2, "xhigh", true)[2], { name: "xhigh", value: "32k" });
  // Elsewhere the name goes along.
  assert.deepEqual(renamed(list, 2, "xhigh", false)[2], { name: "xhigh", value: "" });
  assert.equal(renamed(list, 2, "xhigh", true)[0], list[0]);
});

test("thinking budgets go by the name of a level, and are still what is sent", () => {
  assert.deepEqual(levelsOf(rules, {}, "qwen3.7-plus").list, [
    { name: "off", value: "" },
    { name: "low", value: "1k" },
    { name: "medium", value: "4k" },
    { name: "high", value: "16k" },
  ]);
  assert.equal(levelsOf(rules, {}, "qwen3.7-plus").budget, true);
  assert.equal(levelsOf(rules, {}, "deepseek-v4.1-flash").budget, false);
  // One the user adds there starts with a number too, all of them taken out or not.
  assert.equal(levelsOf(rules, { levels: { "qwen3.7-plus": [] } }, "qwen3.7-plus").budget, true);
  assert.deepEqual(["off", "low", "xhigh", "max"].map((name) => valueOf(name, true)), ["", "1k", "32k", "64k"]);
  assert.equal(valueOf("xhigh", false), "");
  // One picked before they did.
  assert.equal(pickedOf(levelsOf(rules, {}, "qwen3.7-plus"), { reasoning: "4k" }, "qwen3.7-plus"), "medium");
});

test("the user's own levels take the place of the provider's, for that model alone", () => {
  const profile = { levels: { "deepseek-v4.1-flash": own("max", "low") } };
  const took = levelsOf(rules, profile, "DeepSeek-V4.1-Flash");
  assert.deepEqual([took.list.map((l) => l.name), took.mine, took.guess], [["low", "max"], true, false]);
  assert.deepEqual(took.given.map((l) => l.name), ["off", "low", "high", "max"]);
  assert.deepEqual(names("deepseek-v4.1-pro", profile), ["off", "low", "high", "max"]);
  // All of them taken out is theirs too.
  assert.deepEqual(names("gpt-6.1-sol", { levels: { "gpt-6.1-sol": [] } }), []);
});

test("a level shows as picked only where it is sent", () => {
  const picked = (model, profile) => pickedOf(levelsOf(rules, profile, model), profile, model);
  assert.equal(picked("deepseek-v4.1-flash", { reasoning: "max" }), "max");
  assert.equal(picked("deepseek-v4.1-flash", { reasoning: "medium" }), "");
  assert.equal(picked("deepseek-v4.1-flash", { reasoning: "" }), "");
  // Levels that are a guess: only for the model it was picked for.
  assert.equal(picked("codestral-9", { reasoning: "high", reasoningModel: "other" }), "");
  assert.equal(picked("codestral-9", { reasoning: "high", reasoningModel: "Codestral-9" }), "high");
  assert.equal(picked("codestral-9", { reasoning: "high", levels: { "codestral-9": own("high") } }), "high");
});

test("a new level is the next one up, then what is missing", () => {
  const list = [];
  const added = [];
  for (let name; (name = nextLevel(list)); list.push({ name, value: "" })) added.push(name);
  assert.deepEqual(added, ["low", "medium", "high", "xhigh", "max", "off", "minimal"]);
  assert.deepEqual(inOrder(list).map((l) => l.name), ORDER);
  assert.equal(nextLevel(own("off")), "low");
  assert.equal(nextLevel(own("off", "low", "high")), "xhigh");
  assert.equal(nextLevel(own("off", "low", "high", "max")), "medium");
});

test("lists are the same when they send the same", () => {
  const a = [{ name: "off", value: "" }, { name: "high", value: "" }];
  assert.ok(sameLevels(a, [{ name: "off", value: "x" }, { name: "high", value: " high " }]));
  assert.ok(!sameLevels(a, [{ name: "off", value: "" }, { name: "high", value: "16k" }]));
  assert.ok(!sameLevels(a, own("off")));
});

test("the stops are spread over the track, the knob staying on it at either end", () => {
  assert.deepEqual(stopsOf(188, 5, 18), [9, 51.5, 94, 136.5, 179]);
  assert.deepEqual(stopsOf(188, 1, 18), [9]);
  assert.deepEqual(stopsOf(188, 0, 18), []);
  // Before the page is shown there is no width: never backwards.
  assert.deepEqual(stopsOf(0, 2, 18), [9, 9]);
});

test("the knob settles on the closest stop", () => {
  assert.deepEqual([-5, 49, 51, 999].map((x) => nearest([0, 100, 200], x)), [0, 0, 1, 2]);
});

test("the knob is held in its notch, and then snaps over into the next", () => {
  const stops = [0, 100, 200];
  const at = (from, x, heavy) => notch(stops, from, x, heavy).at;
  assert.deepEqual([40, 59, 61, 159, 161, 999].map((x) => at(0, x)), [0, 0, 1, 1, 2, 2]);
  // The same going back: where it gives way depends on where it comes from.
  assert.deepEqual([999, 141, 139, 41, 39, -50].map((x) => at(2, x)), [2, 2, 1, 1, 0, 0]);
  // Into the heavy one it takes more, out of it as much as anywhere.
  assert.deepEqual([at(1, 180, 2), at(1, 186, 2), at(2, 141, 2)], [1, 2, 2]);
});

test("it gives a little on the way, less and less, and not past the ends", () => {
  const stops = [0, 100, 200];
  const steps = [0, 15, 30, 45, 60].map((x) => notch(stops, 1, 100 + x).to - 100);
  for (let i = 1; i < steps.length; i++) assert.ok(steps[i] > steps[i - 1]);
  assert.ok(steps[1] - steps[0] > 2 * (steps[4] - steps[3]));
  assert.ok(steps[4] < 30);
  assert.equal(notch(stops, 1, 70).to, 200 - notch(stops, 1, 130).to);
  assert.equal(notch(stops, 1, 70).strain, -0.5);
  const past = notch(stops, 2, 230);
  assert.deepEqual([past.to, past.end, past.strain > 0 && past.strain < 1], [200, true, true]);
  assert.equal(notch(stops, 0, -9999).strain, -1);
});

test("the springs come to rest soon, barely over the mark, however the frames fall", () => {
  // How far each goes at most on a track of 7 levels, and how much over the mark is wanted.
  const springs = { SNAP: [SNAP, 40, 2], LET_GO: [LET_GO, 10, 3], SENT: [SENT, 240, 4] };
  for (const [name, [spring, way, over]] of Object.entries(springs)) {
    for (const ms of [4, 5.5, 8, 16, 33, 64]) {
      const s = { x: -way, v: 0 };
      let [far, took] = [0, 0];
      while (!springStep(s, ms, spring)) {
        far = Math.max(far, s.x);
        took += ms;
        assert.ok(took < 500, `${name}, ${ms} ms: ${took}`);
      }
      assert.deepEqual(s, { x: 0, v: 0 });
      assert.ok(far < over, `${name}, ${ms} ms: ${far}`);
    }
  }
});

test("a level's tip says what goes out for it where that says more than its name", () => {
  assert.equal(levelTip({ name: "high", value: "" }), "high");
  assert.equal(levelTip({ name: "high", value: "high" }), "high");
  assert.equal(levelTip({ name: "high", value: " very " }), "high · very");
  assert.equal(levelTip({ name: "low", value: "1k" }), "low · 最多约 1k Token");
  assert.equal(levelTip({ name: "max", value: "65536" }), "max · 最多约 65.5k Token");
  assert.equal(levelTip({ name: "minimal", value: "500" }), "minimal · 最多约 500 Token");
  assert.equal(levelTip({ name: "minimal", value: "0" }), "minimal · 不思考");
  // Off is no budget, whatever is written.
  assert.equal(levelTip({ name: "off", value: "" }), "off");
});
