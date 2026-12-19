// What a reply does on its way, in words and drawings (ui/steps.js). Run with `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";

const { art, drawings, headWords, rowWords, detailOf, aboutAll, foundOf, took, triedLast, stateOf, countOf } = await import("../ui/steps.js");
const { passSteps, addStepTo, outOn, shortening, dropShortening, endSteps, failLooks, retryGoesOn, retried, settleClaude } = await import("../ui/steps.js");

const STEPS = ["search", "link", "read", "look", "recall", "setting", "file", "claude", "open", "shorten", "retry"];

test("every step has its words and its drawing", () => {
  for (const how of STEPS) {
    assert.ok(headWords({ how }), how);
    assert.notEqual(rowWords({ how, state: "done" }), rowWords({ how, state: "fail" }));
    assert.equal(rowWords({ how, state: "busy" }), rowWords({ how, state: "done" }));
    assert.match(art(how), /^<svg class="art f\d"/);
  }
  assert.ok(headWords({ how: "think" }) && headWords({ how: "write" }));
  assert.equal(headWords({ how: "retry", n: 2, of: 3 }), "出错了，正在重试 2/3");
  assert.equal(rowWords({ how: "retry", n: 2, of: 3, state: "done" }), "重试 2/3");
});

test("the drawings are 9 by 9, in colours there are, with as many frames as style.css moves", () => {
  for (const [name, frames] of Object.entries(drawings)) {
    assert.ok([1, 2, 3, 4, 6].includes(frames.length), name);
    for (const rows of frames) assert.ok(rows.length === 9 && rows.every((r) => r.length === 9), name);
    assert.doesNotMatch(art(name), /undefined/);
  }
});

test("a step says what it was about", () => {
  assert.equal(detailOf({ how: "search", what: ["大阪 天气"] }), "大阪 天气");
  assert.equal(detailOf({ how: "search" }), "");
  const urls = ["https://www.hltv.org/team/1", "https://hltv.org/x", "https://zhuanlan.zhihu.com/p/1"];
  assert.equal(detailOf({ how: "read", what: urls }), "hltv.org、zhuanlan.zhihu.com");
  assert.equal(detailOf({ how: "link", what: ["不是网址"] }), "不是网址");
  assert.equal(detailOf({ how: "look", note: "这个模型看不了图" }), "这个模型看不了图");
});

test("steps taken together say what each was about, the one it is at first", () => {
  const steps = ["甲", "乙", "丙", "甲"].map((what) => ({ how: "search", what: [what] }));
  assert.equal(aboutAll(steps, steps[3]), "甲 · 丙 · 乙");
  assert.equal(aboutAll(steps, steps[1]), "乙 · 甲 · 丙");
  assert.equal(aboutAll([{ how: "look" }, { how: "look" }], { how: "look" }), "");
});

test("a search that is over says how many pages it found, if that is known", () => {
  assert.equal(foundOf({ how: "search", state: "done", found: [1, 2, 3] }), "3 个网页");
  assert.equal(foundOf({ how: "search", state: "done" }), "");
  assert.equal(foundOf({ how: "search", state: "busy", found: [1] }), "");
  assert.equal(foundOf({ how: "read", state: "done", found: [1] }), "");
});

test("how long it took", () => {
  assert.equal(took(200), "1 秒");
  assert.equal(took(12_400), "12 秒");
  assert.equal(took(59_700), "1 分钟");
  assert.equal(took(65_000), "1 分 5 秒");
  assert.equal(took(120_000), "2 分钟");
});

test("the tries told under an error are those of the request that went wrong", () => {
  // Tried again until it gave up.
  assert.equal(triedLast([{ how: "retry", n: 3, of: 3, state: "busy" }]), 3);
  // The last try said something before it went wrong: its step was passed by then.
  assert.equal(triedLast([{ how: "search" }, { how: "retry", n: 2, of: 3, state: "done" }]), 2);
  // Tried again and it went through; what went wrong later wasn't tried again.
  assert.equal(triedLast([{ how: "retry", n: 1, of: 3, state: "done" }, { how: "recall" }, { how: "round" }]), undefined);
  assert.equal(triedLast([]), undefined);
});

test("steps taken together stand as one", () => {
  const of = (...states) => states.map((state) => ({ how: "search", state }));
  assert.equal(stateOf(of("done", "busy")), "busy");
  assert.equal(stateOf(of("fail", "done")), "done");
  assert.equal(stateOf(of("fail", "fail")), "fail");
  assert.deepEqual(countOf(of("done", "fail", "done")), ["3 次", "，1 次没成"]);
  assert.deepEqual(countOf(of("done", "done")), ["2 次", ""]);
  assert.deepEqual(countOf(of("fail", "fail")), ["2 次", ""]);
});

const states = (steps) => steps.map((s) => `${s.how}:${s.state}`);

test("a step begins busy, and ends those that don't say when they're over", () => {
  const steps = [];
  addStepTo(steps, "look");
  addStepTo(steps, "search", ["猫"], 12, 1);
  assert.deepEqual(steps[1], { how: "search", what: ["猫"], at: 12, trip: 1, state: "busy" });
  addStepTo(steps, "read", [], 12, 2);
  // A look says nothing when it's over; a search does.
  assert.deepEqual(states(steps), ["look:done", "search:busy", "read:busy"]);
  // A round is done as it comes, and ends nothing.
  addStepTo(steps, "recall");
  addStepTo(steps, "round");
  assert.deepEqual(states(steps).slice(3), ["recall:busy", "round:done"]);
  passSteps(steps);
  assert.deepEqual(states(steps), ["look:done", "search:busy", "read:busy", "recall:done", "round:done"]);
  assert.equal(outOn(steps, "search", 1), steps[1]);
  assert.equal(outOn(steps, "search", 2), undefined);
  assert.equal(outOn(steps, "read", 2), steps[2]);
});

test("a reply over: what was under way came to nothing, and an unkept shortening goes", () => {
  const steps = [];
  addStepTo(steps, "shorten");
  addStepTo(steps, "file");
  addStepTo(steps, "search", [], 0, 1);
  endSteps(steps);
  assert.deepEqual(states(steps), ["file:done", "search:fail"]);
  const kept = [];
  addStepTo(kept, "shorten");
  shortening(kept).kept = true;
  dropShortening(kept);
  assert.equal(kept.length, 1);
});

test("a look comes to nothing, or every one does where the model can't see", () => {
  const steps = [
    { how: "look", state: "done" },
    { how: "look", state: "busy" },
    { how: "file", state: "busy" },
  ];
  failLooks(steps, false);
  assert.deepEqual(states(steps), ["look:done", "look:fail", "file:busy"]);
  assert.equal(steps[1].note, undefined);
  failLooks(steps, true);
  assert.deepEqual(states(steps), ["look:fail", "look:fail", "file:busy"]);
  assert.equal(steps[0].note, "这个模型看不了图");
});

test("trying again goes on one step while its tries count up", () => {
  const steps = [];
  assert.ok(!retryGoesOn(steps, 1));
  addStepTo(steps, "retry");
  retried(steps[0], { n: 1, of: 3, why: "429", secs: 2 }, "太忙了");
  assert.deepEqual(steps[0].tries, [{ n: 1, why: "429", secs: 2 }]);
  assert.ok(retryGoesOn(steps, 2));
  retried(steps[0], { n: 2, of: 3, why: "500", secs: 4 }, "出错了");
  assert.deepEqual([steps[0].n, steps[0].of, steps[0].what, steps[0].tries.length, steps[0].state], [2, 3, ["出错了"], 2, "busy"]);
  // Counting from 1 again, it is another request's: a step of its own.
  assert.ok(!retryGoesOn(steps, 1));
  addStepTo(steps, "round");
  assert.ok(!retryGoesOn(steps, 3));
});

test("handing work to Claude ends as it went", () => {
  const done = { how: "claude", state: "busy" };
  settleClaude(done, "claude", "桌面版", undefined);
  assert.deepEqual(done, { how: "claude", state: "done", what: ["桌面版"] });
  const no = { how: "open", state: "busy" };
  settleClaude(no, "claude-no", undefined, undefined);
  assert.deepEqual(no, { how: "open", state: "fail", note: "你说先不了" });
  const failed = { how: "claude", state: "busy" };
  settleClaude(failed, "claude-fail", undefined, "找不到 Claude");
  assert.equal(failed.note, "找不到 Claude");
});
