// Turns of the AI chat, looking back through them and editing an earlier message
// (ui/thread.js). Run with `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";

const { turnsOf, stepTurn, cutAt } = await import("../ui/thread.js");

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
