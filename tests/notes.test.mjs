// The memory's notes as the settings page shows them (ui/notes.js). The path a new note gets
// has to be the one src-tauri/src/memory.rs `note_path` keeps it under. Run with `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";

const { PORTRAIT, NOTE_KINDS, LINE_MAX, NAME_MAX, kindOf, noteName, whereName, aboutOf, newNotePath, longLine, updatedAgo } = await import("../ui/notes.js");

test("a new note's path is the one memory.rs `note_path` makes of it", () => {
  // What note_path gives for "<kind>/<name>", the name as typed: worked out by running that
  // function on them once. memory.rs has no such table, so a change there isn't caught here;
  // change both together.
  const cases = [
    ["作息", "作息"],
    ["  小林  ", "小林"],
    ["a/b\\c／d", "abcd"],
    ["时间：早上", "时间早上"],
    ["x:y", "xy"],
    ["名字「」", "名字"],
    ["名字**", "名字"],
    ["`代码`", "`代码"],
    ["<人名>", "<人名"],
    ["tab\there", "tabhere"],
    ["nl\nx", "nlx"],
    ["\u0085c1", "c1"],
    ["一二三四五六七八九十甲乙丙", "一二三四五六七八九十甲乙"],
    ["一二三四五六七八九十甲 乙", "一二三四五六七八九十甲"],
    ["🐱猫猫", "🐱猫猫"],
  ];
  for (const kind of NOTE_KINDS.filter((k) => k.many).map((k) => k.path)) {
    for (const [typed, name] of cases) assert.equal(newNotePath(kind, typed), `${kind}/${name}`, JSON.stringify(typed));
  }
  // Nothing left of the name: no new note (memory.rs would file it under 其他).
  assert.equal(newNotePath("习惯", "  "), "");
  assert.equal(newNotePath("习惯", "："), "");
  assert.equal(NAME_MAX, 12);
});

test("a note's kind, name and where it is listed", () => {
  assert.equal(kindOf("习惯/作息").name, "习惯和喜好");
  assert.equal(kindOf("关于用户").name, "关于你");
  assert.equal(kindOf(PORTRAIT).name, "它眼里的你");
  assert.equal(kindOf("习惯"), undefined);
  assert.equal(kindOf("别的"), undefined);
  assert.equal(noteName("关于用户"), "关于你");
  assert.equal(noteName("人/小林"), "小林");
  assert.equal(noteName("人/其他"), "其他身边的人");
  assert.equal(noteName("别的"), "别的");
  assert.equal(whereName("习惯/作息"), "主题 › 作息");
  assert.equal(whereName("在忙/考研"), "在忙的事 › 考研");
  assert.equal(whereName("偏好"), "你 › 偏好");
  assert.equal(whereName("别的/x"), "x");
});

test("what a note is about is said to the user, not as the model is told it", () => {
  assert.equal(aboutOf({ path: "关于用户", about: "用户是谁、做什么" }), "你是谁、做什么");
  assert.equal(aboutOf({ path: "关于用户", about: "自己写的" }), "自己写的");
  assert.equal(aboutOf({ path: "习惯/作息", about: "" }), "");
});

test("a line too long to keep is found while it is written", () => {
  assert.equal(longLine("短\n也短"), -1);
  assert.equal(longLine(`短\n${"字".repeat(LINE_MAX)}`), -1);
  assert.equal(longLine(`短\n${"字".repeat(LINE_MAX + 1)}\n${"字".repeat(LINE_MAX + 1)}`), 1);
  // Spaces round a line don't count; characters do, not UTF-16 units.
  assert.equal(longLine(`  ${"字".repeat(LINE_MAX)}  `), -1);
  assert.equal(longLine("🐱".repeat(LINE_MAX)), -1);
});

test("when a note changed is said in days lately, else as the day", () => {
  assert.equal(updatedAgo("2026-12-19", "2026-12-19"), "更新于 今天");
  assert.equal(updatedAgo("2026-12-20", "2026-12-19"), "更新于 今天");
  assert.equal(updatedAgo("2026-12-18", "2026-12-19"), "更新于 昨天");
  assert.equal(updatedAgo("2026-12-13", "2026-12-19"), "更新于 6 天前");
  assert.equal(updatedAgo("2026-12-12", "2026-12-19"), "更新于 2026年12月12日");
  assert.equal(updatedAgo("不是日子", "2026-12-19"), "");
});
