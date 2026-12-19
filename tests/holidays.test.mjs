// The holidays the pet keeps (ui/anims.js, holidaysOn). Run with `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";

// anims.js is a plain script that puts its globals on `window`.
globalThis.window = globalThis;
vm.runInThisContext(fs.readFileSync(new URL("../ui/anims.js", import.meta.url), "utf8"));

/** The names of the holidays on the days of `year`. */
function namesIn(year) {
  const names = new Set();
  for (let d = new Date(year, 0, 1); d.getFullYear() === year; d.setDate(d.getDate() + 1)) {
    for (const h of holidaysOn(new Date(d), "")) names.add(h.name);
  }
  return names;
}

// The lunar festivals come from a table: it must reach a couple of years ahead, or they
// quietly stop coming.
test("the lunar festivals are known for this year and the next two", () => {
  const year = new Date().getFullYear();
  for (const y of [year, year + 1, year + 2]) {
    const names = namesIn(y);
    for (const name of ["春节", "元宵节", "端午节", "七夕", "中秋节"]) assert.ok(names.has(name), `${name} ${y}：ui/anims.js 的 LUNAR_DATES 该补上这一年了`);
  }
});

test("a birthday is a holiday of its own", () => {
  assert.deepEqual(
    holidaysOn(new Date(2027, 4, 3), "05-03").map((h) => h.name),
    ["生日"],
  );
});
