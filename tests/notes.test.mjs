// The memory's notes as the settings page shows them (ui/notes.js). The path a new note gets
// has to be the one src-tauri/src/memory.rs `note_path` keeps it under. Run with `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";

const { PORTRAIT, NOTE_KINDS, LINE_MAX, NAME_MAX, kindOf, noteName, whereName, aboutOf, newNotePath, longLine, updatedAgo, tidiedText, madeText, linesIn } = await import("../ui/notes.js");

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

test("when the notes were last put in order is said to the second, or as the day before that was kept", () => {
  const now = new Date(2026, 11, 19, 10, 0);
  const at = (...a) => new Date(...a).getTime();
  assert.equal(tidiedText({ lastTidied: at(2026, 11, 19, 8, 4, 5) }, now), "上次整理：今天 08:04:05");
  assert.equal(tidiedText({ lastTidied: at(2026, 11, 18, 23, 59, 59) }, now), "上次整理：昨天 23:59:59");
  assert.equal(tidiedText({ lastTidied: at(2026, 10, 30, 7, 0, 0) }, now), "上次整理：2026年11月30日 07:00:00");
  // Across the new year, yesterday is still yesterday.
  assert.equal(tidiedText({ lastTidied: at(2026, 11, 31, 22, 0, 0) }, new Date(2027, 0, 1, 9)), "上次整理：昨天 22:00:00");
  assert.equal(tidiedText({ lastTidied: 0, lastDream: "2026-12-01" }, now), "上次整理：2026年12月1日");
  assert.equal(tidiedText({}, now), "还没整理过");
});

test("what a change asked for in words made is said in words", () => {
  assert.equal(madeText(null), "");
  assert.equal(madeText({ added: 0, changed: 0, dropped: 0, about: 0 }), "");
  assert.equal(madeText({ added: 2 }), "加了 2 行");
  assert.equal(madeText({ added: 1, changed: 3, dropped: 1, about: 2 }), "加了 1 行、改了 3 行、删了 1 行、改了 2 条摘要");
});

test("the lines written in a box are its non-empty ones, trimmed", () => {
  assert.deepEqual(linesIn(""), []);
  assert.deepEqual(linesIn("  一  \n\n 二\n   \n三"), ["一", "二", "三"]);
});
