// What Claude Code's hooks make of the sessions and of the pet (ui/sessions.js), with the
// pet itself only writing down what it is told to do. Run with `npm test`.
import { afterEach, beforeEach, mock, test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";
import { sessions, leader, tidySessions, sessionName, onHook, errorText, labelLead, stateText, COMPACT_MAX_MS, DONE_SHORT_MS, DONE_SHOW_MS, FORGET_IDLE_MS, LONG_TASK_MS, SPAWN_GRACE_MS, STALE_BUSY_MS } from "../ui/sessions.js";

// anims.js is a plain script that puts its globals on `window`.
globalThis.window = globalThis;
vm.runInThisContext(fs.readFileSync(new URL("../ui/anims.js", import.meta.url), "utf8"));

let pet;
let did; // [what, ...how], in order

beforeEach(() => {
  mock.timers.enable({ apis: ["Date", "setTimeout"], now: new Date(2026, 0, 5, 10) });
  sessions.clear();
  did = [];
  pet = { config: { replies: true }, perms: [], speech: null, asleep: false, quiet: () => false, sleepWindowAt: () => null };
  for (const what of ["playOnce", "toast", "feel", "remember", "recap", "recapSession", "goTo", "render"]) {
    pet[what] = (...how) => void did.push([what, ...how]);
  }
  pet.stir = () => pet.asleep && !(pet.asleep = false);
  pet.say = (s, done, ms) => {
    pet.speech = { sid: s.id, text: s.reply, done, anim: null, ms };
  };
  pet.hush = () => {
    pet.speech = null;
  };
});

afterEach(() => mock.timers.reset());

const hook = (event, p = {}) => onHook({ session_id: "a", cwd: "D:\\Code\\shop", hook_event_name: event, ...p }, pet);
const state = (id = "a") => sessions.get(id)?.state;
/** Whether it played one of these animations. */
const played = (anims) => did.some(([what, slug]) => what === "playOnce" && anims.includes(slug));
const all = (what, kind) => did.filter((d) => d[0] === what && (kind === undefined || d[1] === kind));

test("a turn from the prompt to the end", () => {
  hook("UserPromptSubmit");
  assert.equal(state(), "thinking");
  hook("PreToolUse", { tool_name: "Bash", tool_input: { command: "ls" } });
  assert.equal(state(), "working");
  mock.timers.tick(90 * 1000);
  hook("Stop");
  assert.equal(state(), "idle");
  assert.deepEqual(all("recap", "task"), [["recap", "task", { project: "shop", minutes: 2 }]]);
  assert.deepEqual(all("remember", "task").length, 1);
  assert.equal(all("toast")[0][1], "shop 搞定啦～");
  assert.ok(played(ANIMS.done));
});

test("a long turn is something to be proud of", () => {
  hook("UserPromptSubmit");
  mock.timers.tick(LONG_TASK_MS);
  hook("Stop");
  assert.match(all("toast")[0][1], /跑了 5 分钟/);
  assert.deepEqual(all("feel"), [["feel", "proud", 5]]);
});

test("Claude's last words stay up in place of the usual line", () => {
  hook("UserPromptSubmit");
  hook("Reply", { text: "好了，测试都过了", timestamp: new Date().toISOString() });
  assert.deepEqual([pet.speech.text, pet.speech.done], ["好了，测试都过了", false]);
  hook("Stop");
  assert.equal(pet.speech.done, true);
  assert.ok(ANIMS.done.includes(pet.speech.anim));
  assert.equal(all("toast").length, 0);
  // A short turn was likely watched as it went: its words go sooner.
  assert.equal(pet.speech.ms, DONE_SHORT_MS);
});

test("the last words of a turn of a minute or more stay up longer", () => {
  hook("UserPromptSubmit");
  hook("Reply", { text: "改完了", timestamp: new Date().toISOString() });
  mock.timers.tick(90 * 1000);
  hook("Stop");
  assert.equal(pet.speech.ms, DONE_SHOW_MS);
});

test("with replies off, nothing Claude says is shown", () => {
  pet.config.replies = false;
  hook("UserPromptSubmit");
  hook("Reply", { text: "好了", timestamp: new Date().toISOString() });
  hook("Stop");
  assert.equal(pet.speech, null);
  assert.equal(all("toast").length, 1);
});

test("what a subagent does neither starts a turn nor wakes a session that is done", () => {
  hook("UserPromptSubmit");
  hook("PreToolUse", { tool_name: "Read" });
  hook("UserPromptSubmit", { agent_id: "sub" });
  assert.equal(state(), "working");
  hook("Stop");
  hook("PreToolUse", { tool_name: "Read", agent_id: "sub" });
  hook("PostToolUse", { tool_name: "Read", agent_id: "sub" });
  assert.equal(state(), "idle");
  // The session's own does.
  hook("PreToolUse", { tool_name: "Read" });
  assert.equal(state(), "working");
});

test("a question waits for the answer", () => {
  hook("UserPromptSubmit");
  hook("PreToolUse", { tool_name: "AskUserQuestion" });
  assert.equal(state(), "waiting");
  assert.ok(ANIMS.asking.includes(sessions.get("a").waitAnim));
  // For an answer, not a yes or no: the status line says so even once it's handed back.
  assert.equal(sessions.get("a").question, true);
  hook("PostToolUse", { tool_name: "AskUserQuestion" });
  assert.equal(state(), "working");
  assert.ok(played(ANIMS.answered));
});

test("a plan to look over waits for a yes or no, and an MCP form for an answer", () => {
  hook("UserPromptSubmit");
  hook("PreToolUse", { tool_name: "ExitPlanMode" });
  const s = sessions.get("a");
  assert.equal(state(), "waiting");
  assert.equal(s.question, false);
  assert.ok(ANIMS.planReady.includes(s.waitAnim));
  assert.equal(stateText(s), "等你确认");
  hook("PostToolUse", { tool_name: "ExitPlanMode" });
  assert.equal(state(), "working");
  assert.ok(played(ANIMS.planApproved));
  // An MCP server asking for input, in a turn and then outside one.
  hook("Elicitation");
  assert.equal(state(), "waiting");
  assert.equal(s.question, true);
  assert.equal(stateText(s), "等你回答");
  hook("ElicitationResult", { action: "accept" });
  assert.equal(state(), "working");
  assert.ok(played(ANIMS.answered));
  hook("Stop");
  hook("Elicitation");
  hook("ElicitationResult", { action: "decline" });
  assert.equal(state(), "idle");
});

test("a notification that Claude waits says whether for an answer or a yes", () => {
  hook("UserPromptSubmit");
  hook("Notification", { notification_type: "elicitation_dialog" });
  assert.equal(stateText(sessions.get("a")), "等你回答");
  hook("UserPromptSubmit", { session_id: "b" });
  hook("Notification", { session_id: "b", notification_type: "permission_prompt" });
  assert.equal(stateText(sessions.get("b")), "等你确认");
  // Already shown in the bubble: the notification changes nothing.
  hook("UserPromptSubmit", { session_id: "c" });
  pet.perms = [{ payload: { session_id: "c" } }];
  hook("Notification", { session_id: "c", notification_type: "permission_prompt" });
  assert.equal(state("c"), "thinking");
});

test("the status line is about the session whose card is up, not the busiest one", () => {
  hook("UserPromptSubmit", { session_id: "card" });
  mock.timers.tick(10);
  hook("PreToolUse", { session_id: "busy", tool_name: "AskUserQuestion" });
  assert.equal(labelLead([]).id, "busy");
  const card = { payload: { session_id: "card" } };
  assert.equal(labelLead([card]).id, "card");
  // A card from a session it never heard of: back to the busiest.
  assert.equal(labelLead([{ payload: { session_id: "gone" } }]).id, "busy");
  // A question card handed back makes its session's wait one for an answer.
  hook("PermissionRequest", { session_id: "card" });
  assert.equal(stateText(sessions.get("card"), [card]), "等你确认");
  assert.equal(stateText(sessions.get("card"), [{ ...card, ask: true }]), "等你回答");
  assert.equal(labelLead([]), leader());
});

test("each API error says what it was and what to do", () => {
  const cases = [
    ["rate_limit", "速率限制"],
    ["overloaded", "太忙了"],
    ["api_error", "服务出了问题"],
    ["authentication_failed", "重新登录"],
    ["billing_error", "额度或付款"],
    ["permission_error", "没有权限"],
    ["not_found_error", "找不到这个模型"],
    ["invalid_request", "请求被拒了"],
    ["max_output_tokens", "/compact 压缩"],
  ];
  for (const [code, says] of cases) assert.ok(errorText(code).includes(says), `${code}: ${errorText(code)}`);
  // Too large is told apart from the rest of the bad requests.
  assert.ok(errorText("invalid_request_error: request_too_large").startsWith("内容太长了"));
  assert.equal(errorText("teapot"), "没认出来的错误（teapot），去 Claude 里看看");
  assert.equal(errorText(undefined), "没认出来的错误（unknown），去 Claude 里看看");
});

test("a wait, a compaction and a squad each keep the animation picked as they start", () => {
  hook("UserPromptSubmit");
  hook("PreToolUse", { tool_name: "AskUserQuestion" });
  const s = sessions.get("a");
  const impatient = s.impatientAnim;
  assert.ok(ANIMS.waiting.includes(impatient));
  hook("PostToolUse", { tool_name: "AskUserQuestion" });
  hook("PreCompact");
  const compact = s.compactAnim;
  assert.ok(ANIMS.compacting.includes(compact));
  // Told again while it lasts, it keeps the one it has.
  for (let i = 0; i < 20; i++) hook("PreCompact");
  assert.equal(s.compactAnim, compact);
  hook("PostCompact", { trigger: "auto" });
  hook("SubagentStart");
  const squad = s.squadAnim;
  assert.ok(ANIMS.subagents.includes(squad));
  for (let i = 0; i < 20; i++) hook("SubagentStart");
  assert.equal(s.squadAnim, squad);
  assert.equal(s.impatientAnim, impatient);
});

test("an interrupt ends the turn it belongs to, not the one after", () => {
  hook("UserPromptSubmit");
  const before = new Date().toISOString();
  mock.timers.tick(1000);
  hook("UserPromptSubmit");
  hook("Interrupt", { timestamp: before });
  assert.equal(state(), "thinking");
  mock.timers.tick(1000);
  hook("Interrupt", { timestamp: new Date().toISOString() });
  assert.equal(state(), "idle");
  assert.ok(played(ANIMS.interrupted));
  // Nothing was finished.
  assert.equal(all("recap", "task").length, 0);
});

test("the third failed tool is a rough patch, counted once", () => {
  hook("UserPromptSubmit");
  for (let i = 0; i < 3; i++) hook("PostToolUseFailure", { tool_name: "Read" });
  assert.ok(played(ANIMS.manyErrors));
  hook("StopFailure", { error: "overloaded" });
  assert.equal(all("remember", "rough").length, 1);
  assert.equal(all("recap", "error").length, 4);
  // In words, with what to do, up for longer than a hello; a click goes to the session.
  const [, text, how] = all("toast")[0];
  assert.equal(text, "shop 出错了：Claude 那边太忙了，过一会儿再试");
  assert.ok(how.error && how.ms > 4500 && how.onClick);
  // Stopping a tool isn't one failing.
  hook("PostToolUseFailure", { tool_name: "Read", is_interrupt: true });
  assert.equal(all("recap", "error").length, 4);
});

test("an automatic compaction goes back to the turn, one by hand ends it", () => {
  hook("UserPromptSubmit");
  hook("PreCompact", { trigger: "auto" });
  assert.equal(state(), "compacting");
  hook("PostCompact", { trigger: "auto" });
  assert.equal(state(), "thinking");
  hook("PreCompact", { trigger: "manual" });
  hook("PostCompact", { trigger: "manual" });
  assert.equal(state(), "idle");
});

test("a compaction that never ends is given up on, and its end is then too late", () => {
  hook("PreCompact", { trigger: "auto" });
  mock.timers.tick(COMPACT_MAX_MS + 1);
  tidySessions(Date.now());
  assert.equal(state(), "idle");
  hook("PreToolUse", { tool_name: "Read" });
  hook("PostCompact", { trigger: "auto" });
  assert.equal(state(), "working");
});

test("sessions started from one another are done when all of them are", () => {
  hook("UserPromptSubmit");
  hook("UserPromptSubmit", { session_id: "fork", cwd: "D:\\Code\\shop\\.claude\\worktrees\\x", _parent: "a" });
  hook("Stop");
  assert.equal(all("recap", "task").length, 0);
  hook("Stop", { session_id: "fork" });
  assert.deepEqual(all("recap", "task"), [["recap", "task", { project: "shop", minutes: 0 }]]);
});

test("a turn that started another session gives it a moment to report in", () => {
  const spawn = () => {
    hook("UserPromptSubmit");
    hook("PostToolUse", { tool_name: "mcp__ccd_session__start_session" });
    hook("Stop");
  };
  spawn();
  assert.equal(all("recap", "task").length, 0);
  mock.timers.tick(SPAWN_GRACE_MS);
  assert.equal(all("recap", "task").length, 1);
  // It did: the family goes on.
  spawn();
  hook("UserPromptSubmit", { session_id: "new", _parent: "a" });
  mock.timers.tick(SPAWN_GRACE_MS);
  assert.equal(all("recap", "task").length, 1);
  // The session itself went on.
  hook("SessionEnd", { session_id: "new" });
  spawn();
  hook("UserPromptSubmit");
  mock.timers.tick(SPAWN_GRACE_MS);
  assert.equal(all("recap", "task").length, 1);
});

test("in the quiet a finished turn counts, without a word", () => {
  pet.quiet = () => true;
  hook("UserPromptSubmit");
  hook("Reply", { text: "在看了", timestamp: new Date().toISOString() });
  hook("Stop");
  assert.equal(all("recap", "task").length, 1);
  assert.equal(all("toast").length, 0);
  assert.equal(pet.speech, null);
});

test("a session without a folder counts under no project", () => {
  hook("UserPromptSubmit", { cwd: "C:\\Data\\scratch-workspaces\\x\\scratch-2026-01-05-ab12" });
  hook("Stop", { cwd: "" });
  assert.equal(all("recap", "task")[0][2].project, "");
});

test("a permission asked in the bubble isn't waited for twice", () => {
  hook("UserPromptSubmit");
  pet.perms.push({ payload: { session_id: "a" } });
  hook("Notification", { notification_type: "permission_prompt" });
  assert.equal(state(), "thinking");
  pet.perms.length = 0;
  hook("Notification", { notification_type: "permission_prompt" });
  assert.equal(state(), "waiting");
});

test("while a request is up in the bubble, other calls of the session don't end the wait", () => {
  hook("UserPromptSubmit");
  hook("PreToolUse", { tool_name: "Bash", tool_input: { command: "rm -rf build" } });
  pet.perms.push({ payload: { session_id: "a" } });
  sessions.get("a").state = "waiting"; // as pet.js does when the request comes
  // A subagent, or a call made in parallel, reports meanwhile.
  hook("PreToolUse", { tool_name: "Read", agent_id: "sub" });
  hook("PostToolUse", { tool_name: "Read", agent_id: "sub" });
  hook("PostToolUseFailure", { tool_name: "Grep" });
  assert.equal(state(), "waiting");
  // Once it is answered, the next call is work again.
  pet.perms.length = 0;
  hook("PostToolUse", { tool_name: "Bash", tool_input: { command: "rm -rf build" } });
  assert.equal(state(), "working");
  // Another session's request doesn't hold this one.
  pet.perms.push({ payload: { session_id: "b" } });
  sessions.get("a").state = "waiting";
  hook("PreToolUse", { tool_name: "Read" });
  assert.equal(state(), "working");
});

test("a turn that starts without a prompt is timed from its first call", () => {
  hook("SessionStart", { source: "startup" });
  mock.timers.tick(60 * 1000);
  // A background task comes back, or the desktop app wakes the session.
  hook("PreToolUse", { tool_name: "Read" });
  mock.timers.tick(LONG_TASK_MS);
  hook("Stop");
  assert.deepEqual(all("recap", "task"), [["recap", "task", { project: "shop", minutes: 5 }]]);
  assert.match(all("toast")[0][1], /跑了 5 分钟/);
});

test("a session given up on as stale starts its next turn afresh", () => {
  hook("UserPromptSubmit");
  mock.timers.tick(STALE_BUSY_MS + 1);
  tidySessions(Date.now());
  assert.equal(sessions.get("a").turnStart, 0);
  hook("PreToolUse", { tool_name: "Read" });
  assert.equal(sessions.get("a").turnStart, Date.now());
});

test("work wakes the pet with a start", () => {
  pet.asleep = true;
  hook("PostToolUse", { tool_name: "Read" });
  assert.equal(pet.asleep, true);
  hook("UserPromptSubmit");
  assert.ok(played(ANIMS.wakeStartled));
});

test("a session that ends is gone, with its words", () => {
  hook("UserPromptSubmit");
  hook("Reply", { text: "嗯", timestamp: new Date().toISOString() });
  hook("SessionEnd");
  assert.equal(sessions.size, 0);
  assert.equal(pet.speech, null);
});

test("the busiest session leads, then the latest heard of", () => {
  hook("UserPromptSubmit", { session_id: "thinks" });
  mock.timers.tick(10);
  hook("PreToolUse", { session_id: "works", tool_name: "Read" });
  mock.timers.tick(10);
  hook("PreToolUse", { session_id: "works too", tool_name: "Read" });
  mock.timers.tick(10);
  hook("UserPromptSubmit", { session_id: "thinks too" });
  assert.equal(leader().id, "works too");
  hook("PreToolUse", { session_id: "thinks", tool_name: "AskUserQuestion" });
  assert.equal(leader().id, "thinks");
});

test("a session gone without a word stops being busy, and is later forgotten", () => {
  hook("UserPromptSubmit");
  mock.timers.tick(STALE_BUSY_MS + 1);
  tidySessions(Date.now());
  assert.equal(state(), "idle");
  mock.timers.tick(FORGET_IDLE_MS);
  tidySessions(Date.now());
  assert.equal(sessions.size, 0);
});

test("a session goes by its title, else by where it runs", () => {
  hook("UserPromptSubmit", { _entry: "cli", cwd: "D:\\Code\\shop\\.claude\\worktrees\\x" });
  assert.equal(sessionName(sessions.get("a")), "终端 · shop");
  hook("UserPromptSubmit", { session_id: "b", _entry: "claude-desktop", cwd: "D:\\Code\\shop" });
  assert.equal(sessionName(sessions.get("b")), "桌面版 · shop");
  hook("PreToolUse", { tool_name: "Read", _title: "修好结账" });
  assert.equal(sessionName(sessions.get("a")), "修好结账");
});

test("only a command that runs tests counts as running them", () => {
  const cat = (command) => toolCategory("Bash", { command });
  for (const c of ["npm test", "cd app && npm run test:unit", "pytest -q", "python -m pytest", "cargo test --release", "node --test tests/a.mjs", "CI=1 npx vitest run", "go test ./...", "npm ci && npm test",
    // A test runner straight from the package manager, a shorthand, a wrapper, options before it.
    "pnpm vitest", "yarn jest", "pnpm exec vitest", "npx --yes jest", "npm t", "timeout 600 npm test", "time npm test", "env CI=1 yarn test", "pnpm --filter web test", "nice -n 5 npm test", "timeout -s KILL 60 cargo test", "yarn workspace web test"]) {
    assert.equal(cat(c), "test", c);
  }
  assert.equal(cat("ls tests/"), "bash");
  assert.equal(cat("cat tests/x.mjs"), "bash");
  assert.equal(cat("echo test"), "bash");
  assert.equal(cat("npm i -D vitest"), "install");
  assert.equal(cat("yarn add -D jest"), "install");
  // Looking at tests isn't running them: no "tests passed" when it's done.
  hook("UserPromptSubmit");
  hook("PostToolUse", { tool_name: "Bash", tool_input: { command: "ls tests/" } });
  assert.ok(!played(ANIMS.testPassed));
  hook("PostToolUse", { tool_name: "Bash", tool_input: { command: "npm test" } });
  assert.ok(played(ANIMS.testPassed));
});
