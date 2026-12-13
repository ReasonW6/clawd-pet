// What went wrong with a reply, explained (ui/trouble.js). Run with `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";

const { tell, report } = await import("../ui/trouble.js");

test("what the provider said is told in words, and kept as it was", () => {
  const t = tell("服务商那边出错了（504）。服务商说：error code: 504");
  assert.equal(t.title, "服务商等模型等超时了");
  assert.equal(t.code, "504");
  assert.equal(t.said, "error code: 504");
  assert.equal(tell("回复到一半断了。服务商说：The operation was aborted").title, "服务商中途掐断了");
  assert.equal(tell("服务商那边出错了（502）。服务商说：Provider returned error").title, "服务商背后的模型出错了");
  assert.equal(tell("服务商那边出错了（500）").title, "服务商那边出错了");
});

test("what it has no kind for is told as the pet put it", () => {
  const t = tell("密钥不对。去设置里看看");
  assert.deepEqual([t.title, t.what, t.said, t.code], ["密钥不对", "去设置里看看", "", ""]);
});

test("the tries are copied one to a line", () => {
  assert.equal(
    report([
      { n: 1, why: "甲", secs: 57 },
      { n: 2, why: "乙" },
    ]),
    "第 1 次出错（等了 57 秒）：甲\n第 2 次出错：乙",
  );
});
