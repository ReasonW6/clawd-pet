// The parts of the chat's prompt the user can rewrite, and telling when a default changed
// under a rewrite (ui/prompt-parts.js). Run with `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";

const { promptHash, keptPart, stalePart, syncBases } = await import("../ui/prompt-parts.js");

test("a default's hash is FNV-1a over its characters", () => {
  // The FNV-1a test vectors, which are one byte a character.
  assert.equal(promptHash(""), "811c9dc5");
  assert.equal(promptHash("a"), "e40c292c");
  assert.equal(promptHash("foobar"), "bf9cf968");
  // Past ASCII, a character at a time, by its code point: kept hashes stay the same.
  assert.equal(promptHash("你好"), promptHash("你好"));
  assert.notEqual(promptHash("你好"), promptHash("你"));
  assert.notEqual(promptHash("🐱"), promptHash("\ud83d"));
  assert.match(promptHash("一段很长的默认提示词".repeat(50)), /^[0-9a-f]{8}$/);
});

test("the tool notes and the instructions go out either way", () => {
  assert.ok(keptPart({ group: "工具说明", key: "web" }));
  assert.ok(keptPart({ group: "其他", key: "instructions" }));
  assert.ok(!keptPart({ group: "其他", key: "hintChat" }));
});

test("a rewrite is stale once the default it was made against changed", () => {
  const part = { key: "hintChat", text: "新的默认" };
  assert.ok(!stalePart({}, {}, part));
  assert.ok(stalePart({ hintChat: "改过的" }, { hintChat: promptHash("旧的默认") }, part));
  assert.ok(!stalePart({ hintChat: "改过的" }, { hintChat: promptHash("新的默认") }, part));
});

test("each rewrite keeps the hash of its default, and only while it is there", () => {
  const parts = [
    { key: "a", text: "A" },
    { key: "b", text: "B" },
  ];
  // A rewrite from before hashes were kept was made against the default of the time; one
  // gone takes its hash along; one of a part no longer sent keeps its own.
  const bases = { b: "keep", gone: "x", old: "y" };
  const prompts = { a: "1", b: "2", old: "3" };
  assert.equal(syncBases(prompts, bases, parts), true);
  assert.deepEqual(bases, { b: "keep", old: "y", a: promptHash("A") });
  assert.equal(syncBases(prompts, bases, parts), false);
});
