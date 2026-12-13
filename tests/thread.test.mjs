// Turns of the AI chat, looking back through them and editing an earlier message
// (ui/thread.js). Run with `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";

const { turnsOf, stepTurn, cutAt, trimCount, replyKept, boxHolds, wheelHolds, settledText, replyText, fixInSettings, partsOf, answerIn } = await import("../ui/thread.js");

const asks = (m) => m.kind === "me";
const me = (n) => ({ kind: "me", n });
const ai = (n) => ({ kind: "ai", n });
const names = (turns) => turns.map((t) => t.map((m) => `${m.kind}${m.n}`).join(" "));

test("questions pair up with their replies, and an opener stands alone", () => {
  assert.deepEqual(names(turnsOf([ai(0), me(1), ai(1), me(2), ai(2)], asks)), ["ai0", "me1 ai1", "me2 ai2"]);
  assert.deepEqual(names(turnsOf([me(1), ai(1), me(2)], asks)), ["me1 ai1", "me2"]);
  assert.deepEqual(turnsOf([], asks), []);
});

test("stepping back from the chat as it goes shows the last turn, unless it's all on show already", () => {
  assert.equal(stepTurn(null, -1, 3, false), 2);
  assert.equal(stepTurn(null, -1, 3, true), 1);
  assert.equal(stepTurn(null, -1, 1, true), undefined);
  assert.equal(stepTurn(null, -1, 0, false), undefined);
  assert.equal(stepTurn(null, 1, 3, false), undefined);
});

test("stepping on past the last turn goes back to following the chat", () => {
  assert.equal(stepTurn(0, 1, 3, false), 1);
  assert.equal(stepTurn(2, 1, 3, false), null);
  // The last turn is what following shows: no stop on it in between.
  assert.equal(stepTurn(1, 1, 3, true), null);
  assert.equal(stepTurn(0, -1, 3, false), undefined);
  assert.equal(stepTurn(2, -1, 3, false), 1);
});

test("an edit cuts the chat back to before the message", () => {
  const items = [me(1), ai(1), me(2), ai(2), me(3), ai(3)];
  const list = items.map((m) => ({ m }));
  items.forEach((m, i) => (m.said = list[i]));
  assert.deepEqual(cutAt(list, items, 2, "said"), list.slice(0, 2));
  assert.deepEqual(cutAt(list, items, 0, "said"), []);
});

test("an unanswered question has no entry: the cut goes by the next one", () => {
  const items = [me(1), ai(1), me(2), ai(2), me(3), ai(3)];
  const list = [{}, {}, {}, {}];
  [items[0].said, items[1].said, items[4].said, items[5].said] = list;
  assert.deepEqual(cutAt(list, items, 2, "said"), list.slice(0, 2));
  // The last question, unanswered: nothing after it to cut.
  assert.deepEqual(cutAt(list.slice(0, 2), items.slice(0, 4), 2, "said"), list.slice(0, 2));
});

test("entries cut off the front, or folded into a summary, leave nothing before the message", () => {
  const items = [me(1), ai(1), me(2), ai(2), me(3), ai(3)];
  const list = [{}, {}];
  [items[4].said, items[5].said] = list;
  assert.deepEqual(cutAt(list, items, 0, "said"), []);
  assert.deepEqual(cutAt(list, items, 4, "said"), []);
  // Shortened while answering the third question: what came before it is a summary.
  const short = [{ role: "user" }, { role: "assistant" }, { role: "user" }];
  items[4].said = short[2];
  items[5].said = undefined;
  assert.deepEqual(cutAt(short, items, 4, "said", 3), short.slice(0, 2));
  assert.deepEqual(cutAt(short, items, 2, "said", 3), []);
});

test("a long chat lets go of its oldest turns whole", () => {
  const items = [ai(0), me(1), ai(1), me(2), ai(2), me(3), ai(3)];
  assert.equal(trimCount(items, asks, 7), 0);
  assert.equal(trimCount(items, asks, 6), 1); // the opener alone
  assert.equal(trimCount(items, asks, 5), 3); // and a question with its reply, never half of it
  assert.equal(trimCount(items, asks, 4), 3);
  assert.equal(trimCount(items, asks, 3), 5);
  assert.equal(trimCount([], asks, 0), 0);
});

test("only a reply that answered goes on as said: not one stopped halfway", () => {
  assert.equal(replyKept({ full: "好的" }), true);
  assert.equal(replyKept({ full: "  " }), false);
  assert.equal(replyKept({ full: "x", error: "没有密钥" }), false);
  assert.equal(replyKept({ full: "x", refused: true }), false);
  // Stopped for an edit, what came may be the model thinking, unmarked till it ends.
  assert.equal(replyKept({ full: "用户想问…", stopped: true }), false);
});

test("a message being edited holds the chat open only once changed, or with the pet focused", () => {
  const box = (value, words) => ({ input: { value }, words });
  const edit = box("原来的话", "原来的话");
  assert.equal(boxHolds(edit, edit, false), false); // clicked edit and went away
  assert.equal(boxHolds(edit, edit, true), true);
  const changed = box("改过的话", "原来的话");
  assert.equal(boxHolds(changed, changed, false), true);
  const next = box("", undefined);
  assert.equal(boxHolds(next, null, false), false);
  assert.equal(boxHolds(box("在打字", undefined), null, false), true);
  assert.equal(boxHolds(null, null, true), false);
});

test("a touchpad's coast keeps the wheel resting, a mouse wheel or a slow slide doesn't", () => {
  // A hard flick: big turns at first, dying away.
  const coast = [140, 120, 96, 70, 44, 25, 12, 5, 2, 1, 1];
  assert.ok(coast.slice(1).every((dy, i) => wheelHolds(dy, coast[i])));
  assert.equal(wheelHolds(-30, -40), true);
  // A mouse wheel's notches, all the same.
  assert.equal(wheelHolds(100, 100), false);
  // A finger sliding on slowly: a bigger turn ends it.
  assert.equal(wheelHolds(9, 7), false);
  // The other way, or nothing.
  assert.equal(wheelHolds(-5, 20), false);
  assert.equal(wheelHolds(0, 20), false);
});

test("a reply coming in doesn't show its Markdown half-written", () => {
  assert.equal(settledText("天气看这里：[中国天气"), "天气看这里：");
  assert.equal(settledText("天气看这里：[中国天气网]"), "天气看这里：");
  assert.equal(settledText("天气看这里：[中国天气网](http://www.wea"), "天气看这里：");
  assert.equal(settledText("天气看这里：[中国天气网](http://www.weather.com.cn)"), "天气看这里：[中国天气网](http://www.weather.com.cn)");
  assert.equal(settledText("这是**重点"), "这是重点");
  assert.equal(settledText("这是**重点**，还有 `npm i"), "这是**重点**，还有 npm i");
  // Only the last line: an earlier one stays as it was written.
  assert.equal(settledText("[脚注]\n接着"), "[脚注]\n接着");
  // Inside a code block still open, as it comes.
  assert.equal(settledText("```js\nconst a = b[i"), "```js\nconst a = b[i");
  assert.equal(settledText("```js\nx\n```\n见 [链"), "```js\nx\n```\n见 ");
  // Marks inside code count for nothing, whether the code has closed or not.
  assert.equal(settledText("传 `**kwargs`"), "传 `**kwargs`");
  assert.equal(settledText("传 `**kwargs"), "传 **kwargs");
  assert.equal(settledText("取 `a[0]` 和 `b[i"), "取 `a[0]` 和 b[i");
  // A run of "*" goes as one: no stray "*" from "***".
  assert.equal(settledText("***注意"), "注意");
  assert.equal(settledText("***注意***"), "***注意***");
  assert.equal(settledText("**粗**和**加"), "**粗**和加");
  // A link's title, still coming.
  assert.equal(settledText("见 [文档](https://a.cn \"说明"), "见 ");
  // A fence inside a list item, indented further, is a fence all the same.
  assert.equal(settledText("1. 例子：\n    ```py\n    x = a[i"), "1. 例子：\n    ```py\n    x = a[i");
  // "```npm i```" is code within a line, not a fence.
  assert.equal(settledText("```npm i```\n见 [链"), "```npm i```\n见 ");
  // Outside a list, a fence indented 4 spaces or more isn't one, as in markdown.js.
  assert.equal(settledText("    ```\n见 [链"), "    ```\n见 ");
  assert.equal(settledText("- 例子：\n\n  ```\n  x[i"), "- 例子：\n\n  ```\n  x[i");
  assert.equal(settledText("- ```sh\n  ls [a"), "- ```sh\n  ls [a");
  assert.equal(settledText("- 例子\n\n```\nx\n```\n见 [链"), "- 例子\n\n```\nx\n```\n见 ");
  // Two blank lines end a list, and "* * *" is a rule, not an item.
  assert.equal(settledText("- a\n\n\n    ```\n见 [链"), "- a\n\n\n    ```\n见 ");
  assert.equal(settledText("* * *\n     ```\n见 [链"), "* * *\n     ```\n见 ");
  // Its closing fence, as it is.
  assert.equal(settledText("```\nx\n```"), "```\nx\n```");
  // A face's "`" is no code (markdown.js has it so): what comes after it settles as ever.
  assert.equal(settledText("好的 (´・ω・`) 见 [链"), "好的 (´・ω・`) 见 ");
  assert.equal(settledText("(´・ω・`) **注意"), "(´・ω・`) 注意");
  assert.equal(settledText("(´・ω・`)ノ **好"), "(´・ω・`)ノ 好");
  // But in "（`ログ`）" it closes code.
  assert.equal(settledText("看（`ログ`） [链"), "看（`ログ`） ");
  assert.equal(settledText("看（`a[0"), "看（a[0");
});

test("a reply is drawn whole once it has ended and been typed out", () => {
  const r = { shown: "引用见 [1]", buffer: "", ended: false };
  assert.equal(replyText(r), "引用见 ");
  r.buffer = "";
  r.ended = true;
  assert.equal(replyText(r), "引用见 [1]");
  // Ended, with more still to type out.
  assert.equal(replyText({ shown: "见 [1", buffer: "]", ended: true }), "见 ");
});

test("only the errors the settings can fix send the user there", () => {
  assert.ok(fixInSettings("先在设置里填上 API 密钥吧～"));
  assert.ok(fixInSettings("API 密钥不对，或者没有权限（401）"));
  assert.ok(!fixInSettings("连不上服务器，看看网络或代理？"));
  assert.ok(!fixInSettings("服务商那边出错了（503）"));
  assert.ok(!fixInSettings(null));
  // Topping up is done with the provider.
  assert.ok(!fixInSettings("余额不足（402）"));
  // What the provider said counts for nothing, only the pet's own words before it.
  assert.ok(!fixInSettings("服务商那边出错了（500）。服务商说：请检查设置和密钥"));
  assert.ok(fixInSettings("找不到这个模型（400）。服务商说：The model `x` does not exist"));
  assert.ok(fixInSettings("请求被拒绝了（400）。可能是这个模型不支持这档推理：在设置的「AI 聊天 › 服务商与模型」里换一档，或者选「默认」。服务商说：bad"));
  assert.ok(!fixInSettings("出错了。服务商说：invalid api key in settings"));
});

// A reply's pieces as one line: its words, and [how] for a step.
const laid = (text, steps) => partsOf(text, steps).map((p) => p.text?.trim() ?? `[${p.step.how}]`);

test("steps show where they came among the words", () => {
  const full = "我查一下\n再查查\n查到了";
  const steps = [
    { how: "search", at: 4 },
    { how: "round", at: 4 },
    { how: "search", at: 8 },
    { how: "read", at: 8 },
    { how: "round", at: 8 },
  ];
  assert.deepEqual(laid(full, steps), ["我查一下", "[search]", "再查查", "[search]", "[read]", "查到了"]);
  // Typed out only so far: what comes further on isn't there yet.
  assert.deepEqual(laid("我查", steps), ["我查"]);
  assert.deepEqual(laid("我查一下", steps), ["我查一下", "[search]"]);
  assert.deepEqual(laid("", [{ how: "look", at: 0 }]), ["[look]"]);
  // Blank lines between rounds are no words.
  assert.deepEqual(laid("好\n\n", [{ how: "search", at: 1 }]), ["好", "[search]"]);
});

test("a piece of text keeps its key as more comes in", () => {
  const steps = [{ how: "search", at: 2 }];
  const key = (text) => partsOf(text, steps).findLast((p) => p.text).key;
  assert.equal(key("好的答"), key("好的答案是"));
  assert.notEqual(key("好的"), key("好的答"));
});

test("the answer is the last thing said; until it is over, only with no step after it", () => {
  const answer = (text, steps, ended) => {
    const parts = partsOf(text, steps);
    return parts[answerIn(parts, ended)]?.text;
  };
  const search = [{ how: "search", at: 4 }];
  assert.equal(answer("我查一下", search, false), undefined);
  assert.equal(answer("我查一下查到了", search, false), "查到了");
  assert.equal(answer("我查一下查到了", search, true), "查到了");
  // Nothing said after the step: what came before it is all there is.
  assert.equal(answer("我查一下", search, true), "我查一下");
  assert.equal(answer("", [{ how: "look", at: 0 }], true), undefined);
  // Tools that ran with nothing to show for it still part what was said around them.
  assert.equal(answer("我查一下没查到", [{ how: "round", at: 4 }], true), "没查到");
});
