// With the AI chat on, a double click opens a box above the pet for talking to a model
// (src-tauri/src/ai.rs); while the chat is open a single click opens it again. The
// bubbles stack up from the pet: the user's message on the right, the reply on the
// left. Following the chat as it goes, two are up at most: a sent message floats off
// once its reply is in, and the last reply once the next message goes out. The wheel
// over the bubbles looks back through the whole chat a turn (a question and its reply)
// at a time, with half of the bubble either side of it faded in. A bubble can be
// copied, and a message edited and sent again, which stops the reply under way and
// drops what came after the message. The conversation lives here only until the chat
// is closed.
//
// Every bubble moves on springs rather than CSS transitions, so that a bubble pushed
// again mid-flight carries on smoothly from wherever it is.

import { MIN, now, pick, el, clamp } from "./util.js";
import { turnsOf, stepTurn, cutAt, trimCount, replyKept, boxHolds, wheelHolds, replyText, fixInSettings } from "./thread.js";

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
/** How much of the bubble either side of the turn on show is in: half of it, within these. */
const PEEK_MIN = 18;
const PEEK_MAX = 36;
/** How faint those halves are. */
const PEEK_FADE = 0.55;
/** Wheel travel (px) for a step through the chat; a mouse wheel's notch goes well past it. */
const WHEEL_STEP = 50;
/** After a step the wheel waits this long, so that a flick doesn't fly through the chat. */
const WHEEL_REST_MS = 150;
/** Scrolled to the end of a long reply (or of the box), the wheel goes on to step through
 *  the chat only once it has paused this long. */
const WHEEL_LATCH_MS = 250;
/** However long a touchpad's flick coasts on, after this long since its step the wheel
 *  can step again. */
const WHEEL_FLICK_MS = 1000;
/** Bubbles a chat keeps to look back through; the oldest turns go past this. */
const CHAT_ITEMS_MAX = 80;
let pet = null;
// items: every bubble of the chat, oldest first; stack: those up while following the chat,
// top to bottom; browse: the turn on show while looking back, null while following;
// editing: a message being edited; folded: the last of the items that went into a summary.
export let chat = null; // { seq, req, history: [{ role, text, tail }], items, stack, browse, editing, folded, phase, reply, quietSince, ... }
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
const COPY_ICON =
  '<svg class="i-copy" viewBox="0 0 16 16" aria-hidden="true"><rect x="5.5" y="5.5" width="8" height="8" rx="2"/><path d="M10.5 3.2A1.7 1.7 0 0 0 8.8 1.5H4.2a1.7 1.7 0 0 0-1.7 1.7v4.6a1.7 1.7 0 0 0 1.7 1.7"/></svg><svg class="i-ok" viewBox="0 0 16 16" aria-hidden="true"><path d="M3 8.5 6.5 12 13 4.5"/></svg>';
const EDIT_ICON = '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M10.2 2.8a1.6 1.6 0 0 1 2.3 0l.7.7a1.6 1.6 0 0 1 0 2.3L6 13H3v-3z"/><path d="M9 4l3 3"/></svg>';

/** `opener`: what the pet said to start the chat, when it brought something up. */
export function openChat(opener = "") {
  if (chat) return chatPoke();
  pet.attend();
  // looked: it has looked at the screen, so links aren't opened for the rest of the chat.
  // log: the whole chat, which history (sent as context) is only the end of, for memory
  // to go over once it closes; searched: it went online at some point. today, day: the day
  // it started, which stays what the model is told.
  const started = { today: pet.todayText(), day: pet.memDay(), saidAt: 0 };
  const thread = { items: [], stack: [], browse: null, went: "near", editing: null, folded: -1, letGo: null, hadBox: false };
  chat = { seq: ++chatSeq, req: 0, history: [], ...thread, phase: "idle", reply: null, quietSince: now(), looked: false, opener, log: [], searched: false, ...started };
  if (opener) {
    const m = addMsg("ai");
    m.full = opener;
    m.body.append(el("div", "text", opener));
  }
  openCompose();
}

/** A click on the pet while the chat is open. */
export function chatPoke() {
  // Back to the chat as it goes, unless a message further back is being edited.
  if (chat.browse !== null && !chat.editing) {
    chat.browse = null;
    chat.went = "near";
    layoutChat();
  }
  const compose = composing();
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

/** The chat is closing: memory goes over it once for what to remember, if anything was said
 *  and answered. With the chat as it was sent along up to the last reply, so that it is asked
 *  where the provider has the chat cached; with only the user's words where replies may tell
 *  what was on the screen or on a page (the backend picks). */
function reflectChat() {
  if (!pet.memOn() || !chat.log.some((t) => t.role === "assistant")) return;
  const last = chat.history.findLastIndex((h) => h.role === "assistant");
  invoke("memory_reflect", {
    chat: chat.seq,
    history: chat.history.slice(0, last + 1),
    log: { turns: chat.log, private: chat.looked || chat.searched, opener: chat.opener, today: chat.today },
    day: chat.day,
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

/** Gives back the entry, for the bubble to keep (an edit cuts the log back to it). */
function logChat(role, text) {
  const entry = { role, text };
  chat.log.push(entry);
  if (chat.log.length > CHAT_LOG_MAX) chat.log.splice(0, chat.log.length - CHAT_LOG_MAX);
  return entry;
}

export function closeChat() {
  if (!chat) return;
  reflectChat();
  invoke("ai_cancel");
  for (const m of msgs) if (!m.gone) leave(m, "down");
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
  node.append(actions(m));
  // Half a bubble past the turn on show: a click steps the chat on to it.
  node.addEventListener("click", (e) => {
    if (m.peek && !e.target.closest("button, a")) browseBy(m.peek === "far" ? -1 : 1);
  });
  // The copy and edit buttons show with the cursor on the bubble, and take clicks only
  // then. Not by :hover, which stays on when a quick flick away turns the window
  // click-through before the page sees the cursor leave (cursorOut).
  node.addEventListener("pointerenter", () => hover(m, true));
  node.addEventListener("pointermove", () => hover(m, true));
  node.addEventListener("pointerleave", () => hover(m, false));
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
  if (kind === "ai") chat.items.push(m);
  return m;
}

/** The cursor came onto bubble `m`, or went off it. */
function hover(m, on) {
  if (m.el.classList.contains("hover") === on) return;
  m.el.classList.toggle("hover", on);
  pet.queueHitRects();
}

/** The cursor left everywhere on the window that takes clicks (main.rs), so it is on no
 *  bubble, whatever the page last saw. */
export function cursorOut() {
  let any = false;
  for (const m of msgs) any = m.el.classList.contains("hover") || any;
  if (!any) return;
  for (const m of msgs) m.el.classList.remove("hover");
  pet.queueHitRects();
}

/** The copy and edit buttons on a bubble's lower edge; edit is on the user's own only. */
function actions(m) {
  const box = el("div", "acts");
  // A click leaves the focus where it was: on a button, it would keep the buttons up
  // (:focus-within) and keys typed next out of the chat.
  box.addEventListener("mousedown", (e) => e.preventDefault());
  const copy = el("button", "copy");
  copy.title = "复制";
  copy.innerHTML = COPY_ICON;
  copy.onclick = (e) => {
    e.stopPropagation();
    copyMsg(m, copy);
  };
  const edit = el("button", "edit");
  edit.title = "编辑后重新发送";
  edit.innerHTML = EDIT_ICON;
  edit.onclick = (e) => {
    e.stopPropagation();
    editMsg(m);
  };
  box.append(copy, edit);
  return box;
}

/** What the copy button copies: the message, or the reply's Markdown as it came. */
function copyText(m) {
  if (m.kind === "me") return m.words;
  return (m.kind === "ai" && !m.error && m.full?.trim()) || "";
}

async function copyMsg(m, button) {
  await copyWith(copyText(m), button, "复制");
}

/** Copies `text`, the button showing it did for a moment; `title` is its own tooltip. */
async function copyWith(text, button, title) {
  if (!text) return;
  // The clipboard is only for the page in front.
  await invoke("chat_focus");
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    if (!copyByHand(text)) return;
  }
  button.classList.add("done");
  button.title = "已复制";
  clearTimeout(button.doneTimer);
  button.doneTimer = setTimeout(() => {
    button.classList.remove("done");
    button.title = title;
  }, 1200);
}

/** The old way, for a page the clipboard API turns down: through a selected text box. */
function copyByHand(text) {
  const was = document.activeElement;
  const t = el("textarea");
  t.value = text;
  t.style.cssText = "position: fixed; opacity: 0";
  document.body.append(t);
  t.select();
  const ok = document.execCommand("copy");
  t.remove();
  was?.focus?.({ preventScroll: true });
  return ok;
}

/**
 * The box for the next message. A standby one waits unseen, focused, for the first key
 * typed after a reply, so that typing straight away carries on the chat; it is already
 * the box being typed into, so an input method composes in it from the first key.
 */
function openCompose(standby = false) {
  // What was being typed when a question was asked again (retry) comes back, on show.
  const draft = chat.draft || "";
  chat.draft = null;
  if (draft) standby = false;
  const m = addMsg("compose", standby);
  fillCompose(m, draft);
  if (standby) {
    placeStandby(m);
    m.input.focus({ preventScroll: true });
    return m;
  }
  layoutChat();
  focusCompose(m);
  pet.render();
  return m;
}

/** Puts a text box with `text` in it and a send button into `m`: the box for the next
 *  message, or a message being edited. */
function fillCompose(m, text) {
  const input = document.createElement("textarea");
  input.rows = 1;
  input.spellcheck = false;
  input.value = text;
  const send = el("button", "send");
  send.title = "发送（Enter）；Shift+Enter 换行";
  send.disabled = !text.trim();
  send.innerHTML = SEND_ICON;
  m.body.replaceChildren(input, send);
  m.input = input;
  // Which keys send and which make a new line, on one line: the friendlier way that fits.
  // Measured as text in the box's font against its width (the body's is fixed), rather than
  // by its height, which may or may not count the placeholder.
  const font = getComputedStyle(input).font;
  const fits = (hint) => (input.clientWidth ? textWidth(hint, font) <= input.clientWidth : input.scrollHeight <= 24);
  for (const hint of [`说点什么${pet.nick()}…（Enter 发送，Shift+Enter 换行）`, "说点什么…（Enter 发送，Shift+Enter 换行）", "Enter 发送，Shift+Enter 换行"]) {
    input.placeholder = hint;
    if (fits(hint)) break;
  }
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
      else if (m === chat.editing) endEdit(m);
      else dropCompose(m);
    } else if (e.key === "Tab" && m.standby) {
      e.preventDefault(); // nothing to move on to in a box nobody can see
    }
  });
  send.onclick = () => sendChat(m);
  fitInput(m);
}

/** The box being typed into on show: the one for the next message, or a message being edited. */
const composing = () => chat.editing || chat.stack.find((m) => m.kind === "compose");

/** The user's message `m` turns back into the box with it in, to be changed and sent again
 *  (sendChat drops what came after it then). The reply under way stops straight away.
 *  Esc puts the message back as it was. */
function editMsg(m) {
  if (!chat || chat.editing || m.kind !== "me" || chatEl.classList.contains("away")) return;
  chat.editing = m;
  // Its reply just in, the message was about to float off: it stays, being edited now.
  if (chat.letGo?.asked === m) {
    clearTimeout(chat.letGo.timer);
    chat.letGo = null;
  }
  // A box for the next message on show comes back if the edit is let go.
  chat.hadBox = chat.stack.some((x) => x.kind === "compose");
  stopReply();
  // One box at a time: the one for the next message goes.
  for (const box of [chat.standby, ...chat.stack.filter((x) => x.kind === "compose")]) if (box) leave(box, "down");
  chat.standby = null;
  chat.stack = chat.stack.filter((x) => x.kind !== "compose");
  m.kind = "compose";
  m.el.classList.replace("me", "compose");
  fillCompose(m, m.words);
  layoutChat();
  focusCompose(m).then(() => m.input?.setSelectionRange(m.words.length, m.words.length));
  pet.render();
}

/** Esc in a message being edited: it goes back to what it said. */
function endEdit(m) {
  chat.editing = null;
  m.kind = "me";
  m.el.classList.replace("compose", "me");
  m.input = null;
  m.body.replaceChildren(el("div", "text", m.words));
  layoutChat();
  // The box for the next message is back as it was before the edit: on show, or unseen,
  // waiting for the first key typed.
  chat.attended = document.hasFocus();
  if (chat.hadBox) openCompose();
  else if (chat.attended && !chat.standby) openCompose(true);
  pet.render();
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
  // The reply's words, not the "继续说…" under them.
  range.selectNodeContents(r.body.querySelector(".text, .err") || r.body);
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

let measure;
/** How wide `text` is in `font`, in CSS px. */
function textWidth(text, font) {
  measure ??= document.createElement("canvas").getContext("2d");
  measure.font = font;
  return measure.measureText(text).width;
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
  if (m === chat.editing) {
    // An earlier message, edited: the chat goes back to before it, and what came after it goes.
    const i = chat.items.indexOf(m);
    chat.history = cutAt(chat.history, chat.items, i, "said", chat.folded);
    chat.log = cutAt(chat.log, chat.items, i, "logged");
    if (i <= chat.folded) chat.folded = -1; // the summary went with it
    for (const x of chat.items.splice(i + 1)) leave(x, "down");
    chat.editing = null;
    // The time may have been said with a message that went.
    chat.saidAt = 0;
  } else {
    chat.items.push(m);
    // A long chat lets go of its oldest turns, which can't be edited or looked back at then.
    const n = trimCount(chat.items, asks, CHAT_ITEMS_MAX);
    chat.items.splice(0, n);
    chat.folded = Math.max(-1, chat.folded - n);
  }
  // A reply that went wrong is asked again by this message, or not at all: no more "重试" under it.
  if (chat.reply?.again) {
    const acts = chat.reply.again.parentElement;
    chat.reply.again.remove();
    chat.reply.again = null;
    if (!acts?.children.length) acts?.remove();
  }
  // Back to the chat as it goes: the last reply floats off (layoutChat)...
  chat.browse = null;
  chat.stack = [m];
  // ...the box turns into the message, moving over to the right...
  m.kind = "me";
  m.words = text;
  m.el.className = "msg me";
  m.el.querySelector(".x")?.remove();
  m.input = null;
  m.body.replaceChildren(el("div", "text", text));
  // ...and the reply comes up from below, pushing it up.
  const r = addMsg("ai");
  Object.assign(r, { full: "", shown: "", buffer: "", chip: null, text: null, looked: false, blind: false, web: [], ended: false, error: null });
  r.body.append(dots());
  chat.reply = r;
  // Once a chat, even if its first question goes unanswered and out of the log.
  if (!chat.counted) pet.remember("chat");
  chat.counted = true;
  m.logged = logChat("user", text);
  const asked = { role: "user", text };
  m.said = asked;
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
  const sight = r.blind ? "这个模型看不了图" : r.looked && (done ? "看了一眼屏幕" : "瞄一眼屏幕…");
  const web = ["search", "link", "read"].map((how) => webWords(r, how));
  const set = r.set && "改了设置";
  const short = { busy: "聊得太长，压缩一下…", answering: "压缩好了，接着回答…", done: "压缩了太长的内容" }[r.short];
  // Stopped halfway, it isn't kept as said (finishReply): the model won't know of it.
  const stop = r.stopped && "停下了，这轮没记下";
  return [short, sight, ...web, set, stop].filter(Boolean).join(" · ");
}

/** One way of going online ("search", "link", "read") in a few words: which time it is
 *  while one is under way, then how many came back, or that none did. */
function webWords(r, how) {
  const all = r.web.filter((w) => w.how === how);
  const n = all.length;
  const got = all.filter((w) => w.state === "done").length;
  if (!n) return "";
  if (all.some((w) => w.state === "busy")) {
    return { search: n > 1 ? `搜第 ${n} 次…` : "搜一下…", link: "打开链接…", read: n > 1 ? "接着读网页…" : "读网页…" }[how];
  }
  if (!got) return { search: "没搜成", link: "没打开链接", read: "没读成" }[how];
  if (got === 1) return { search: "搜了一下", link: "看了链接", read: "读了网页" }[how];
  return { search: `搜了 ${got} 次`, link: `看了 ${got} 个链接`, read: `读了 ${got} 次网页` }[how];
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
    // What came before this question is a summary now: an edit further back starts the
    // chat over (cutAt), one of this question goes back to just before its entry.
    const asked = chat.items.indexOf(r) - 1;
    chat.folded = asked - 1;
    if (chat.items[asked]) chat.items[asked].said = text.findLast((h) => h.role === "user");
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
  // While it is still coming, a link or "**" half there waits to show until it closes.
  const text = replyText(r);
  try {
    drawBlocks(r.text, renderMarkdown(text, r.redraw));
  } catch {
    r.text.textContent = text; // whatever trips the renderer, the reply still shows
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
  while (same < fresh.length && same < old.length && asDrawn(old[same]).isEqualNode(fresh[same])) same++;
  for (const n of old.slice(same)) n.remove();
  box.append(...fresh.slice(same));
}

/** Block `n` as renderMarkdown drew it: a code block's button that just copied (copyWith)
 *  shows it a while longer, and the block isn't drawn again for that. */
function asDrawn(n) {
  if (!n.querySelector?.(".code-copy.done")) return n;
  const c = n.cloneNode(true);
  for (const b of c.querySelectorAll(".code-copy.done")) {
    b.classList.remove("done");
    b.title = "复制代码";
  }
  return c;
}

/** Once the reply has come in and been typed out: the message it answers floats off. */
function finishReply(r) {
  if (!r.ended || r.buffer || r.finished || chat?.reply !== r) return;
  r.finished = true;
  // Typed out before it ended, its last line was drawn settled: now it is drawn whole.
  if (r.text && !r.error && r.full.trim()) showReply(r);
  if (r.error || !r.full.trim()) {
    chat.history.pop(); // the question goes unanswered
    chat.log.pop(); // nor is it gone over for memory
    chat.saidAt = 0; // and the time may have gone with it
    const err = el("div", r.stopped ? "err stopped" : "err", r.error || (r.stopped ? "停下了" : "唔…一时不知道说啥了"));
    // Not answered: the question stays up, to be asked again as it was; the settings are
    // offered only when they are what's wrong.
    r.failed = !r.stopped;
    if (r.failed) {
      const acts = el("div", "err-acts");
      r.again = linkButton("重试", () => retry(r));
      acts.append(r.again);
      if (fixInSettings(r.error)) acts.append(linkButton("去设置看看", () => invoke("open_settings")));
      err.append(acts);
    }
    if (r.error) pet.playOnce(pick(ANIMS.toolError), { force: true, minMs: 1500 });
    r.body.replaceChildren(err);
  } else if (!replyKept(r)) {
    // Declined, or stopped halfway (cut off, it may have been the model still thinking):
    // neither the question nor what it said goes on as context, nor to memory.
    chat.history.pop();
    chat.log.pop();
    chat.saidAt = 0;
  } else {
    r.said = { role: "assistant", text: r.full.trim() };
    chat.history.push(r.said);
    r.logged = logChat("assistant", r.full.trim());
  }
  chat.phase = "idle";
  // Typing straight away carries on the chat, unless the focus went elsewhere at any
  // point since the message was sent, or text in the reply is being selected.
  if (chat.attended && document.hasFocus() && getSelection().isCollapsed && !chat.standby && !chat.editing) openCompose(true);
  // Stopped for an edit of its message, which stays up, as it was, if the edit is let go.
  // Not answered, it stays up too, over the error, to be tried again.
  const asked = chat.stack.find((m) => m.kind === "me");
  layoutChat(); // "继续说…" comes under the reply
  if (asked === chat.editing || r.failed) return pet.render();
  // Kept, so that an edit of it in the meantime keeps it up (editMsg).
  const timer = setTimeout(() => {
    if (!chat || chat.letGo?.timer !== timer) return;
    chat.letGo = null;
    if (!chat.stack.includes(asked) || asked === chat.editing) return;
    chat.stack = chat.stack.filter((m) => m !== asked);
    layoutChat();
  }, 450);
  chat.letGo = { timer, asked };
  pet.render();
}

/** A button that reads as a link, in a reply that went wrong. */
function linkButton(text, onClick) {
  const b = el("button", "link", text);
  b.onclick = (e) => {
    e.stopPropagation();
    onClick();
  };
  return b;
}

/** Asks again what went unanswered: the message is sent again as it was, as an edit of it
 *  would be, the error going with what came after it. */
function retry(r) {
  if (!chat || chat.reply !== r || chat.phase !== "idle" || chat.editing || chatEl.classList.contains("away")) return;
  const asked = chat.items[chat.items.indexOf(r) - 1];
  if (asked?.kind !== "me") return;
  // Whatever is typed in the box for the next message waits for the answer, and comes back.
  const draft = [...chat.stack, chat.standby].find((x) => x?.kind === "compose")?.input?.value;
  editMsg(asked);
  sendChat(asked);
  if (draft?.trim()) chat.draft = draft;
}

/** Under the reply that ends the chat so far, while no box for the next message is on show:
 *  a faint "继续说…" that opens one (typing does too, while the pet has kept the focus). */
function showMore() {
  const last = chat.stack.at(-1);
  const on = chat.phase === "idle" && chat.browse === null && !chat.editing && last?.kind === "ai" ? last : null;
  for (const m of msgs) {
    if (m.kind !== "ai") continue;
    if (m !== on) {
      m.more?.remove();
      continue;
    }
    if (!m.more) {
      m.more = el("button", "more", "继续说…");
      m.more.title = "接着聊（直接打字也行）";
      m.more.onclick = (e) => {
        e.stopPropagation();
        chatPoke();
      };
    }
    if (m.more.parentNode !== m.body) m.body.append(m.more);
  }
}

/** The reply under way stops where it is, keeping what has come of it. */
function stopReply() {
  const r = chat.reply;
  if (!r || r.finished) return;
  if (!r.ended) {
    invoke("ai_cancel");
    chat.req = ++chatReq; // whatever is still on its way from it is let go
    r.ended = r.stopped = true;
    for (const w of r.web) if (w.state === "busy") w.state = "fail";
    if (r.short === "busy" || r.short === "answering") r.short = null;
  }
  // What has come in shows all at once.
  typing.delete(r);
  if (r.text) {
    r.shown = r.full;
    r.buffer = "";
    showReply(r);
    if (r.stopped) setChip(r, chipFor(r));
  }
  finishReply(r);
}

/** Off it goes: floating up past the rest, sliding down towards the pet as the chat is
 *  looked back through, or back down into the pet. One still in the chat can come back. */
function leave(m, way) {
  m.gone = true;
  m.el.classList.add("gone");
  m.el.classList.remove("hover"); // out of the DOM, it wouldn't hear the cursor leave
  if (!m.sp) {
    m.el.remove();
    msgs.delete(m);
    return;
  }
  if (way === "up") {
    m.sp.y.to += 24;
    m.sp.s.to = 0.92;
  } else if (way === "near") {
    m.sp.y.to -= 24;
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

/** Whether a bubble is the user's: a message, or one being edited. */
const asks = (m) => m.kind === "me" || m === chat.editing;

/** Where a bubble comes in the chat; the box for the next message is after all of it. */
function order(m) {
  const i = chat.items.indexOf(m);
  return i < 0 ? Infinity : i;
}

/** The bubbles on show, oldest first: following the chat, those up as it goes; looking
 *  back, a turn with half of the bubble either side of it (`peek`: "far" the older one,
 *  "near" the newer), and the box for the next message under them. */
function onShow() {
  const turns = chat.browse === null ? [] : turnsOf(chat.items, asks);
  const k = chat.browse;
  if (!turns[k]) {
    chat.browse = null;
    return chat.stack.map((m) => ({ m }));
  }
  const list = turns[k].map((m) => ({ m }));
  if (k > 0) list.unshift({ m: turns[k - 1].at(-1), peek: "far" });
  if (k + 1 < turns.length) list.push({ m: turns[k + 1][0], peek: "near" });
  const box = chat.stack.find((m) => m.kind === "compose");
  if (box) list.push({ m: box });
  return list;
}

/** One turn back through the chat (`dir` -1) or on (1). */
function browseBy(dir) {
  chat.quietSince = now();
  const turns = turnsOf(chat.items, asks);
  const whole = turns.length > 0 && turns.at(-1).every((m) => chat.stack.includes(m));
  // Not while a message is being edited: it would go out of sight with the box focused.
  const to = chat.editing ? undefined : stepTurn(chat.browse, dir, turns.length, whole);
  if (to === undefined) return nudge(dir);
  chat.browse = to;
  chat.went = dir < 0 ? "far" : "near";
  layoutChat();
}

/** No further that way: the bubbles give a little tug and settle back. */
function nudge(dir) {
  for (const m of msgs) if (m.sp && !m.gone) m.sp.y.vel += dir * 70;
  animate();
}

/** Where each bubble should be, from the pet out, given what is in it now. */
export function layoutChat() {
  if (!chat) return;
  showMore();
  const list = onShow();
  const on = new Set(list.map((e) => e.m));
  const first = list.length ? order(list[0].m) : Infinity;
  for (const m of msgs) if (!m.gone && !m.standby && !on.has(m)) leave(m, order(m) < first ? "up" : "near");
  if (!list.length) return animate();
  // What comes back on show comes in from beyond what stays: from further up the chat or
  // further down it, or, with nothing staying, from the way it was stepped through.
  const staying = list.filter((e) => e.m.el.isConnected && !e.m.gone).map((e) => order(e.m)).filter(Number.isFinite);
  const top = Math.min(...staying);
  for (const { m, peek } of list) {
    if (m.gone) {
      // Back before it was quite gone: on from wherever it got to.
      m.gone = false;
      m.el.classList.remove("gone");
    }
    if (!m.el.isConnected) {
      chatEl.append(m.el);
      msgs.add(m);
      m.sp = null;
      m.enter = staying.length ? (order(m) < top ? "far" : "near") : chat.went;
      if (m.text) showReply(m); // a formula's script may have loaded while it was away
    }
    m.peek = peek || null;
    m.nw = Math.ceil(m.body.offsetWidth) + 2 * CARD_BORDER;
    m.nh = Math.ceil(m.body.offsetHeight) + 2 * CARD_BORDER;
    m.vh = peek ? clamp(Math.round(m.nh / 2), PEEK_MIN, PEEK_MAX) : m.nh;
  }
  const total = list.reduce((sum, e) => sum + e.m.vh + CHAT_GAP, -CHAT_GAP);
  pet.pickSide(chatEl, total + CHAT_TOP_ROOM);
  const below = chatEl.classList.contains("below");
  const width = chatEl.clientWidth;
  const height = chatEl.clientHeight;
  chatWidth = width;
  // One close button, on the top whole bubble that has one; one tail, on the bubble next
  // to the pet, if it is a whole one.
  const closer = list.find((e) => !e.peek && e.m.el.querySelector(":scope > .x"))?.m;
  const last = list.at(-1).m;
  for (const { m } of list) {
    m.el.classList.toggle("nox", m !== closer);
    m.el.classList.toggle("tailless", m !== last || Boolean(m.peek));
    // Of half a bubble, the end towards the rest shows: above the pet the older one's
    // bottom and the newer one's top, below it the other way round.
    const cutTop = Boolean(m.peek) && (m.peek === "far") !== below;
    m.el.classList.toggle("peek", Boolean(m.peek));
    m.el.classList.toggle("cut-top", cutTop);
    m.el.classList.toggle("cut-bottom", Boolean(m.peek) && !cutTop);
    m.el.classList.toggle("noacts", !copyText(m));
  }
  let y = 0;
  for (const { m } of [...list].reverse()) {
    // A long reply scrolls rather than pushing the rest out of the window.
    const h = m.peek ? m.vh : m.kind === "ai" ? clamp(height - CHAT_TOP_ROOM - (total - m.vh), 56, m.nh) : m.nh;
    const scroll = !m.peek && h < m.nh;
    m.card.classList.toggle("scroll", scroll);
    // Scrolled while the card was catching up with what is in it. Up and down the
    // browser brings it back itself as the card grows: with its border counted it has
    // nothing left to scroll at rest, and setting it here would jump to the top.
    m.card.scrollLeft = 0;
    if (m.peek) m.card.scrollTop = 0; // a long reply cut to its start
    const w = m.nw + (scroll ? 8 : 0);
    const to = { y, w, h, s: 1, o: m.peek ? PEEK_FADE : 1 };
    if (!m.sp) {
      // A new bubble pops up from just below where it belongs; one back on show slides in
      // from the side it comes from.
      const from = { far: 22, near: -22 }[m.enter] ?? -18;
      m.sp = { y: new Spring(y + from, MOVE), w: new Spring(w, SIZE), h: new Spring(h, SIZE), s: new Spring(m.enter ? 0.96 : 0.5, POP), o: new Spring(0, FADE) };
      m.enter = null;
    }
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
      m.sp = null; // back on show later, it comes in afresh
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
  if (composing()) return ANIMS.chatListen[0];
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
  // An open box counts only while something is typed in it (a message being edited:
  // changed) or the pet has focus: opened and then clicked away from, it would hold the
  // chat open forever.
  if (chat.phase !== "idle" || boxHolds(composing(), chat.editing, document.hasFocus())) chat.quietSince = t;
  else if (t - chat.quietSince >= CHAT_IDLE_MS) closeChat();
}

/** Whether `box` can scroll any further `dy`'s way. */
const canScroll = (box, dy) => (dy < 0 ? box.scrollTop > 0 : box.scrollTop + box.clientHeight < box.scrollHeight - 1);

/** `p`: what the chat does things with (pet.js, `pet`). */
export function startChat(p) {
  pet = p;
  document.addEventListener("keydown", (e) => {
    if (!chat || composing()) return;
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
    if (composing() || e.target.closest("button, a") || !getSelection().isCollapsed) return;
    chat.attended = true; // clicked on, so being looked at
    focusStandby();
  });
  // The wheel over the bubbles steps through the chat a turn at a time; over a long reply
  // or the box, it scrolls that first.
  let wheelSum = 0;
  let wheelRest = 0;
  let steppedAt = 0;
  let latched = false;
  // While the turns since the last step die away (wheelHolds), they are its coast.
  let coasting = false;
  let lastDy = 0;
  chatEl.addEventListener(
    "wheel",
    (e) => {
      if (!chat || chatEl.classList.contains("away")) return;
      const dy = e.deltaY * ([1, 40, 400][e.deltaMode] ?? 1);
      if (Math.abs(e.deltaX) > Math.abs(dy)) return; // across a table or a formula
      const inner = e.target.closest("textarea, .card.scroll");
      if (inner && canScroll(inner, dy)) {
        wheelSum = 0;
        wheelRest = now() + WHEEL_LATCH_MS;
        latched = true;
        return;
      }
      e.preventDefault();
      const was = lastDy;
      lastDy = dy;
      if (now() < wheelRest) {
        // The same turn of the wheel that scrolled to the end, or the coast of a flick
        // that stepped: no further till it pauses, or the coast stops dying away.
        if (latched) wheelRest = now() + WHEEL_LATCH_MS;
        else if (coasting && wheelHolds(dy, was)) wheelRest = Math.min(now() + WHEEL_REST_MS, steppedAt + WHEEL_FLICK_MS);
        else coasting = false;
        return;
      }
      latched = false;
      wheelSum += dy;
      if (Math.abs(wheelSum) < WHEEL_STEP) return;
      // Down goes to what is lower down: newer turns above the pet, older ones below it.
      const down = wheelSum > 0;
      browseBy(down === !chatEl.classList.contains("below") ? 1 : -1);
      wheelSum = 0;
      steppedAt = now();
      coasting = true;
      wheelRest = now() + WHEEL_REST_MS;
    },
    { passive: false },
  );
  // Links in a reply open in the browser, not in the pet's page; a code block's button
  // copies the code.
  chatEl.addEventListener("click", (e) => {
    const copy = e.target.closest(".code-copy");
    if (copy) {
      e.stopPropagation();
      copyWith(copy.parentElement.querySelector("pre")?.textContent, copy, "复制代码");
      return;
    }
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
