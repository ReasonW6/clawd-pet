// What a reply does on its way, in words and drawings (ui/steps.js). Run with `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";

const { art, drawings, headWords, rowWords, detailOf, aboutAll, foundOf, took, triedLast, stateOf, countOf } = await import("../ui/steps.js");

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
