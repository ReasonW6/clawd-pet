// With the AI chat on, a double click opens a box above the pet for talking to a model
// (src-tauri/src/ai.rs); while the chat is open a single click opens it again. The
// bubbles stack up from the pet, two at most: the user's message on the right, the
// reply on the left. A sent message floats off once its reply is in, and the last
// reply once the next message goes out. The conversation lives here only until the
// chat is closed.
//
// Every bubble moves on springs rather than CSS transitions, so that a bubble pushed
// again mid-flight carries on smoothly from wherever it is.

import { MIN, now, pick, el, clamp } from "./util.js";

const { invoke } = window.__TAURI__.core;
const chatEl = document.getElementById("chat");

const CHAT_GAP = 10;
/** The card's border (style.css) goes around the body, so a card is this much bigger
 *  than its body on each side. A card any smaller could be scrolled, by the caret say,
 *  and stay that way with its colour no longer reaching its bottom. */
const CARD_BORDER = 2;
/** Room past the bubble furthest from the pet for its close button. */
const CHAT_TOP_ROOM = 12;
/** Messages sent along as context, counting both sides. They are cut back to this many only
 *  once there are half as many again: each cut changes how the chat starts, and what the
 *  provider had cached of it is of no more use. */
const CHAT_HISTORY = 24;
/** How long what time it is, said with a message, is good for. */
const CLOCK_MS = 10 * MIN;
/** How soon after a box pops up from blind typing an Enter is ignored rather than sending. */
const WOKE_ENTER_MS = 500;
/** The chat closes itself after this long with no box open and no reply coming. */
const CHAT_IDLE_MS = 4 * MIN;
/** How far either side of the pet the tails are: the reply's on its left, the user's on its right. */
const TAIL_REACH = 48;
/** How far in from its outer end a bubble's tail sits, while the window leaves room for that. */
const TAIL_INSET = 30;
/** How far a bubble may reach across the pet's middle; one wider grows out on its own side. */
const CHAT_REACH = 70;
let pet = null;
export let chat = null; // { seq, req, history: [{ role, text, tail }], stack: [msg] top to bottom, phase, reply, quietSince }
let chatReq = 0;
/** Numbers the chats, for the pages the backend lets each one open. From the time, so
 * that a reloaded page doesn't count from 1 again into a chat the backend still keeps. */
let chatSeq = Date.now();
/** Bubbles on screen, those on their way out included: { kind, el, card, body, sp, gone, ... }. */
export const msgs = new Set();

/** A damped spring (unit mass) heading for `to`. */
class Spring {
  constructor(v, [stiffness, damping, eps]) {
    this.v = this.to = v;
    this.vel = 0;
    this.k = stiffness;
    this.c = damping;
    this.eps = eps;
  }
  step(dt) {
    this.vel += (-this.k * (this.v - this.to) - this.c * this.vel) * dt;
    this.v += this.vel * dt;
  }
  get still() {
    return Math.abs(this.v - this.to) < this.eps && Math.abs(this.vel) < this.eps * 10;
  }
}
// [stiffness, damping, rest threshold]; damping ratio = damping / (2 * sqrt(stiffness)).
const MOVE = [380, 26, 0.2]; // 0.67: overshoots a little
const SIZE = [520, 34, 0.2]; // 0.75
const POP = [560, 21, 0.002]; // 0.44: bouncy
const FADE = [300, 34, 0.002]; // 0.98: no overshoot

// Tails lean in towards the pet: the reply's, near its left end, bends right; the
// user's, near its right end, bends left (the same drawing, mirrored by CSS). Each
// draws its own shadow and covers the bubble's border where they join.
const tailSvg = (side, shadowX) =>
  `<svg class="tail ${side}" viewBox="0 0 20 18" aria-hidden="true"><path class="sh" transform="translate(${shadowX} 3)" d="M5 2C6 7 5 12 1.5 16.5C9 15 15.5 9.5 19 2Z"/><path class="f" d="M5 0V2C6 7 5 12 1.5 16.5C9 15 15.5 9.5 19 2V0Z"/><path class="s" d="M5 2C6 7 5 12 1.5 16.5C9 15 15.5 9.5 19 2"/></svg>`;
const TAIL_LEFT = tailSvg("left", 2);
const TAIL_RIGHT = tailSvg("right", -2);
const SEND_ICON = '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M8 13V3.5M3.5 8 8 3.5 12.5 8"/></svg>';

/** `opener`: what the pet said to start the chat, when it brought something up. */
export function openChat(opener = "") {
  if (chat) return chatPoke();
  pet.attend();
  // looked: it has looked at the screen, so links aren't opened for the rest of the chat.
  // log: the whole chat, which history (sent as context) is only the end of, for memory
  // to go over when something in it wasn't noted down; searched: it went online at some
  // point. today, day: the day it started, which stays what the model is told.
  const started = { today: pet.todayText(), day: pet.memDay(), saidAt: 0 };
  chat = { seq: ++chatSeq, req: 0, history: [], stack: [], phase: "idle", reply: null, quietSince: now(), looked: false, opener, log: [], searched: false, ...started };
  if (opener) addMsg("ai").body.append(el("div", "text", opener));
  openCompose();
}

/** A click on the pet while the chat is open. */
export function chatPoke() {
  const compose = chat.stack.find((m) => m.kind === "compose");
  if (compose) return focusCompose(compose);
  if (chat.phase === "waiting" || chat.phase === "typing") {
    // Busy answering: the reply just gives a little wobble.
    chat.reply.sp && (chat.reply.sp.s.vel += 1.6);
    return animate();
  }
  if (chat.standby) {
    const m = chat.standby;
    wakeCompose(m);
    return focusCompose(m);
  }
  openCompose();
}

/** Turns of a chat kept in its log. */
const CHAT_LOG_MAX = 60;

/** The chat is closing: memory goes over it if something wasn't noted down, which it knows
 *  by itself. */
function mergeChat() {
  if (!pet.memOn() || !chat.log.length) return;
  invoke("memory_merge", {
    chat: chat.seq,
    // Replies may tell what was on the screen or on a page: only the user's words go then.
    log: { turns: mergedTurns(), private: chat.looked || chat.searched, opener: chat.opener, today: pet.todayText(), cut: halfway(chat.reply) },
    day: pet.memDay(),
  });
}

/** The time, for a message sent now: worth saying at the start and every so often. */
function clock() {
  if (now() - chat.saidAt < CLOCK_MS) return null;
  chat.saidAt = now();
  const d = new Date();
  const time = `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
  const today = pet.todayText();
  return today === chat.today ? time : `${today} ${time}`;
}

/** The reply has begun to come in and not ended. What it notes down comes last. */
const halfway = (r) => Boolean(r && !r.ended && r.full.trim());

/** The chat's log for memory. A question without any reply yet stays out; a reply that has
 *  all come in and is only being typed out goes in. */
function mergedTurns() {
  const r = chat.reply;
  if (!r || r.finished || halfway(r)) return chat.log;
  if (r.ended && !r.error && !r.refused && r.full.trim()) return [...chat.log, { role: "assistant", text: r.full.trim() }];
  return chat.log.slice(0, -1);
}

function logChat(role, text) {
  chat.log.push({ role, text });
  if (chat.log.length > CHAT_LOG_MAX) chat.log.splice(0, chat.log.length - CHAT_LOG_MAX);
}

export function closeChat() {
  if (!chat) return;
  mergeChat();
  invoke("ai_cancel");
  for (const m of chat.stack) leave(m, "down");
  if (chat.standby) leave(chat.standby, "down");
  typing.clear();
  chat = null;
  pet.render();
}

/** A bubble, laid out from the next frame on; a standby one stays unseen until woken. */
function addMsg(kind, standby = false) {
  const node = el("div", `msg ${kind}`);
  const card = el("div", "card");
  const body = el("div", "body");
  card.append(body);
  node.append(card);
  node.insertAdjacentHTML("beforeend", kind === "ai" ? TAIL_RIGHT : TAIL_LEFT);
  const m = { kind, el: node, card, body, sp: null, gone: false };
  if (kind !== "me") {
    const x = el("button", "x");
    x.title = "关闭聊天";
    x.onclick = (e) => {
      e.stopPropagation();
      closeChat();
    };
    node.append(x);
  }
  chatEl.append(node);
  msgs.add(m);
  if (standby) {
    node.classList.add("standby");
    // Tab then Enter in the unseen box shouldn't land on its × and close the chat.
    node.querySelector(".x").tabIndex = -1;
    m.standby = true;
    chat.standby = m;
  } else {
    chat.stack.push(m);
  }
  return m;
}

/**
 * The box for the next message. A standby one waits unseen, focused, for the first key
 * typed after a reply, so that typing straight away carries on the chat; it is already
 * the box being typed into, so an input method composes in it from the first key.
 */
function openCompose(standby = false) {
  const m = addMsg("compose", standby);
  const input = document.createElement("textarea");
  input.rows = 1;
  input.spellcheck = false;
  input.placeholder = `说点什么${pet.nick()}…（Enter 发送）`;
  const send = el("button", "send");
  send.title = "发送（Enter）";
  send.disabled = true;
  send.innerHTML = SEND_ICON;
  m.body.append(input, send);
  m.input = input;
  input.addEventListener("input", () => {
    wakeCompose(m);
    send.disabled = !input.value.trim();
    fitInput(m);
    layoutChat();
  });
  // An input method starting to compose brings the box into view straight away.
  input.addEventListener("compositionstart", () => wakeCompose(m));
  input.addEventListener("keydown", (e) => {
    const composing = e.isComposing || e.keyCode === 229;
    // An empty unseen box: a space or a new line would only bring up a blank box, and
    // Ctrl+A selects the reply, as it would without the box.
    if (m.standby && !input.value && !composing) {
      if (e.key === " " || (e.key === "Enter" && e.shiftKey)) return e.preventDefault();
      if (e.key.toLowerCase() === "a" && (e.ctrlKey || e.metaKey)) {
        e.preventDefault();
        return selectReply();
      }
    }
    // Enter while an input method is composing picks a candidate instead.
    if (e.key === "Enter" && !e.shiftKey && !composing) {
      e.preventDefault();
      // Just popped up from keys typed blind: an Enter this soon wasn't meant to send.
      if (now() - (m.wokeAt || 0) < WOKE_ENTER_MS) return;
      sendChat(m);
    } else if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation(); // not on to the page, where Esc closes the whole chat
      if (m.standby) closeChat();
      else dropCompose(m);
    } else if (e.key === "Tab" && m.standby) {
      e.preventDefault(); // nothing to move on to in a box nobody can see
    }
  });
  send.onclick = () => sendChat(m);
  fitInput(m);
  if (standby) {
    placeStandby(m);
    input.focus({ preventScroll: true });
    return m;
  }
  layoutChat();
  focusCompose(m);
  pet.render();
  return m;
}

/** Puts a standby box where it will pop up, so an input method's candidates show beside it. */
function placeStandby(m) {
  const w = m.body.offsetWidth + 2 * CARD_BORDER;
  const [x] = placeX(m, w);
  m.el.style.width = `${w}px`;
  m.el.style.height = `${m.body.offsetHeight + 2 * CARD_BORDER}px`;
  m.el.style.transform = `translate(${x}px, 0)`;
}

/** Selects the text of the reply on show (for Ctrl+A in the unseen box). */
function selectReply() {
  const r = chat.stack.find((m) => m.kind === "ai");
  if (!r) return;
  chat.standby?.input.blur(); // so that Ctrl+C copies the reply, not the empty box
  const range = document.createRange();
  range.selectNodeContents(r.body);
  getSelection().removeAllRanges();
  getSelection().addRange(range);
}

/** The pet lost the focus: the unseen box goes, and keys stop being carried into the
 *  chat, so that keys typed once Windows hands the focus back (after the settings
 *  window closes, or the pet is shown from the tray, say) don't end up sent to the
 *  model. A click on the pet or on a reply brings the chat back. */
function dropStandby() {
  if (!chat) return;
  chat.attended = false;
  if (!chat.standby) return;
  leave(chat.standby, "down");
  chat.standby = null;
}

/** The standby box comes into view, popping up like any new bubble. */
function wakeCompose(m) {
  if (!m.standby || !chat) return;
  m.standby = false;
  m.wokeAt = now();
  chat.standby = null;
  m.el.classList.remove("standby");
  m.el.querySelector(".x")?.removeAttribute("tabindex");
  m.el.style.opacity = 0;
  chat.stack.push(m);
  layoutChat();
  pet.render();
}

/** The text box grows with what is typed, up to four lines. */
function fitInput(m) {
  m.input.style.height = "auto";
  m.input.style.height = `${Math.min(m.input.scrollHeight, 78)}px`;
}

async function focusCompose(m) {
  await invoke("chat_focus");
  m.input?.focus();
}

/** Esc in the box: just the box goes, or the whole chat if nothing else is up. */
function dropCompose(m) {
  if (chat.stack.length <= 1) return closeChat();
  leave(m, "down");
  chat.stack = chat.stack.filter((x) => x !== m);
  layoutChat();
  pet.render();
}

function sendChat(m) {
  // Moved aside for a permission request: the box may still have focus, but Enter
  // shouldn't send what nobody can see.
  if (chatEl.classList.contains("away")) return;
  const text = m.input.value.trim();
  if (!text || chat.phase === "waiting" || chat.phase === "typing") return;
  // Sent with the pet in front: typing on after the reply carries on the chat, as long
  // as the focus stays.
  chat.attended = true;
  // The last reply floats off...
  for (const x of chat.stack) if (x !== m) leave(x, "up");
  chat.stack = [m];
  // ...the box turns into the message, moving over to the right...
  m.kind = "me";
  m.el.className = "msg me";
  m.el.querySelector(".x")?.remove();
  m.input = null;
  m.body.replaceChildren(el("div", "text", text));
  // ...and the reply comes up from below, pushing it up.
  const r = addMsg("ai");
  Object.assign(r, { full: "", shown: "", buffer: "", chip: null, text: null, looked: false, blind: false, web: [], remembered: false, ended: false, error: null });
  r.body.append(dots());
  chat.reply = r;
  // Once a chat, even if its first question goes unanswered and out of the log.
  if (!chat.counted) pet.remember("chat");
  chat.counted = true;
  logChat("user", text);
  const asked = { role: "user", text };
  chat.history.push(asked);
  if (chat.history.length > CHAT_HISTORY * 1.5) chat.history = chat.history.slice(-CHAT_HISTORY);
  while (chat.history[0]?.role !== "user") chat.history.shift();
  chat.phase = "waiting";
  chat.req = ++chatReq;
  // What went to the model after the message stays with it, so that the chat sent along next
  // time starts the same; changed on the way ("asked-tail"), it is that instead.
  invoke("ai_chat", {
    id: chat.req,
    chat: chat.seq,
    history: chat.history,
    now: chat.today,
    day: chat.day,
    clock: clock(),
    looked: chat.looked,
    opener: chat.opener || null,
  }).then((tail) => (asked.tail ??= tail || ""));
  layoutChat();
  pet.render();
}

function dots() {
  const d = el("div", "dots");
  d.append(el("i"), el("i"), el("i"));
  return d;
}

/** A small note above the reply: that it looked at the screen (or couldn't), or went online. */
function setChip(r, text) {
  if (!r.chip) {
    r.chip = el("div", "chip");
    r.body.prepend(r.chip);
  }
  r.chip.textContent = text;
  layoutChat();
}

/** What the reply went and did on the way. The screenshot is under way until its text
 *  comes in, or it ends; going online, each time, from "web-start" to its end. */
function chipFor(r) {
  const done = Boolean(r.text) || r.ended;
  const sight = r.blind ? "🙈 这个模型看不了图" : r.looked && (done ? "👀 看了一眼屏幕" : "👀 瞄一眼屏幕…");
  const web = ["search", "link", "read"].map((how) => webWords(r, how));
  const memo = r.remembered && "📝 记下了";
  const set = r.set && "⚙️ 改了设置";
  const short = { busy: "🗜️ 聊得太长，压缩一下…", answering: "🗜️ 压缩好了，接着回答…", done: "🗜️ 压缩了太长的内容" }[r.short];
  return [short, sight, ...web, memo, set].filter(Boolean).join(" · ");
}

/** One way of going online ("search", "link", "read") in a few words: which time it is
 *  while one is under way, then how many came back, or that none did. */
function webWords(r, how) {
  const all = r.web.filter((w) => w.how === how);
  const n = all.length;
  const got = all.filter((w) => w.state === "done").length;
  if (!n) return "";
  if (all.some((w) => w.state === "busy")) {
    return { search: n > 1 ? `🔎 搜第 ${n} 次…` : "🔎 搜一下…", link: "🔗 打开链接…", read: n > 1 ? "📖 接着读网页…" : "📖 读网页…" }[how];
  }
  if (!got) return { search: "🔎 没搜成", link: "🔗 没打开链接", read: "📖 没读成" }[how];
  if (got === 1) return { search: "🔎 搜了一下", link: "🔗 看了链接", read: "📖 读了网页" }[how];
  return { search: `🔎 搜了 ${got} 次`, link: `🔗 看了 ${got} 个链接`, read: `📖 读了 ${got} 次网页` }[how];
}

export function onAi({ id, kind, text }) {
  if (!chat || id !== chat.req) return; // from a chat closed since, or an earlier message
  const r = chat.reply;
  if (kind === "text") {
    if (!r.text) {
      r.text = el("div", "text md");
      r.body.querySelector(".dots")?.remove();
      r.body.append(r.text);
      chat.phase = "typing";
      pet.render();
    }
    // Put shorter, the answer is coming: no longer "shortening". Not "done" yet either:
    // the shorter chat takes the old one's place only with "short", once the answer is in.
    if (r.short === "busy") r.short = "answering";
    if (r.chip) setChip(r, chipFor(r));
    r.full += text;
    r.buffer += text;
    typing.add(r);
    typeOn();
  } else if (kind === "unsay") {
    // What came last was the model thinking, unmarked until it ended: back to `text`,
    // which is what came before it.
    if (!r.text) return;
    r.full = text;
    if (!text) {
      // Nothing said yet after all: thinking dots again, till the answer comes.
      r.text.remove();
      r.text = null;
      r.shown = r.buffer = "";
      r.body.append(dots());
      chat.phase = "waiting";
      layoutChat();
      pet.render();
      return;
    }
    r.shown = r.shown.slice(0, Math.min(r.shown.length, text.length));
    r.buffer = text.slice(r.shown.length);
    showReply(r);
    if (r.buffer) {
      typing.add(r);
      typeOn();
    }
    layoutChat();
  } else if (kind === "look") {
    r.looked = true;
    chat.looked = true;
    setChip(r, chipFor(r));
    pet.playOnce(ANIMS.chatSnap[0], { force: true, minMs: 0 });
  } else if (kind === "blind") {
    r.blind = true;
    setChip(r, chipFor(r));
  } else if (kind === "web-start") {
    // What it asked went out, whether or not anything comes back. The pet looks it up
    // meanwhile (chatSlug).
    r.web.push({ how: text, state: "busy" });
    chat.searched = true;
    setChip(r, chipFor(r));
    pet.render();
  } else if (kind === "web-done" || kind === "web-fail") {
    const w = r.web.find((x) => x.how === text && x.state === "busy");
    if (w) w.state = kind === "web-done" ? "done" : "fail";
    setChip(r, chipFor(r));
    pet.render();
  } else if (kind === "remember") {
    r.remembered = true;
    setChip(r, chipFor(r));
  } else if (kind === "tail") {
    r.tail = text;
  } else if (kind === "asked-tail") {
    // The reminder sent with the question, changed on the way (its search turned down).
    const asked = chat.history.findLast((h) => h.role === "user");
    if (asked) asked.tail = text;
  } else if (kind === "setting") {
    r.set = true;
    setChip(r, chipFor(r));
  } else if (kind === "shorten") {
    r.short = "busy";
    setChip(r, chipFor(r));
  } else if (kind === "short") {
    // What was said was too long for the model, so the chat goes on with this instead.
    chat.history = text;
    r.short = "done";
    setChip(r, chipFor(r));
  } else if (kind === "done" || kind === "error") {
    r.ended = true;
    // Cut off on the way: nothing came of it.
    for (const w of r.web) if (w.state === "busy") w.state = "fail";
    r.error = kind === "error" ? text : null;
    r.refused = kind === "done" && text === "refused";
    // Shortening that came to nothing (or ended without "short"): the chat is as it was.
    if (r.short === "busy" || r.short === "answering") r.short = null;
    if (r.chip) setChip(r, chipFor(r));
    finishReply(r);
  }
}

// The reply is typed out at a steady pace, however the text arrives: faster when it
// has fallen behind.
const typing = new Set();
let typeFrame = 0;

function typeOn() {
  if (!typeFrame) typeFrame = requestAnimationFrame(typeStep);
}

function typeStep() {
  typeFrame = 0;
  for (const r of typing) {
    if (!r.buffer) {
      typing.delete(r);
      finishReply(r);
      continue;
    }
    let n = Math.max(1, Math.ceil(r.buffer.length / 12));
    if (/[\uD800-\uDBFF]/.test(r.buffer[n - 1] || "")) n++; // never half an emoji
    r.shown += r.buffer.slice(0, n);
    r.buffer = r.buffer.slice(n);
    showReply(r);
  }
  layoutChat();
  if (typing.size) typeOn();
}

/** What of the reply is typed out so far, with its Markdown drawn. Formulas show as
 *  source until KaTeX has loaded, then the reply is drawn again. */
function showReply(r) {
  // One per reply, so that KaTeX coming in draws it once, however many frames waited.
  r.redraw ||= () => {
    if (!r.text?.isConnected) return;
    showReply(r);
    layoutChat();
  };
  try {
    drawBlocks(r.text, renderMarkdown(r.shown, r.redraw));
  } catch {
    r.text.textContent = r.shown; // whatever trips the renderer, the reply still shows
  }
}

/** Puts html into box, keeping the blocks at the start that are the same as before, so
 *  that while a reply types out, a table's or formula's scroll and a link being pressed
 *  are not lost to every frame. Only the blocks from the first one that changed on are
 *  replaced, which is usually the last. */
function drawBlocks(box, html) {
  const t = document.createElement("template");
  t.innerHTML = html;
  const fresh = [...t.content.childNodes];
  const old = [...box.childNodes];
  let same = 0;
  while (same < fresh.length && same < old.length && old[same].isEqualNode(fresh[same])) same++;
  for (const n of old.slice(same)) n.remove();
  box.append(...fresh.slice(same));
}

/** Once the reply has come in and been typed out: the message it answers floats off. */
function finishReply(r) {
  if (!r.ended || r.buffer || r.finished || chat?.reply !== r) return;
  r.finished = true;
  if (r.error || !r.full.trim()) {
    chat.history.pop(); // the question goes unanswered
    chat.log.pop(); // nor is it gone over for memory
    chat.saidAt = 0; // and the time may have gone with it
    const err = el("div", "err", r.error || "唔…一时不知道说啥了");
    if (r.error) {
      const fix = el("a", "", "去设置看看");
      fix.onclick = () => invoke("open_settings");
      err.append(fix);
      pet.playOnce(pick(ANIMS.toolError), { force: true, minMs: 1500 });
    }
    r.body.replaceChildren(err);
  } else if (r.refused) {
    chat.history.pop(); // declined: neither the question nor what it said goes on as context
    chat.log.pop();
    chat.saidAt = 0;
  } else {
    chat.history.push({ role: "assistant", text: r.full.trim(), tail: r.tail || "" });
    logChat("assistant", r.full.trim());
  }
  chat.phase = "idle";
  // Typing straight away carries on the chat, unless the focus went elsewhere at any
  // point since the message was sent, or text in the reply is being selected.
  if (chat.attended && document.hasFocus() && getSelection().isCollapsed && !chat.standby) openCompose(true);
  const asked = chat.stack.find((m) => m.kind === "me");
  setTimeout(() => {
    if (!chat || !chat.stack.includes(asked)) return;
    leave(asked, "up");
    chat.stack = chat.stack.filter((m) => m !== asked);
    layoutChat();
  }, 450);
  pet.render();
}

/** Off it goes: floating up, or back down into the pet. */
function leave(m, way) {
  m.gone = true;
  m.el.classList.add("gone");
  if (!m.sp) {
    m.el.remove();
    msgs.delete(m);
    return;
  }
  if (way === "up") {
    m.sp.y.to += 24;
    m.sp.s.to = 0.92;
  } else {
    m.sp.y.to = -20;
    m.sp.s.to = 0.4;
  }
  m.sp.o.to = 0;
  animate();
}

/** The column the bubbles stack up in: up to 300 px wide, over the pet, inside the part
 *  of the window on screen. */
export function fitChat() {
  const lo = 8 + pet.edges.left;
  const hi = innerWidth - 8 - pet.edges.right;
  const width = Math.min(300, hi - lo);
  const left = clamp(innerWidth / 2 - width / 2, lo, hi - width);
  chatEl.style.left = `${left}px`;
  chatEl.style.width = `${width}px`;
  chatEl.style.setProperty("--chat-w", `${width}px`);
  petX = innerWidth / 2 - left;
  layoutChat();
}

/** Where each bubble should be, from the bottom up, given what is in it now. */
export function layoutChat() {
  if (!chat) return;
  for (const m of chat.stack) {
    m.nw = Math.ceil(m.body.offsetWidth) + 2 * CARD_BORDER;
    m.nh = Math.ceil(m.body.offsetHeight) + 2 * CARD_BORDER;
  }
  const total = chat.stack.reduce((sum, m) => sum + m.nh + CHAT_GAP, -CHAT_GAP);
  pet.pickSide(chatEl, total + CHAT_TOP_ROOM);
  const width = chatEl.clientWidth;
  const height = chatEl.clientHeight;
  chatWidth = width;
  // One close button, on the top bubble that has one; one tail, on the bubble next to the pet.
  const closer = chat.stack.find((m) => m.kind !== "me");
  for (const m of chat.stack) {
    m.el.classList.toggle("nox", m !== closer);
    m.el.classList.toggle("tailless", m !== chat.stack.at(-1));
  }
  let y = 0;
  for (const m of [...chat.stack].reverse()) {
    // A long reply scrolls rather than pushing the rest out of the window.
    const h = m.kind === "ai" ? clamp(height - CHAT_TOP_ROOM - (total - m.nh), 56, m.nh) : m.nh;
    const scroll = h < m.nh;
    m.card.classList.toggle("scroll", scroll);
    // Scrolled while the card was catching up with what is in it. Up and down the
    // browser brings it back itself as the card grows: with its border counted it has
    // nothing left to scroll at rest, and setting it here would jump to the top.
    m.card.scrollLeft = 0;
    const w = m.nw + (scroll ? 8 : 0);
    const to = { y, w, h, s: 1, o: 1 };
    // A new bubble pops up from just below where it belongs.
    if (!m.sp) m.sp = { y: new Spring(y - 18, MOVE), w: new Spring(w, SIZE), h: new Spring(h, SIZE), s: new Spring(0.5, POP), o: new Spring(0, FADE) };
    for (const k in to) m.sp[k].to = to[k];
    if (scroll && m === chat.reply && chat.phase === "typing") m.card.scrollTop = m.card.scrollHeight;
    y += h + CHAT_GAP;
  }
  animate();
}

/**
 * A bubble's left edge, and its tail's place across from that. A short bubble grows from
 * its tail beside the pet across towards the other side, the reply rightwards and the
 * user's side leftwards; once it reaches CHAT_REACH past the middle it grows out on its
 * own side instead, so long replies stay on the left and long messages on the right.
 * The middle is the pet's (`petX`), which near a side of the screen isn't the column's.
 * The tail stays put, sliding along the bubble (clear of the rounded corners) only
 * when the bubble can't move any further.
 */
function placeX(m, w) {
  const mid = petX;
  const room = Math.max(0, chatWidth - w);
  if (m.kind === "ai") {
    const tail = mid - TAIL_REACH;
    const x = clamp(Math.min(tail - TAIL_INSET, mid + CHAT_REACH - w), 0, room);
    return [x, clamp(tail - x, 21, Math.max(21, w - 17))];
  }
  const tail = mid + TAIL_REACH;
  const x = clamp(Math.max(tail + TAIL_INSET - w, mid - CHAT_REACH), 0, room);
  return [x, clamp(tail - x, 17, Math.max(17, w - 21))];
}

let animating = false;
let lastFrame = 0;
let chatWidth = 0;
/** The pet's middle across the chat's column. */
let petX = 150;
let lastHits = 0;

function animate() {
  if (animating) return;
  animating = true;
  lastFrame = performance.now();
  requestAnimationFrame(frame);
}

function frame(t) {
  const dt = Math.min(0.05, (t - lastFrame) / 1000);
  lastFrame = t;
  let moving = false;
  const below = chatEl.classList.contains("below");
  for (const m of msgs) {
    if (!m.sp) continue; // not laid out yet
    const sp = Object.values(m.sp);
    // Small fixed steps keep the stiff springs stable whatever the frame rate.
    for (let left = dt; left > 1e-6; left -= 1 / 240) for (const s of sp) s.step(Math.min(left, 1 / 240));
    for (const s of sp) {
      if (s.still) {
        s.v = s.to;
        s.vel = 0;
      } else moving = true;
    }
    if (m.gone && m.sp.o.v < 0.03) {
      m.el.remove();
      msgs.delete(m);
      if (!msgs.size) pet.renderBubble(); // whatever the chat kept out of the way comes back
      continue;
    }
    const { y, w, h, s, o } = m.sp;
    const [width, height] = [Math.max(0, w.v), Math.max(0, h.v)];
    const [x, tail] = placeX(m, width);
    m.el.style.width = `${width}px`;
    m.el.style.height = `${height}px`;
    m.el.style.setProperty("--tail-x", `${tail}px`);
    // Grows out of, and shrinks back into, the tip of its tail; stacked up away from the
    // pet, or, below it, down.
    m.el.style.transformOrigin = below ? `${tail}px -14px` : `${tail}px ${height + 14}px`;
    m.el.style.transform = `translate(${x}px, ${below ? y.v : -y.v}px) scale(${s.v})`;
    m.el.style.opacity = clamp(o.v, 0, 1);
  }
  if (t - lastHits > 120 || !moving) {
    lastHits = t;
    pet.queueHitRects();
  }
  animating = moving;
  if (moving) requestAnimationFrame(frame);
}

/** What the pet does while chatting, all at one desk. */
export function chatSlug() {
  if (chat.stack.some((m) => m.kind === "compose")) return ANIMS.chatListen[0];
  const web = chat.reply?.web.find((w) => w.state === "busy");
  if (web) return (web.how === "read" ? ANIMS.chatRead : ANIMS.chatSearch)[0];
  if (chat.phase === "waiting") return ANIMS.chatPonder[0];
  if (chat.phase === "typing") return ANIMS.chatTyping[0];
  return ANIMS.chatIdle[0];
}

/** Focuses the unseen box for the next message, opening one if need be. */
function focusStandby() {
  (chat.standby || openCompose(true)).input.focus({ preventScroll: true });
}

/** Closes a chat left alone. */
export function tidyChat(t) {
  // Left open with nothing going on, the chat would keep bubbles and reminders away
  // for good.
  if (!chat) return;
  // An open box counts only while something is typed in it or the pet has focus:
  // opened and then clicked away from, it would hold the chat open forever.
  const composing = chat.stack.some((m) => m.kind === "compose" && (m.input?.value.trim() || document.hasFocus()));
  if (chat.phase !== "idle" || composing) chat.quietSince = t;
  else if (t - chat.quietSince >= CHAT_IDLE_MS) closeChat();
}

/** `p`: what the chat does things with (pet.js, `pet`). */
export function startChat(p) {
  pet = p;
  document.addEventListener("keydown", (e) => {
    if (!chat || chat.stack.some((m) => m.kind === "compose")) return;
    if (e.key === "Escape") return closeChat();
    // A key typed with the reply up but the box not focused: into the box it goes, input
    // methods' keys included. Only while the pet has kept the focus since the message was
    // sent; not a key meant for a focused button or link, nor while the chat is moved aside.
    const ime = e.key === "Process" || e.keyCode === 229;
    const typed = (ime || (e.key.length === 1 && e.key !== " ")) && !e.ctrlKey && !e.metaKey && !e.altKey;
    if (!typed || !chat.attended || e.target.closest?.("button, a")) return;
    if (chat.phase === "idle" && !chatEl.classList.contains("away")) focusStandby();
  });
  // A click on a reply takes the focus from the unseen box: it goes straight back, so that
  // an input method composes in the box from the first key. Not while text is selected.
  chatEl.addEventListener("pointerup", (e) => {
    if (!chat || chat.phase !== "idle" || chatEl.classList.contains("away") || !document.hasFocus()) return;
    if (chat.stack.some((m) => m.kind === "compose") || e.target.closest("button, a") || !getSelection().isCollapsed) return;
    chat.attended = true; // clicked on, so being looked at
    focusStandby();
  });
  // Links in a reply open in the browser, not in the pet's page.
  chatEl.addEventListener("click", (e) => {
    const a = e.target.closest("a[href]");
    if (!a) return;
    e.preventDefault();
    invoke("open_link", { url: a.getAttribute("href") });
  });
  window.addEventListener("blur", dropStandby);
  window.addEventListener("resize", fitChat);
  // The bubbles ride along when the drawing under them changes height, and a long reply
  // is fitted to the room it has then.
  chatEl.addEventListener("transitionend", (e) => {
    if (e.target === chatEl) layoutChat();
    pet.queueHitRects();
  });
}
