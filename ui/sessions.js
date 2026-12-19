// Claude Code's sessions: what each is up to, as its hooks tell, and what the pet makes of
// it. No page in here: what it does goes through the `pet` it is given, so that it can be
// tested (tests/sessions.test.mjs). ANIMS, toolCategory and gitAnims are anims.js's globals.

import { MIN, now, pick } from "./util.js";

export const STALE_BUSY_MS = 30 * MIN;
/** A compaction whose PostCompact never came (e.g. one Claude Code started on its own
 *  in an idle session) is given up on after this long. */
export const COMPACT_MAX_MS = 2 * MIN;
export const FORGET_IDLE_MS = 120 * MIN;
export const LONG_TASK_MS = 5 * MIN;
export const AWAKE_AFTER_WORK_MS = 2 * MIN;
/** How long a finished turn's last words (and the done animation) stay up; a turn shorter
 *  than a minute was likely watched as it went, and they go sooner. */
export const DONE_SHOW_MS = 15 * 1000;
export const DONE_SHORT_MS = 5 * 1000;
const doneMs = (took) => (took >= MIN ? DONE_SHOW_MS : DONE_SHORT_MS);
/** Desktop app tools that start another session, and how long a turn that used one
 *  waits for that session to report in before it counts as done. */
const SPAWN_TOOLS = /^mcp__ccd_session__(start_session|hand_off_to_session)$/;
export const SPAWN_GRACE_MS = 8 * 1000;

const BUSY_RANK = { waiting: 5, compacting: 4, working: 3, thinking: 2, idle: 0 };

/** session_id -> { id, entry, cwd, title, parent, parentTitle, state, question, cat, anim, waitAnim, impatientAnim, waitSince, waitUntil, compactSince, compactAnim, subagents, squadAnim, fails, turnStart, nextBreak, t } */
export const sessions = new Map();

export function session(p) {
  const id = p.session_id || "default";
  let s = sessions.get(id);
  if (!s) {
    s = { id, entry: "", cwd: "", title: "", parent: "", parentTitle: "", parentCwd: "", spawnedAt: 0, state: "idle", question: false, cat: null, anim: null, waitAnim: null, impatientAnim: null, waitSince: 0, waitUntil: 0, compactSince: 0, compactAnim: null, subagents: 0, squadAnim: null, fails: 0, turnStart: 0, nextBreak: 0, reply: "", t: now() };
    sessions.set(id, s);
  }
  if (p._entry) s.entry = p._entry;
  if (p.cwd) s.cwd = p.cwd;
  if (p._title) s.title = p._title;
  if (p._parent) {
    s.parent = p._parent;
    s.parentTitle = p._parent_title || "";
    s.parentCwd = p._parent_cwd || "";
    // Its sidebar title, until the parent's own transcript gives one.
    const up = sessions.get(s.parent);
    if (up && !up.title) up.title = s.parentTitle;
  }
  s.t = now();
  return s;
}

/** A session started from another in the desktop app (a /btw fork, a session another
 *  one started) counts as part of that one: this is the session at the top. */
export function rootOf(s) {
  for (let i = 0; s.parent && i < 8; i++) {
    s = sessions.get(s.parent) || { id: s.parent, entry: s.entry, cwd: s.parentCwd, title: s.parentTitle, state: "idle" };
  }
  return s;
}

/** Busy sessions of the same family as `s`, other than `s`. */
export function busyKin(s) {
  const root = rootOf(s).id;
  return [...sessions.values()].filter((x) => x !== s && x.state !== "idle" && rootOf(x).id === root);
}

/** Where an automatic compaction leaves a session: back to the turn it interrupted,
 *  or, when it ran between turns, back to idle. */
const afterCompact = (s) => (s.turnStart ? "thinking" : "idle");

/** Starts waiting for the user: loops one of `anims` a while first, if given (pet.js, patient),
 *  then the impatient one picked here. `question`: for an answer (a question, a form) rather
 *  than a yes or no, which the status line says ("等你回答"). */
export function wait(s, anims, question = false) {
  s.state = "waiting";
  s.question = question;
  s.waitAnim = anims ? pick(anims) : null;
  s.impatientAnim = pick(ANIMS.waiting);
  s.waitSince = now();
  s.waitUntil = 0;
}

export function leader() {
  let best = null;
  for (const s of sessions.values()) {
    const rank = BUSY_RANK[s.state] ?? 0;
    if (rank === 0) continue;
    if (!best || rank > BUSY_RANK[best.state] || (rank === BUSY_RANK[best.state] && s.t > best.t)) best = s;
  }
  return best;
}

export const anyBusy = () => leader() !== null;

/** The session the status line is about: with a request up, the one its card (`perms[0]`)
 *  is from, not the busiest one. */
export const labelLead = (perms) => (perms[0] && sessions.get(perms[0].payload.session_id)) || leader();

/** What session `s` is up to, as the status line says it. A question card up for it
 *  (`perms`) means it waits for an answer, as `question` does. */
export function stateText(s, perms = []) {
  if (s.state === "waiting") return s.question || perms.some((x) => x.ask && x.payload.session_id === s.id) ? "等你回答" : "等你确认";
  if (s.state === "compacting") return "压缩上下文";
  if (s.state === "thinking") return "思考中…";
  if (s.state === "working") {
    const base = TOOL_LABELS[s.cat] || "忙活中";
    return s.subagents > 0 ? `${base} · 小分队 ×${s.subagents}` : base;
  }
  return "待命";
}

/** Sessions nothing was heard of for long: no longer busy, and later forgotten. */
export function tidySessions(t) {
  for (const s of [...sessions.values()]) {
    if (s.state === "compacting" && t - s.compactSince > COMPACT_MAX_MS) s.state = afterCompact(s);
    if (s.state !== "idle" && t - s.t > STALE_BUSY_MS) {
      // No Stop is coming for it: the next turn starts afresh.
      s.state = "idle";
      s.turnStart = 0;
    }
    if (s.state === "idle" && t - s.t > FORGET_IDLE_MS) sessions.delete(s.id);
  }
}

/** Sessions in the Claude desktop app, which all end when it quits. */
export const fromDesktop = (s) => s.entry === "claude-desktop";

function entryLabel(entry) {
  if (!entry) return "Claude Code";
  if (entry === "cli") return "终端";
  if (entry === "claude-desktop") return "桌面版";
  if (entry === "claude-vscode") return "VS Code";
  if (entry.startsWith("sdk")) return "SDK";
  return entry;
}

export function projectName(s) {
  const parts = (s.cwd || "").split(/[\\/]/).filter(Boolean);
  // Worktree sessions run in <project>/.claude/worktrees/<name>.
  const wt = parts.findIndex((x, i) => x === ".claude" && parts[i + 1] === "worktrees");
  if (wt > 0) return parts[wt - 1];
  return parts[parts.length - 1] || "会话";
}

/** Whether the session works in a folder of the user's: the desktop app runs one
 *  started without a folder in <data dir>\scratch-workspaces\...\scratch-<date>-<id>. */
export const inFolder = (s) => Boolean(s.cwd) && !/[\\/]scratch-workspaces[\\/]/i.test(s.cwd);

/** The session's title (as in the Desktop app's sidebar, or set by /rename), else where it runs. */
export function sessionName(s) {
  return s.title || `${entryLabel(s.entry)} · ${projectName(s)}`;
}

// ---------------------------------------------------------------- Claude Code hooks

const WAKING_EVENTS = new Set(["SessionStart", "UserPromptSubmit", "PreToolUse", "PermissionRequest", "Stop", "StopFailure"]);

/** What a subagent does that would make an idle session look busy. */
const AGENT_ACTIVITY = new Set(["PreToolUse", "PostToolUse", "PostToolUseFailure"]);

/** Whether a request of session `s` is up in the bubble (pet.js, `perms`): until it is
 *  answered the session waits, whatever its subagents or parallel calls report meanwhile. */
const held = (s, pet) => pet.perms.some((x) => x.payload.session_id === s.id);

/** Starts a turn: from its prompt, or from whatever wakes an idle session without one (a
 *  background task coming back, the desktop app waking it). */
function startTurn(s) {
  s.subagents = 0;
  s.fails = 0;
  s.turnStart = now();
  s.nextBreak = s.turnStart + LONG_TASK_MS;
}

/**
 * One event of a session (a hook's, or one transcript.rs makes up).
 * @param pet what it does things with (pet.js, `pet`): the animations, the bubble, the
 *   mood, what memory and the recap count.
 */
export function onHook(p, pet) {
  const ev = p.hook_event_name;
  const s = session(p);
  // A subagent's own prompt isn't a new turn of the session. And one left running in
  // the background, or still winding down after an interrupt, doesn't make a session
  // that is done busy again.
  if (p.agent_id && (ev === "UserPromptSubmit" || (s.state === "idle" && AGENT_ACTIVITY.has(ev)))) return;
  if (WAKING_EVENTS.has(ev) && pet.stir(AWAKE_AFTER_WORK_MS)) {
    pet.playOnce(pick(ANIMS.wakeStartled), { force: true, minMs: 1000 });
  }

  switch (ev) {
    case "SessionStart":
      if (p.source === "clear") {
        s.state = "idle";
        pet.playOnce(pick(ANIMS.cleared), { minMs: 2200 });
      } else if (p.source === "startup" || p.source === "resume") {
        s.state = "idle";
      }
      break;
    case "SessionEnd":
      sessions.delete(s.id);
      if (pet.speech?.sid === s.id) pet.hush();
      break;
    case "UserPromptSubmit":
      if (pet.speech?.sid === s.id) pet.hush();
      s.reply = "";
      s.state = "thinking";
      s.cat = null;
      s.anim = pick(ANIMS.thinking);
      startTurn(s);
      break;
    case "PreToolUse": {
      // A turn that didn't start with a prompt starts here (a subagent's call can't reach
      // an idle session: see above).
      if (!s.turnStart) startTurn(s);
      // These wait for the user's answer (a question may get it in the bubble).
      if (p.tool_name === "AskUserQuestion" || p.tool_name === "ExitPlanMode") {
        // Always a fresh wait: any earlier "waiting" belongs to a previous request.
        if (p.tool_name === "ExitPlanMode") wait(s, ANIMS.planReady);
        else wait(s, ANIMS.asking, true);
        break;
      }
      const cat = toolCategory(p.tool_name, p.tool_input || {});
      // Each git command gets its own look, so a new one always picks again.
      if (cat === "git") s.anim = pick(gitAnims(p.tool_input?.command));
      else if (cat !== s.cat || s.state !== "working") s.anim = pick(ANIMS.tools[cat]);
      if (cat === "agent") pet.playOnce(pick(ANIMS.agentSent), { force: true, minMs: 2500 });
      s.cat = cat;
      if (s.state !== "waiting" || !held(s, pet)) s.state = "working";
      break;
    }
    case "PostToolUse":
      if (SPAWN_TOOLS.test(p.tool_name)) s.spawnedAt = now();
      if (s.state === "waiting" && held(s, pet)) break;
      if (s.state === "waiting") {
        s.state = "working";
        if (p.tool_name === "AskUserQuestion") pet.playOnce(pick(ANIMS.answered), { force: true, minMs: 1500 });
        else if (p.tool_name === "ExitPlanMode") pet.playOnce(pick(ANIMS.planApproved), { force: true, minMs: 1500 });
      } else if (toolCategory(p.tool_name, p.tool_input || {}) === "test") {
        pet.playOnce(pick(ANIMS.testPassed), { force: true, minMs: 2500 });
      }
      break;
    case "PostToolUseFailure":
      if (s.state === "waiting" && !held(s, pet)) s.state = "working";
      if (!p.is_interrupt) {
        pet.recap("error");
        s.fails++;
        if (s.fails === 3) {
          pet.remember("rough");
          pet.feel("down", 3);
          pet.playOnce(pick(ANIMS.manyErrors), { force: true, minMs: 3000 });
        } else if (toolCategory(p.tool_name, p.tool_input || {}) === "test") {
          pet.playOnce(pick(ANIMS.testFailed), { force: true, minMs: 3000 });
        } else {
          pet.playOnce(pick(ANIMS.toolError), { force: true, minMs: 1500 });
        }
      }
      break;
    case "SubagentStart":
      if (!s.subagents) s.squadAnim = pick(ANIMS.subagents);
      s.subagents++;
      break;
    case "SubagentStop":
      s.subagents = Math.max(0, s.subagents - 1);
      break;
    case "PreCompact":
      if (s.state !== "compacting") {
        s.compactSince = now();
        s.compactAnim = pick(ANIMS.compacting);
      }
      s.state = "compacting";
      break;
    case "PostCompact":
      // Late, after COMPACT_MAX_MS gave up on it: the session has moved on since.
      if (s.state !== "compacting") break;
      s.state = p.trigger === "manual" ? "idle" : afterCompact(s);
      break;
    case "Elicitation": // an MCP server asks the user for input
      if (s.state !== "waiting") wait(s, ANIMS.elicitation, true);
      break;
    case "ElicitationResult": // may also come outside a turn, which no Stop would end
      if (s.state === "waiting") s.state = s.turnStart ? "working" : "idle";
      if (p.action === "accept") pet.playOnce(pick(ANIMS.answered), { force: true, minMs: 1500 });
      break;
    case "Interrupt":
      // Synthetic, from transcript.rs: an interrupt fires no Stop. A marker from
      // before the current prompt belongs to the previous turn.
      if (s.turnStart && Date.parse(p.timestamp) < s.turnStart) break;
      // Polite: only shows when no other session is busy.
      if (s.state !== "idle") pet.playOnce(pick(ANIMS.interrupted), { minMs: 2000 });
      if (pet.speech?.sid === s.id && !pet.speech.done) pet.hush();
      s.state = "idle";
      s.subagents = 0;
      s.turnStart = 0;
      break;
    case "Notification":
      if (p.notification_type === "idle_prompt") {
        // Claude is waiting for the next prompt. Fallback for an interrupt that
        // transcript.rs missed (the Desktop app doesn't seem to send it).
        s.state = "idle";
        s.subagents = 0;
        s.turnStart = 0;
      } else if (p.notification_type === "permission_prompt" || p.notification_type === "elicitation_dialog") {
        if (s.state !== "waiting" && !pet.perms.some((x) => x.payload.session_id === s.id)) wait(s, null, p.notification_type === "elicitation_dialog");
      }
      break;
    case "PermissionRequest": // only reaches here when the bubble isn't used
      // So does ExitPlanMode, always, right after its PreToolUse.
      if (s.state !== "waiting") wait(s);
      break;
    case "Reply":
      // Synthetic, from transcript.rs: the first line of something Claude said.
      if (!pet.config.replies || (s.turnStart && Date.parse(p.timestamp) < s.turnStart)) break;
      s.reply = p.text;
      pet.say(s, false);
      break;
    case "Stop":
      onTurnDone(s, pet);
      break;
    case "StopFailure":
      if (pet.speech?.sid === s.id) pet.hush();
      s.state = "idle";
      s.subagents = 0;
      s.turnStart = 0;
      pet.feel("down", 3);
      // Already counted at its third failed tool.
      if (s.fails < 3) pet.remember("rough");
      pet.recap("error");
      s.fails = 0;
      pet.playOnce(pick(ANIMS.apiError), { force: true, minMs: 3000 });
      // Up a good while, as it says what to do; a click goes to the session.
      pet.toast(`${projectName(rootOf(s))} 出错了：${errorText(p.error_type || p.error)}`, { ms: 12000, error: true, onClick: () => pet.goTo(s) });
      break;
  }
  if (s.state !== "idle" && sessions.has(s.id)) pet.recapSession(s);
  pet.render();
}

/** What went wrong with a turn that ended in an API error (StopFailure's `error`, or the API's
 *  own error type), and what to do about it. */
const API_ERRORS = [
  [/rate_limit/, "请求太频繁，触到了速率限制。等一两分钟再让它接着做"],
  [/overloaded/, "Claude 那边太忙了，过一会儿再试"],
  [/server_error|api_error/, "Claude 的服务出了问题，过一会儿再试"],
  [/auth/, "登录失效了，在 Claude 里重新登录一下"],
  [/billing|credit/, "账户的额度或付款有问题，去 Claude 的账户页看看"],
  [/permission/, "没有权限用这个模型或功能，换个模型试试"],
  [/not_found/, "找不到这个模型，看看模型设置"],
  [/too_large|max_output_tokens/, "内容太长了，用 /compact 压缩一下再接着做"],
  [/invalid_request/, "请求被拒了，可能是内容太长，试试 /compact"],
];

export function errorText(code) {
  const said = API_ERRORS.find(([re]) => re.test(code || ""))?.[1];
  return said || `没认出来的错误（${code || "unknown"}），去 Claude 里看看`;
}

function onTurnDone(s, pet) {
  const took = s.turnStart ? now() - s.turnStart : 0;
  s.state = "idle";
  s.subagents = 0;
  s.turnStart = 0;
  // Not every turn starts with UserPromptSubmit, which clears this too.
  s.fails = 0;
  // A session it just started in the desktop app takes a moment to report in: give it
  // that before telling whether the family is done.
  const grace = s.spawnedAt + SPAWN_GRACE_MS - now();
  s.spawnedAt = 0;
  if (grace > 0) {
    setTimeout(() => {
      if (s.state !== "idle" || sessions.get(s.id) !== s) return; // it went on meanwhile
      familyDone(s, took, pet);
      pet.render();
    }, grace);
    return;
  }
  familyDone(s, took, pet);
}

function familyDone(s, took, pet) {
  const name = projectName(rootOf(s));
  // Sessions started from one another are done when all of them are; till then only
  // its last words show.
  if (busyKin(s).length) {
    // Quiet, its words go: unseen and done, they'd take clicks and pull it out of hiding.
    if (pet.quiet()) {
      if (pet.speech?.sid === s.id) pet.hush();
    } else if (pet.config.replies && s.reply) {
      pet.say(s, true, doneMs(took));
    }
    return;
  }
  // A session with no folder of its own counts as a task, not under any project.
  const project = inFolder(rootOf(s)) ? name : "";
  pet.remember("task", { project, minutes: Math.round(took / MIN) });
  pet.recap("task", { project, minutes: Math.round(took / MIN) });
  if (pet.quiet()) {
    // What it said while at work would come back as still working when the quiet ends.
    if (pet.speech?.sid === s.id) pet.hush();
    return;
  }

  // No time of its own: it stays up as long as any toast.
  let [text, ms, anims, minMs] = [`${name} 搞定啦～`, undefined, ANIMS.done, 2600];
  if (pet.sleepWindowAt(new Date())) {
    [text, anims, minMs] = [`${name} 搞定…困了～`, ANIMS.sleepyDone, 2500];
  } else if (took >= LONG_TASK_MS) {
    [text, ms, anims, minMs] = [`${name} 跑了 ${Math.round(took / MIN)} 分钟，终于搞定啦！`, 7000, ANIMS.bigDone, 3500];
    pet.feel("proud", 5);
  } else if (took >= MIN) {
    pet.feel("happy", 3);
  }
  if (pet.config.replies && s.reply) {
    // Its last words, ticked, with the done animation for a while.
    pet.say(s, true, doneMs(took));
    if (!anyBusy()) pet.speech.anim = pick(anims);
    if (pet.speech.anim) pet.playOnce(pet.speech.anim, { minMs: doneMs(took) });
    return;
  }
  pet.toast(text, { ms, onClick: () => pet.goTo(s) });
  if (!anyBusy()) pet.playOnce(pick(anims), { minMs });
}
