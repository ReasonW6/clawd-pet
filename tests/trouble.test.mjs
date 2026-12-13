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

test("a request turned down goes by what the pet said to change", () => {
  const reasoning = tell("请求被拒绝了（400）。可能是这个模型不支持这档推理，去设置里换一档。服务商说：Provider returned error");
  assert.deepEqual([reasoning.title, reasoning.code], ["请求被拒绝了（400）", "400"]);
  assert.match(reasoning.what, /推理/);
  assert.equal(reasoning.said, "Provider returned error");
  // A number in what it said is no status.
  const limit = tell("请求被拒绝了（400）。服务商说：max_tokens must be <= 512");
  assert.deepEqual([limit.title, limit.code], ["请求被拒绝了（400）", "400"]);
  assert.equal(tell("找不到这个模型（400）。服务商说：No allowed providers are available").title, "找不到这个模型（400）");
  // Waiting too long and asking too often aren't fixed in the settings.
  assert.equal(tell("请求太频繁了（429）。服务商说：Rate limit exceeded").title, "请求太频繁");
  assert.equal(tell("请求被拒绝了。服务商说：status: 503 overloaded").code, "503");
});

test("with nothing from the provider, nothing is shown as what it said", () => {
  const t = tell("等了半天没回音，网络可能不太好");
  assert.deepEqual([t.title, t.said], ["等太久没有回音", ""]);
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
  assert.equal(report([{ n: 1, why: "甲" }, { n: 0, why: "丙" }]), "第 1 次出错：甲\n最后一次出错：丙");
});
