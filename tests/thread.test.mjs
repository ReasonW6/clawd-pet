// Turns of the AI chat, looking back through them and editing an earlier message
// (ui/thread.js). Run with `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";

const { turnsOf, cutAt, putShorter, foldedAfter, trimCount, replyKept, brokeOff, replyFate, unsay, boxHolds, keepPlace, wheelStop, settledText, replyText, fixInSettings, grouped, partsOf, answerIn, quotesOf, tidy } = await import("../ui/thread.js");

const asks = (m) => m.kind === "me";
const me = (n) => ({ kind: "me", n });
const ai = (n) => ({ kind: "ai", n });
const names = (turns) => turns.map((t) => t.map((m) => `${m.kind}${m.n}`).join(" "));

test("questions pair up with their replies, and an opener stands alone", () => {
  assert.deepEqual(names(turnsOf([ai(0), me(1), ai(1), me(2), ai(2)], asks)), ["ai0", "me1 ai1", "me2 ai2"]);
  assert.deepEqual(names(turnsOf([me(1), ai(1), me(2)], asks)), ["me1 ai1", "me2"]);
  assert.deepEqual(turnsOf([], asks), []);
});

/** Bubbles `[name, height]`, newest first, as they lie along the chat, 10 px apart; with a
 *  third, how far down the bubble the answer in it starts. */
function strip(below, ...bubbles) {
  let at = 0;
  return bubbles.map(([m, h, down]) => {
    const s = { m, near: at, far: at + h };
    if (down !== undefined) s.seam = below ? s.near + down : s.far - down;
    at = s.far + 10;
    return s;
  });
}

test("a reply still coming in doesn't move what is being read further back", () => {
  const was = strip(false, ["reply", 200], ["asked", 40], ["older", 300]);
  const is = strip(false, ["reply", 260], ["asked", 40], ["older", 300]);
  // Reading the older one, or the start of the reply itself: both lie 60 px further on.
  assert.equal(keepPlace(was, is, 260, 150, false), 320);
  assert.equal(keepPlace(was, is, 20, 150, false), 80);
  // Below the pet the reply grows away from it: only what comes after it moves.
  assert.equal(keepPlace(was, is, 260, 150, true), 320);
  assert.equal(keepPlace(was, is, 20, 150, true), 20);
});

test("what opens up or folds under the line at the top of the view doesn't move that", () => {
  // The question at the top of the view, the reply under it opening up its steps.
  const was = strip(false, ["reply", 100], ["asked", 40], ["older", 300]);
  const is = strip(false, ["reply", 180], ["asked", 40], ["older", 300]);
  assert.equal(keepPlace(was, is, 0, 145, false), 80);
});

test("a reply folding up over the answer being read keeps the answer in place", () => {
  // 300 px of steps above a 400 px answer fold away, and a 20 px button comes under it.
  for (const below of [false, true]) {
    const was = strip(below, ["reply", 730, 320], ["asked", 40]);
    const is = strip(below, ["reply", 450, 20], ["asked", 40]);
    const back = below ? 400 : 180;
    const on = (s, at) => s[0].seam - at;
    assert.equal(on(is, keepPlace(was, is, back, 150, below, "reply")), on(was, back));
    // With the top of the bubble in view, that is what stays.
    const top = below ? 0 : 620;
    const edge = (s, at) => (below ? s[0].near : s[0].far) - at;
    assert.equal(edge(is, keepPlace(was, is, top, 150, below, "reply")), edge(was, top));
  }
});

test("the wheel stops at the end of a long reply's own words, not on the way into them", () => {
  // A view of 200 px: the newest reply and an older one don't fit in it.
  const spans = strip(false, ["reply", 500], ["asked", 40], ["older", 300], ["first", 40]).map((s) => ({ ...s, extra: Math.max(0, s.far - s.near - 200) }));
  const [reply, , older] = spans;
  // Further back: through the words of the reply up to its top, and on from there.
  assert.equal(wheelStop(spans, 0, 100), null);
  assert.equal(wheelStop(spans, 250, 100), 300);
  assert.equal(wheelStop(spans, 300, 100), 300);
  assert.equal(wheelStop(spans, 340, 100), null);
  // Into the older one without a stop, and to its top at most, however far it was turned.
  assert.equal(wheelStop(spans, older.near - 20, 60), null);
  assert.equal(wheelStop(spans, older.near - 20, 500), older.near + older.extra);
  // On towards the newest: the stops are where each reply ends.
  assert.equal(wheelStop(spans, older.near + older.extra + 50, -80), null);
  assert.equal(wheelStop(spans, older.near + 30, -80), older.near);
  assert.equal(wheelStop(spans, older.near, -80), older.near);
  assert.equal(wheelStop(spans, 50, -80), reply.near);
});

test("with nothing left to go by, the view stays as far back as it was", () => {
  const was = strip(false, ["reply", 100]);
  assert.equal(keepPlace(was, strip(false, ["other", 100]), 30, 150, false), 30);
  assert.equal(keepPlace([], was, 30, 150, false), 30);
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

test("a chat put shorter keeps its latest messages as the bubbles know them", () => {
  const list = ["一", "二", "三", "四", "五"].map((text) => ({ text, tail: "" }));
  const items = list.map((said) => ({ said }));
  const summary = [{ text: "太长了", short: true }, { text: "要点", short: true }];
  const now = putShorter(list, [...summary, { text: "四", tail: "" }, { text: "五", tail: "（9:00）" }], 2);
  assert.deepEqual(now.map((h) => h.text), ["太长了", "要点", "四", "五"]);
  assert.ok(now[2] === items[3].said && now[3] === items[4].said);
  assert.equal(items[4].said.tail, "（9:00）");
  // An edit of one of those goes back to just before it, and of one before them, to the start.
  assert.deepEqual(cutAt(now, items, 4, "said", 2), now.slice(0, 3));
  assert.deepEqual(cutAt(now, items, 1, "said", 2), []);
  // One of them put shorter where it is: all of them stay.
  const same = putShorter(list, list.map((h, i) => (i ? { ...h } : { text: "短的", short: true })), 5);
  assert.ok(same.every((h, i) => h === list[i]) && list[0].text === "短的");
});

test("the bubbles that went into a summary are those before the first the chat still has", () => {
  const list = ["一", "二", "三", "四", "五"].map((text) => ({ text }));
  const items = [{}, ...list.map((said) => ({ said }))]; // the pet opened with the first
  const summary = [{ text: "太长了", short: true }, { text: "要点", short: true }];
  let now = putShorter(list, [...summary, { text: "四" }, { text: "五" }], 2);
  assert.equal(foldedAfter(items, now, 2), 3);
  // Put shorter again, the earlier summary with it: further on, never back.
  now = putShorter(now, [...summary.map((h) => ({ ...h })), { text: "五" }], 1);
  assert.equal(foldedAfter(items, now, 1, 3), 4);
  assert.equal(foldedAfter(items, now, 3, 4), 4);
  // One message put shorter where it is: the chat keeps all of it, nothing more is folded.
  const same = putShorter(list, list.map((h) => ({ ...h })), 5);
  assert.equal(foldedAfter(items, same, 5), 0);
  assert.equal(foldedAfter(items.slice(1), same, 5), -1);
  // Its oldest bubbles let go of (trimCount): only those still on show count.
  const short = putShorter(list, [...summary, { text: "四" }, { text: "五" }], 2);
  assert.equal(foldedAfter(items.slice(3), short, 2), 0);
  assert.equal(foldedAfter(items.slice(4), short, 2), -1);
  // None of them still the chat's own: all of them went.
  assert.equal(foldedAfter(items.slice(0, 3), short, 2), 2);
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

test("only a reply that answered goes on as said, as far as it got when stopped", () => {
  assert.equal(replyKept({ full: "好的" }), true);
  assert.equal(replyKept({ full: "  " }), false);
  assert.equal(replyKept({ full: "x", error: "没有密钥" }), false);
  assert.equal(replyKept({ full: "x", refused: true }), false);
  assert.equal(replyKept({ full: "好的，先", stopped: true }), true);
  assert.equal(replyKept({ full: "", stopped: true }), false);
  // Of a model that thinks aloud, that may be it thinking, unmarked till it ends.
  assert.equal(replyKept({ full: "用户想问…", stopped: true, aloud: true }), false);
  assert.equal(replyKept({ full: "好的", aloud: true }), true);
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
  // Files waiting in the box for the next message hold it too.
  assert.equal(boxHolds({ ...next, files: [{ name: "a.txt" }] }, null, false), true);
  assert.equal(boxHolds({ ...next, files: [] }, null, false), false);
  assert.equal(boxHolds(null, null, true), false);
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
  assert.ok(fixInSettings("请求被拒绝了（400）。可能是这个模型不支持这档推理：在设置的「AI 聊天 › 服务商与模型」里换一档，或者选 default。服务商说：bad"));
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

test("steps of a kind in a row are one, unless something was said in between", () => {
  const step = (how, at) => ({ how, at });
  const laid = (text, steps) => grouped(partsOf(text, steps)).map((p) => (p.steps ? `${p.steps[0].how}×${p.steps.length}` : p.text));
  assert.deepEqual(laid("查到了", [step("search", 0), step("round", 0), step("search", 0), step("read", 0), step("search", 0)]), ["search×2", "read×1", "search×1", "查到了"]);
  assert.deepEqual(laid("再查查看", [step("search", 0), step("search", 3)]), ["search×1", "再查查", "search×1", "看"]);
  // Each request that went wrong tells of its own tries.
  assert.deepEqual(laid("", [step("retry", 0), step("round", 0), step("retry", 0)]), ["retry×1", "retry×1"]);
});

test("only the words quoted are taken out of what a message was given", () => {
  const files = [{ kind: "quote", quote: "第一句" }, { kind: "text", name: "a.txt" }, { kind: "quote", quote: "第二句\n还有一行" }];
  assert.deepEqual(quotesOf(files), ["第一句", "第二句\n还有一行"]);
  assert.deepEqual(quotesOf([]), []);
});

test("text out of the page has no stray spaces or blank lines", () => {
  assert.equal(tidy("\n\n一行  \n\n\n\n二\u00a0行\t\n  缩进\n"), "一行\n\n二 行\n  缩进");
  assert.equal(tidy(" \n "), "");
});

/** A reply that is over, with `full` said and `steps` done (by `how`). */
const over = (full, more = {}, ...done) => ({ full, steps: done.map((how) => ({ how, state: "done" })), ...more });

test("a reply gone wrong broke off only with something to show for it", () => {
  assert.ok(brokeOff(over("说了一半", { error: "断了" })));
  assert.ok(brokeOff(over("", { error: "断了" }, "search")));
  // Getting on with the chat is nothing to show.
  assert.ok(!brokeOff(over("  ", { error: "断了" }, "round", "retry", "shorten")));
  assert.ok(!brokeOff(over("", { error: "断了", steps: [{ how: "search", state: "fail" }] })));
  // Not gone wrong, it didn't break off.
  assert.ok(!brokeOff(over("说完了", {}, "search")));
});

test("what a reply that is over leaves in the chat", () => {
  assert.equal(replyFate(over("答案")), "keep");
  // Broken off: what there is of it, if there are words; a step done is no answer.
  assert.equal(replyFate(over("说了一半", { error: "断了" })), "keep");
  assert.equal(replyFate(over("", { error: "断了" }, "search")), "drop");
  // Stopped: what was said, unless it may be the model still thinking aloud.
  assert.equal(replyFate(over("说了点", { stopped: true })), "keep");
  assert.equal(replyFate(over("说了点", { stopped: true, aloud: true })), "blank");
  assert.equal(replyFate(over("", { stopped: true })), "blank");
  // Gone wrong with nothing to show for it, declined or empty: neither goes on.
  assert.equal(replyFate(over("", { error: "错了" })), "drop");
  assert.equal(replyFate(over("不行", { refused: true })), "drop");
  assert.equal(replyFate(over("  ")), "drop");
});

test("taking words back leaves what is left of them to type", () => {
  const r = { full: "开头想一想", shown: "开头想", buffer: "一想", typedAt: 5, steps: [{ at: 1 }, { at: 4 }] };
  unsay(r, "开头");
  assert.deepEqual(r, { full: "开头", shown: "开头", buffer: "", typedAt: 0, steps: [{ at: 1 }, { at: 2 }] });
  const s = { full: "开头想一想", shown: "开", buffer: "头想一想", typedAt: 5, steps: [] };
  unsay(s, "开头");
  assert.deepEqual([s.shown, s.buffer], ["开", "头"]);
  unsay(s, "");
  assert.deepEqual([s.full, s.shown, s.buffer], ["", "", ""]);
});
