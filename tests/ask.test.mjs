// What the permission bubble says about a request, and what it answers Claude Code with
// (ui/ask.js). Run with `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";

const { summarize, toolName, suggestionText, decisionBody, isTyped, askable, blankAnswers, askAnswer, askAnswers, answersBody } = await import("../ui/ask.js");

test("a call's line is the argument that says most about it", () => {
  assert.equal(summarize({ command: "npm test", description: "x" }), "npm test");
  assert.equal(summarize({ file_path: "C:\\a.txt" }), "C:\\a.txt");
  assert.equal(summarize({ notebook_path: "a.ipynb" }), "a.ipynb");
  assert.equal(summarize({ url: "https://a.b", prompt: "x" }), "https://a.b");
  assert.equal(summarize({ query: "q" }), "q");
  assert.equal(summarize({ pattern: "*.rs" }), "*.rs");
  assert.equal(summarize({ repo: "a/b", n: 3, tags: ["x"] }), 'repo: a/b\nn: 3\ntags: ["x"]');
  assert.equal(summarize(), "");
  const long = summarize({ text: "字".repeat(500) });
  assert.equal(long.length, 401);
  assert.ok(long.endsWith("…"));
});

test("an MCP tool's name says its server and tool, without the prefixes", () => {
  assert.equal(toolName("Bash"), "Bash");
  assert.equal(toolName("mcp__github__create_pull_request"), "github · create_pull_request");
  assert.equal(toolName("mcp__claude_ai_Gmail__send"), "Gmail · send");
  assert.equal(toolName("mcp__plugin_exa_exa__search"), "exa · search");
  assert.equal(toolName("mcp__plugin_my-tool_server__go"), "server · go");
  assert.equal(toolName("mcp__plugin_my_tool_my_tool__go"), "my_tool · go");
  assert.equal(toolName("mcp__plugin_my_tool_srv__go"), "tool_srv · go");
  // A claude.ai connector's server is named by an id: just the tool.
  assert.equal(toolName("mcp__1a2b3c4d-0000-4000-8000-000000000000__search"), "search");
  assert.equal(toolName(), "");
});

test("always allowing says what it would do", () => {
  assert.equal(suggestionText({ type: "addRules", rules: [{ toolName: "Bash", ruleContent: "npm test:*" }, { toolName: "Read" }] }), "以后自动允许：Bash(npm test:*), Read");
  assert.equal(suggestionText({ type: "setMode", mode: "acceptEdits" }), "切换权限模式为 acceptEdits");
  assert.equal(suggestionText({ type: "addDirectories", directories: ["D:\\a", "D:\\b"] }), "添加目录：D:\\a, D:\\b");
  assert.equal(suggestionText({ type: "somethingNew" }), "somethingNew");
});

test("an answer goes back as Claude Code's PermissionRequest decision", () => {
  const decision = (kind, sug) => JSON.parse(decisionBody(kind, sug)).hookSpecificOutput;
  assert.deepEqual(decision("allow"), { hookEventName: "PermissionRequest", decision: { behavior: "allow" } });
  assert.equal(decision("deny").decision.behavior, "deny");
  assert.ok(decision("deny").decision.message);
  const sug = { type: "setMode", mode: "acceptEdits" };
  assert.deepEqual(decision("always", sug).decision, { behavior: "allow", updatedPermissions: [sug] });
  // Always, with nothing to always do, is allowing once.
  assert.deepEqual(decision("always").decision, { behavior: "allow" });
  // Passed back, Claude Code asks about it itself.
  assert.equal(decisionBody("pass"), "");
});

const choice = { question: "哪个？", options: [{ label: "甲" }, { label: "乙" }, { label: 3 }] };
const many = { ...choice, multiSelect: true };
const text = { question: "叫什么？", kind: "text" };
const number = { question: "几个？", kind: "number", min: 1, max: 10, defaultValue: 2 };

test("only questions of the kinds it knows are shown in the bubble", () => {
  assert.ok(askable([choice, many, text, number, { ...choice, kind: "choice" }]));
  assert.ok(!askable([]));
  assert.ok(!askable(undefined));
  assert.ok(!askable([choice, { question: "?", kind: "date" }]));
  assert.ok(!askable([{ question: "?" }]));
  assert.ok(!askable([{ question: 1, options: [] }]));
  assert.ok(!askable([null]));
  assert.ok(isTyped(text) && isTyped(number) && !isTyped(choice));
});

test("nothing is answered until the user does, but a number's default", () => {
  const a = blankAnswers([choice, text, number, { ...number, defaultValue: undefined }]);
  assert.deepEqual(a.text, ["", "", "2", ""]);
  assert.deepEqual(a.own, [false, false, false, false]);
  assert.ok(a.picks.every((p) => p instanceof Set && p.size === 0));
  assert.equal(askAnswer(choice, a, 0), null);
  assert.equal(askAnswer(text, a, 1), null);
  assert.equal(askAnswer(number, a, 2), "2");
});

test("an answer is a label, the labels picked, or the text written", () => {
  const qs = [choice, many, text, number];
  const a = blankAnswers(qs);
  a.picks[0].add(1);
  assert.equal(askAnswer(choice, a, 0), "乙");
  a.picks[1].add(2).add(0);
  // In the order the options come, with commas; a label that isn't text, as text.
  assert.equal(askAnswer(many, a, 1), "甲, 3");
  // One's own answer counts once ticked, and only with something written.
  a.own[1] = true;
  assert.equal(askAnswer(many, a, 1), "甲, 3");
  a.text[1] = "  丙 ";
  assert.equal(askAnswer(many, a, 1), "甲, 3, 丙");
  a.text[2] = "  ";
  assert.equal(askAnswer(text, a, 2), null);
  a.text[2] = " 小白 ";
  assert.equal(askAnswer(text, a, 2), "小白");
  // A single choice with one's own answer too: the option picked.
  a.own[0] = true;
  a.text[0] = "丁";
  assert.equal(askAnswer(choice, a, 0), "乙");
  a.picks[0].clear();
  assert.equal(askAnswer(choice, a, 0), "丁");
});

test("a number is an answer only within what the question allows", () => {
  const a = blankAnswers([number]);
  for (const [typed, answer] of [
    ["5", "5"],
    ["1", "1"],
    ["10", "10"],
    ["0", null],
    ["11", null],
    ["abc", null],
    ["Infinity", null],
    ["", null],
  ]) {
    a.text[0] = typed;
    assert.equal(askAnswer(number, a, 0), answer, typed);
  }
  a.text[0] = "-3";
  assert.equal(askAnswer({ ...number, min: undefined, max: undefined }, a, 0), "-3");
});

test("the answers go back keyed by question, or the first one missing is shown", () => {
  const qs = [choice, text];
  const a = blankAnswers(qs);
  assert.deepEqual(askAnswers(qs, a), { missing: 0 });
  a.picks[0].add(0);
  assert.deepEqual(askAnswers(qs, a), { missing: 1 });
  a.text[1] = "小白";
  const { answers } = askAnswers(qs, a);
  assert.deepEqual(answers, { "哪个？": "甲", "叫什么？": "小白" });
  const input = { questions: qs };
  const out = JSON.parse(answersBody(input, answers)).hookSpecificOutput;
  assert.equal(out.hookEventName, "PermissionRequest");
  assert.deepEqual(out.decision, { behavior: "allow", updatedInput: { questions: qs, answers } });
});
