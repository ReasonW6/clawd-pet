// With the AI chat on, a double click opens a box above the pet for talking to a model
// (src-tauri/src/ai.rs); while the chat is open a single click opens it again. The
// bubbles stack up from the pet: the user's message on the right, the reply on the
// left. Following the chat as it goes, two are up at most: a sent message floats off
// once its reply is in, and the last reply once the next message goes out. The wheel
// over a long reply scrolls that first, in its card; from its end on, after a tug, and over
// shorter ones straight away, it scrolls back through the whole chat, which is one long strip
// then with a bar beside it for where in it that is. A bubble can be copied, and a message edited
// and sent again, which stops the reply under way and drops what came after the message.
// Files dropped on the pet go into the box and along with the message, as do those whose
// path the message has in it, and words picked in a bubble to be quoted (quote.js).
// The conversation lives here only until the chat is closed.
//
// A reply has a line on top saying what it is at, and shows what it did on the way (a
// search, a look at the screen) in among its words, those of one kind in a row as one. Once
// it is done, all but the answer folds up under that line, which opens it again. One that
// breaks off keeps what there is of it, and can go on from there. Its box comes in three
// sizes (boxes.js): it starts small, and is blown up like a balloon as it fills.
//
// Every bubble moves on springs rather than CSS transitions, so that a bubble pushed
// again mid-flight carries on smoothly from wherever it is.

import { MIN, now, pick, el, clamp } from "./util.js";
import { cutAt, putShorter, foldedAfter, trimCount, replyKept, brokeOff, replyFate, unsay, boxHolds, keepPlace, wheelStop, replyText, fixInSettings, partsOf, grouped, answerIn, quotesOf } from "./thread.js";
import { art, headWords, rowWords, detailOf, aboutAll, foundOf, stateOf, countOf, took, triedLast, online, addStepTo, passSteps, outOn, shortening, endSteps, failLooks, retryGoesOn, retried, settleClaude } from "./steps.js";
import { chips, mayNameFile, nameOf } from "./files.js";
import { labels, withLinks, pagesUsed, spotIn, atSpot } from "./cites.js";
import { tell, report } from "./trouble.js";
import { SMALL_ROOM, sizesOn, columnOf, fitting, growsIn } from "./boxes.js";
import { startIcons } from "./icons.js";
import { wordsIn, pickedWords, unpick, placePick, pickRect, startPick, waiting } from "./quote.js";
import { startPeek, peek, repeek, peeksAt, peekUp, unpeek, stayPeeking, peekRect, placePeek, intoPeek, peekKeys, swapWords, drawSources, drawSearches, drawPictures, drawTrouble } from "./peek.js";

const { invoke } = window.__TAURI__.core;
const chatEl = document.getElementById("chat");

const CHAT_GAP = 10;
/** The card's border (style.css) goes around the body, so a card is this much bigger
 *  than its body on each side. A card any smaller could be scrolled, by the caret say,
 *  and stay that way with its colour no longer reaching its bottom. */
const CARD_BORDER = 2;
/** Room past the bubble furthest from the pet for its close button. */
const CHAT_TOP_ROOM = 12;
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
/** Looking back, the bubbles fade out over this much where the chat goes on past the view,
 *  less in a view so short that little else would be left of it (`fade`, a share of it). */
const VIEW_FADE = 22;
const VIEW_FADE_SHARE = 0.14;
/** What of a bubble is drawn over and under it (its shadow, its tail: style.css) goes no
 *  further than this, and what is beside it (its buttons) no further than SIDE_ROOM. */
const CUT_ROOM = 24;
const SIDE_ROOM = 79;
/** What the buttons beside a bubble take: stop (while it is under way), again and copy on the
 *  right of a reply, edit and copy on the left of a message (style.css `.acts`, and the
 *  bubbles' max-width). */
const ACTS_ROOM = { ai: 71, me: 52 };
/** On its way from a bubble to its buttons (aimAt), the cursor may stray this far, and stop
 *  getting nearer for this long. */
const AIM_SLACK = 14;
const AIM_MS = 450;
/** A reply just over, its buttons may have moved: a click this soon after was meant for stop. */
const LATE_MS = 500;
/** The scrollbar in the card of a long reply (style.css). */
const SCROLLBAR = 8;
/** The part of the column the small bubbles are in, the pet in the middle of it. */
const LANE = 300;
/** A reply's box takes this long (ms) to get to another size (when it does, boxes.js has). */
const BLOW_MS = 900;
/** How long its words as they were before take to go, off those laid out afresh under them
 *  (style.css `ghost`). */
const GHOST_MS = 400;
/** What a box is to have to spare once its reply is done, for what comes under it: the box for
 *  the next message. */
const NEXT_BOX = 46;
/** What was opened in a reply under way is stayed with until the cursor has been off the reply
 *  this long (ms); then its newest words are followed again. */
const STAY_MS = 2200;
/** One turn of the wheel goes no further than this much of the view, so that the eye keeps
 *  the line it was on: the view may be only some eight lines long. */
const WHEEL_REACH = 0.4;
/** At the end of a long reply the wheel tugs at it, up to TUG_REACH px, and it springs back
 *  after TUG_MS; turned on by this much, it goes on to the rest of the chat. Only once the
 *  turn of the wheel that got there is over, though: a flick, or a trackpad's glide, goes on
 *  for a second or two, but with no break of GESTURE_GAP_MS between its steps. What it was
 *  turned counts for TUG_KEPT_MS. */
const TUG = 150;
const TUG_REACH = 30;
const TUG_MS = 260;
const GESTURE_GAP_MS = 120;
const TUG_KEPT_MS = 1200;
/** With what came before folded away, the wheel pulls at the bubbles on show first, up to
 *  PULL_REACH px; turned by PULL_FULL, some three notches, the rest of the chat comes. */
const PULL_REACH = 24;
const PULL_FULL = 220;
/** The bubbles that come then do so one after the other, the nearest first (seconds). */
const COME_EVERY = 0.07;
const COME_LAST = 0.35;
/** The close button, looking back, is on the furthest reply with this much of it in view. */
const CLOSE_MIN = 40;
/** Scrolled back on to the newest end, the chat is followed as it goes again once the wheel has
 *  rested this long. */
const LAND_MS = 1000;
/** Bubbles a chat keeps to look back through; the oldest turns go past this. */
const CHAT_ITEMS_MAX = 80;
/** The line over a reply keeps saying a thing at least this long, so that steps over in no
 *  time don't flicker past. */
const HEAD_MS = 700;
/** With nothing new to type for this long, a reply is being thought about again. */
const WRITE_MS = 900;
/** How long the words the line said before take to go (style.css `head-out`). */
const HEAD_OUT_MS = 320;
let pet = null;
// items: every bubble of the chat, oldest first; stack: those up while following the chat,
// top to bottom; browse: where looking back through it is (lookBack), null while following;
// editing: a message being edited; folded: the last of the items that went into a summary.
// held: files given while there was no box for them, which go into the next one.
export let chat = null; // { seq, req, history: [{ role, text, tail, files, pages }], items, stack, browse, editing, folded, phase, reply, quietSince, ... }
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
  /** Moves on by `dt` s, coming to rest once it is as good as there. Whether it still moves. */
  run(dt) {
    // Small fixed steps keep the stiff springs stable whatever the frame rate.
    for (let left = dt; left > 1e-6; left -= 1 / 240) this.step(Math.min(left, 1 / 240));
    if (Math.abs(this.v - this.to) >= this.eps || Math.abs(this.vel) >= this.eps * 10) return true;
    this.v = this.to;
    this.vel = 0;
    return false;
  }
}
// [stiffness, damping, rest threshold]; damping ratio = damping / (2 * sqrt(stiffness)).
const MOVE = [380, 26, 0.2]; // 0.67: overshoots a little
const SIZE = [520, 34, 0.2]; // 0.75
const POP = [560, 21, 0.002]; // 0.44: bouncy
const FADE = [300, 34, 0.002]; // 0.98: no overshoot
const FOLD = [260, 32, 0.4]; // 0.99
const SCROLL = [700, 53, 0.3]; // 1.0: there in about 0.2 s
const PULL = [300, 24, 0.3]; // 0.69: the tug, and back
const COME = [170, 19, 0.2]; // 0.73: what was folded away, in its own time
const COME_FADE = [110, 20, 0.002]; // 0.95
const GLIDE = [420, 38, 0.3]; // 0.93
const BLOW = [64, 14.4, 0.3]; // 0.9: a box getting another size, unhurried, and no further
const WOBBLE = [430, 11, 0.002]; // 0.27: and giving a little like jelly

// Tails lean in towards the pet: the reply's, near its left end, bends right; the
// user's, near its right end, bends left (the same drawing, mirrored by CSS). Each
// draws its own shadow and covers the bubble's border where they join.
const tailSvg = (side, shadowX) =>
  `<svg class="tail ${side}" viewBox="0 0 20 18" aria-hidden="true"><path class="sh" transform="translate(${shadowX} 3)" d="M5 2C6 7 5 12 1.5 16.5C9 15 15.5 9.5 19 2Z"/><path class="f" d="M5 0V2C6 7 5 12 1.5 16.5C9 15 15.5 9.5 19 2V0Z"/><path class="s" d="M5 2C6 7 5 12 1.5 16.5C9 15 15.5 9.5 19 2"/></svg>`;
const TAIL_LEFT = tailSvg("left", 2);
const TAIL_RIGHT = tailSvg("right", -2);
/** As Claude Code's: the Enter that sends. The memory page's box has the same (settings.js). */
const SEND_ICON = '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M14.5 2v7.25H1.25M5.75 5.25l-4.5 4 4.5 4"/></svg>';
const COPY_ICON =
  '<svg class="i-copy" viewBox="0 0 16 16" aria-hidden="true"><rect x="5.5" y="5.5" width="8" height="8" rx="2"/><path d="M10.5 3.2A1.7 1.7 0 0 0 8.8 1.5H4.2a1.7 1.7 0 0 0-1.7 1.7v4.6a1.7 1.7 0 0 0 1.7 1.7"/></svg><svg class="i-ok" viewBox="0 0 16 16" aria-hidden="true"><path d="M3 8.5 6.5 12 13 4.5"/></svg>';
const STOP_ICON = '<svg viewBox="0 0 16 16" aria-hidden="true"><rect x="3" y="3" width="10" height="10" rx="2.5"/></svg>';
const FOLD_ICON = '<svg class="chev" viewBox="0 0 16 16" aria-hidden="true"><path d="M4.5 6.5 8 10l3.5-3.5"/></svg>';
const REDO_ICON = '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M13.2 8a5.2 5.2 0 1 1-1.6-3.7"/><path d="M13.4 1.8v3h-3"/></svg>';
const EDIT_ICON = '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M10.2 2.8a1.6 1.6 0 0 1 2.3 0l.7.7a1.6 1.6 0 0 1 0 2.3L6 13H3v-3z"/><path d="M9 4l3 3"/></svg>';

/** Links the model wrote out itself are numbered from here on, far past those of the searches
 *  (ai/exa.rs), which go up all through the chat and are never this many. */
const OWN_LINKS = 1e9;

/** `opener`: what the pet said to start the chat, when it brought something up. */
export function openChat(opener = "") {
  if (chat) return chatPoke();
  pet.attend();
  // looked: it has looked at the screen or at files, so links aren't opened for the rest of
  // the chat. reading: the last message came with files.
  // history: the chat as it is sent along, all of it until the model has no room for it
  // ("short"). log: as it was said, for memory to go over once it closes; searched: it went
  // online at some point. today, day: the day it started, which stays what the model is told.
  const started = { today: pet.todayText(), day: pet.memDay(), saidAt: 0 };
  const thread = { items: [], stack: [], browse: null, editing: null, folded: -1, letGo: null, hadBox: false, held: [], reading: false };
  // sources: the pages its searches found, by the number replies point at them with.
  const sources = new Map();
  // pictures: those the cards have shown, by number (pictureOf).
  const pictures = new Map();
  const at = (url) => [...sources.values()].find((s) => s.url === url) ?? keepSource(sources, { n: OWN_LINKS + sources.size, url, title: "", date: "", about: "" });
  Object.assign(thread, { sources, pictures, cites: labels((n) => sources.get(n), at), pull: null });
  chat = { seq: ++chatSeq, req: 0, history: [], ...thread, phase: "idle", reply: null, quietSince: now(), looked: false, opener, log: [], searched: false, ...started };
  if (opener) {
    const m = addMsg("ai");
    m.full = opener;
    m.body.append(el("div", "text", opener));
  }
  openCompose();
}

/** Keeps page `s` by its number; one read without having been searched for has no title, and
 *  is no better than what is there already. */
function keepSource(sources, s) {
  if (s.title || !sources.has(s.n)) sources.set(s.n, s);
  return sources.get(s.n);
}

/** A click on the pet while the chat is open. */
export function chatPoke() {
  // Back to the chat as it goes, unless a message further back is being edited.
  if (chat.browse && !chat.editing) {
    follow();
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
  invoke("ai_files_gone", { chat: chat.seq });
  for (const m of msgs) {
    if (!m.gone) leave(m, "down");
    // Nothing of a reply that was being looked at, or folded later, carries on into the next chat.
    clearTimeout(m.swelling);
    unstay(m);
  }
  typing.clear();
  unpeek(true);
  letPull(false);
  chat = null;
  chatEl.classList.remove("looking");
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
  const m = { kind, el: node, card, body, sp: null, gone: false, size: 0 };
  if (kind !== "me") node.append(closeButton());
  m.aim = el("div", "aim");
  m.acts = actions(m);
  node.append(m.aim, m.acts);
  // The copy and edit buttons show with the cursor on the bubble, and take clicks only
  // then. Not by :hover, which stays on when a quick flick away turns the window
  // click-through before the page sees the cursor leave (cursorOut).
  node.addEventListener("pointerenter", () => hover(m, true));
  node.addEventListener("pointermove", (e) => {
    hover(m, true);
    aimAt(m, e);
  });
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

function closeButton() {
  const x = el("button", "x");
  x.title = "关闭聊天";
  x.onclick = (e) => {
    e.stopPropagation();
    closeChat();
  };
  return x;
}

/**
 * The cursor on its way over bubble `m` may be going to its buttons, which are beside its last
 * line: seldom straight across. So from its edge at about where the cursor is all the way to
 * the buttons still counts as the bubble, for as long as the cursor gets nearer to them.
 */
function aimAt(m, e) {
  const { aim, acts } = m;
  const box = acts.getBoundingClientRect();
  if (e.target === aim) {
    const far = Math.hypot(e.clientX - (box.left + box.right) / 2, e.clientY - (box.top + box.bottom) / 2);
    if (far > m.aimed - 1) return;
    m.aimed = far;
    clearTimeout(m.aiming);
    m.aiming = setTimeout(() => hover(m, false), AIM_MS);
    return;
  }
  clearTimeout(m.aiming);
  m.aimed = Infinity;
  if (acts.contains(e.target)) return;
  const at = m.el.getBoundingClientRect();
  const top = Math.min(e.clientY, box.top) - AIM_SLACK;
  aim.style.top = `${top - at.top}px`;
  aim.style.height = `${Math.max(e.clientY, box.bottom) + AIM_SLACK - top}px`;
}

/** The cursor came onto bubble `m`, or went off it. */
function hover(m, on) {
  if (!on) clearTimeout(m.aiming);
  if (on) clearTimeout(m.staying);
  else if (m.stay) staySome(m);
  if (m.el.classList.contains("hover") === on) return;
  m.el.classList.toggle("hover", on);
  if (on && m.stop.disabled) m.el.classList.add("nostop");
  pet.queueHitRects();
}

/** The cursor left everywhere on the window that takes clicks (main.rs), so it is on no
 *  bubble, whatever the page last saw. */
export function cursorOut() {
  let any = Boolean(chat?.browse?.wheeled);
  if (any) chat.browse.wheeled = false;
  for (const m of msgs) any = m.el.classList.contains("hover") || any;
  unpeek();
  if (!any) return;
  for (const m of msgs) hover(m, false);
  pet.queueHitRects();
}

/** The buttons beside a bubble: copy, with edit before it on the user's own, again on the latest
 *  reply, and stop first of all while that is under way. What is around them takes the cursor
 *  across from the bubble. */
function actions(m) {
  const box = el("div", "acts");
  const pill = el("div", "pill");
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
  const redo = el("button", "redo");
  redo.title = "重新生成";
  redo.innerHTML = REDO_ICON;
  redo.onclick = (e) => {
    e.stopPropagation();
    if (!m.finished || now() - m.overAt > LATE_MS) askAgain(m);
  };
  const stop = el("button", "stop");
  stop.title = "停止";
  stop.innerHTML = STOP_ICON;
  stop.onclick = (e) => {
    e.stopPropagation();
    if (canStop(m)) stopReply();
  };
  Object.assign(m, { copy, stop });
  const edit = el("button", "edit");
  edit.title = "编辑后重新发送";
  edit.innerHTML = EDIT_ICON;
  edit.onclick = (e) => {
    e.stopPropagation();
    editMsg(m);
  };
  pill.append(edit, stop, redo, copy);
  box.append(pill);
  return box;
}

/** What the copy button copies: the message, or the reply's Markdown as it came, without
 *  what it said on its way there, and with links for the numbers of pages in it. */
function copyText(m) {
  if (m.kind === "me") return m.words;
  if (m.kind !== "ai" || (m.error && !m.broke) || !m.full) return "";
  const parts = partsOf(m.full, m.steps || []);
  return parts[answerIn(parts, true)]?.text.trim() || "";
}

/** Whether `m` is the reply that can be asked for again: the latest, under way or done. One
 *  that came to nothing has "重试" for that. */
const canRedo = (m) => m === chat.reply && (!m.failed || m.broke) && chat.items.at(-2)?.kind === "me";

/** Whether `m` is the reply under way, which can be stopped. */
const canStop = (m) => m === chat?.reply && !m.finished;

async function copyMsg(m, button) {
  await copyWith(withLinks(copyText(m), (n) => chat?.sources.get(n)), button, "复制");
}

/** Copies `text`, the button showing it did for a moment; `title` is its own tooltip. */
async function copyWith(text, button, title) {
  if (!text || !(await copyOut(text))) return;
  button.classList.add("done");
  button.title = "已复制";
  clearTimeout(button.doneTimer);
  button.doneTimer = setTimeout(() => {
    button.classList.remove("done");
    button.title = title;
  }, 1200);
}

/** Copies `text`; whether it did. */
async function copyOut(text) {
  // The clipboard is only for the page in front.
  await invoke("chat_focus");
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    return copyByHand(text);
  }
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
  // What was being typed when a question was asked again (retry) comes back, on show, and
  // files that waited for a box go into it.
  const { draft, held } = chat;
  chat.draft = null;
  chat.held = [];
  if (draft || held.length) standby = false;
  const m = addMsg("compose", standby);
  fillCompose(m, draft || "", held);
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

/** Puts a text box with `text` in it and a send button into `m`, over the chips of `files`:
 *  the box for the next message, or a message being edited. */
function fillCompose(m, text, files = []) {
  const input = document.createElement("textarea");
  input.rows = 1;
  input.spellcheck = false;
  input.value = text;
  const send = el("button", "send");
  send.title = "发送（Enter）；Shift+Enter 换行";
  send.innerHTML = SEND_ICON;
  m.body.replaceChildren(input, send);
  m.input = input;
  m.files = files;
  drawFiles(m);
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
    send.disabled = !ready(m);
    fitInput(m);
    layoutChat();
    reveal(m);
  });
  // Files are for the pet to read. Words come first: programs like Excel put a picture of
  // them beside them.
  input.addEventListener("paste", (e) => {
    const { types, files } = e.clipboardData;
    if (!types.includes("Files") || types.includes("text/plain")) return;
    e.preventDefault();
    pasteFiles([...files].filter((f) => f.type.startsWith("image/")));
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
      // A card or a picture up big goes first.
      if (peekUp()) unpeek(true);
      else if (m.standby) closeChat();
      else if (m === chat.editing) endEdit(m);
      else dropCompose(m);
    } else if (e.key === "Tab" && m.standby) {
      e.preventDefault(); // nothing to move on to in a box nobody can see
    }
  });
  send.onclick = () => sendChat(m);
  fitInput(m);
}

/** Whether what is in box `m` can be sent: words, or files that could be read, once all of
 *  them have been. Words quoted are only what the message is about. */
const ready = (m) => !m.checking && !m.files.some((f) => f.pending) && Boolean(m.input.value.trim() || m.files.some((f) => f.kind && f.kind !== "quote"));

/** The files in box `m`, over what is typed. `named`: some just came from what is typed, and
 *  are said to have. */
function drawFiles(m, named = false) {
  m.body.querySelector(".files")?.remove();
  const drop = (f) => {
    m.files = m.files.filter((x) => x !== f);
    drawFiles(m);
    layoutChat();
  };
  const row = chips(m.files, drop);
  if (row && named) row.append(el("div", "hint", "消息里提到的文件附上了，看过再按一次发送"));
  if (row) m.body.prepend(row);
  m.body.querySelector(".send").disabled = !ready(m);
}

/** What the backend knows `files` by; those that never got there have nothing. */
const idsOf = (files) => files.map((f) => f.id).filter(Boolean);

/** Files dropped on the pet (`paths`): into the box for the next message, or the message
 *  being edited; while a reply is under way they wait for the next box. The chat opens if
 *  it wasn't. */
export const takeFiles = (paths) =>
  take(
    paths.map((path) => ({ path, name: nameOf(path) })),
    (seq, fresh) => invoke("ai_files", { chat: seq, paths: fresh.map((f) => f.path), text: "" }),
  );

/** What was pasted into a box is files copied somewhere, or `pictures` that are in no file: a
 *  screenshot, or one copied from a web page. */
async function pasteFiles(pictures) {
  const paths = await invoke("copied_files").catch(() => []);
  if (paths.length) return takeFiles(paths);
  if (!pictures.length) return take([{ name: "粘贴的内容" }], async () => [{ error: "不是文件也不是图片" }]);
  const seq = chat?.seq;
  for (const picture of pictures) {
    const bytes = new Uint8Array(await picture.arrayBuffer());
    // Closed meanwhile: the rest go with it, rather than opening another.
    if (seq !== undefined && chat?.seq !== seq) return;
    await take([{ name: "粘贴的图片" }], async (seq) => [await invoke("ai_picture", bytes, { headers: { chat: String(seq) } })]);
  }
}

/** The box what is given to the chat goes into, on show: the one for the next message, or the
 *  message being edited. Null while a reply is under way, when it waits in `chat.held`. */
function boxForMore() {
  if (chat.browse && !chat.editing) {
    follow();
    layoutChat();
  }
  if (chat.standby) wakeCompose(chat.standby);
  return composing() || (chat.phase === "idle" ? openCompose() : null);
}

/** `text`, from a bubble of the chat, goes along with the next message as what it is about.
 *  Whether it is in a box now; or else it waits for the next one. */
function quoteWords(text) {
  if (!chat || !text) return true;
  const box = boxForMore();
  const there = box ? box.files : chat.held;
  if (!there.some((f) => f.quote === text)) there.push({ kind: "quote", quote: text });
  chat.quietSince = now();
  if (!box) return false;
  drawFiles(box);
  layoutChat();
  reveal(box);
  focusCompose(box);
  return true;
}

/** What the menu on a bubble has (pet.js), for a click on `target` in one; `words`: those picked
 *  as the button went down; `at`: where the menu opens. Empty where there is nothing to copy. */
export function chatMenu(target, words, at) {
  const m = [...msgs].find((x) => x.el.contains(target));
  if (!m || m.gone) return [];
  const items = [];
  if (words) items.push({ text: "复制所选内容", act: () => copyOut(words) }, { text: "引用所选内容", act: () => unpickTo(words, at) });
  const link = target.closest("a[href]")?.getAttribute("href");
  if (link) items.push({ text: "复制链接", act: () => copyOut(link) });
  const markdown = withLinks(copyText(m), (n) => chat?.sources.get(n));
  if (!markdown) return items;
  if (items.length) items.push(null);
  items.push({ text: "复制消息", act: () => copyOut(plainText(m)) });
  // The user's own is as it was typed either way.
  if (m.kind === "ai") items.push({ text: "复制为 Markdown", act: () => copyOut(markdown) });
  return items;
}

/** Quotes `words` from the menu opened at `at`; where there is no box for them yet, says so
 *  there, as the button by them does. */
function unpickTo(words, at) {
  const shown = quoteWords(words);
  unpick();
  if (!shown) waiting(at);
}

/** What bubble `m` says as it reads, without the marks of its Markdown; the same part of it as
 *  the copy button has (copyText). */
function plainText(m) {
  const answer = m.kind === "ai" && m.body.querySelector(":scope > .text");
  return answer ? wordsIn(answer.cloneNode(true)) : copyText(m);
}

/** Takes `files`, shown at once by their names. `read` has the backend read those that
 *  aren't there yet, for chat number `seq`, and comes back with what became of each. */
async function take(files, read) {
  if (!chat) openChat();
  const { seq } = chat;
  const box = boxForMore();
  const there = box ? box.files : chat.held;
  const fresh = files.filter(({ path }) => !path || !there.some((f) => f.path === path)).map((f) => ({ ...f, pending: true }));
  there.push(...fresh);
  /** In whichever box they are by now. */
  const draw = () => {
    for (const m of msgs) if (m.input && m.files.some((f) => fresh.includes(f))) drawFiles(m);
    layoutChat();
  };
  draw();
  if (box) focusCompose(box);
  const got = await read(seq, fresh).catch(() => null);
  fresh.forEach((f, i) => Object.assign(f, got?.[i] || { error: "没读成" }, { pending: false }));
  if (chat?.seq === seq) draw();
}

/** A sent message: the files that went with it, and its words. */
function drawSent(m) {
  const row = chips(m.gave);
  m.body.replaceChildren(...(row ? [row] : []), ...(m.words ? [el("div", "text", m.words)] : []));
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
  stow(); // one box at a time
  m.kind = "compose";
  m.el.classList.replace("me", "compose");
  // Those its words named stay, to be taken out like any other; words changed are looked
  // through again as it is sent.
  fillCompose(m, m.words, [...m.gave]);
  m.checked = m.words;
  layoutChat();
  reveal(m);
  focusCompose(m).then(() => m.input?.setSelectionRange(m.words.length, m.words.length));
  pet.render();
}

/** The box for the next message goes, its files kept for the next one. Gives back what was
 *  typed in it. */
function stow() {
  let typed = "";
  for (const box of [chat.standby, ...chat.stack.filter((x) => x.kind === "compose")]) {
    if (!box) continue;
    typed ||= box.input.value;
    chat.held.push(...box.files);
    leave(box, "down");
  }
  chat.standby = null;
  chat.stack = chat.stack.filter((x) => x.kind !== "compose");
  return typed.trim() ? typed : "";
}

/** Esc in a message being edited: it goes back to what it said. */
function endEdit(m) {
  chat.editing = null;
  // Given while it was being edited: they wait for the next box rather than going.
  chat.held.push(...m.files.filter((f) => !m.gave.includes(f)));
  m.kind = "me";
  m.el.classList.replace("compose", "me");
  m.input = null;
  drawSent(m);
  layoutChat();
  // The box for the next message is back as it was before the edit: on show, or unseen,
  // waiting for the first key typed.
  chat.attended = document.hasFocus();
  if (chat.hadBox || chat.held.length) openCompose();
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
  // The reply's words, not how it got there, nor the "继续说…" under them.
  range.selectNodeContents(r.body.querySelector(":scope > :is(.text, .err)") || r.body);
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
  if (!ready(m) || chat.phase === "waiting" || chat.phase === "typing") return;
  // Files and folders its words name go with it, but only once they are in the box to see,
  // and to take out: it is sent with the next press.
  if (mayNameFile(text) && m.checked !== text) return lookNamed(m, text);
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
  // A reply that went wrong is asked again by this message, or not at all: no more "重试" (or
  // "重试，接着写完") under it.
  if (chat.reply?.again) {
    const acts = chat.reply.again.parentElement;
    chat.reply.again.remove();
    chat.reply.again = null;
    if (!acts?.children.length) acts?.remove();
  }
  // Back to the chat as it goes: the last reply floats off (layoutChat)...
  if (chat.reply) goOn(chat.reply);
  follow();
  chat.stack = [m];
  // ...the box turns into the message, moving over to the right...
  m.kind = "me";
  m.words = text;
  m.gave = m.files;
  m.el.className = "msg me";
  m.el.querySelector(".x")?.remove();
  m.input = null;
  drawSent(m);
  // ...and the reply comes up from below, pushing it up.
  const r = addMsg("ai");
  Object.assign(r, { full: "", shown: "", buffer: "", steps: [], ended: false, error: null, since: now() });
  startReply(r);
  chat.reply = r;
  // Once a chat, even if its first question goes unanswered and out of the log.
  if (!chat.counted) pet.remember("chat");
  chat.counted = true;
  m.logged = logChat("user", text);
  const asked = { role: "user", text, files: idsOf(m.gave) };
  // Apart from what the user said, which is all that counts as theirs (memory, links to open).
  const quotes = quotesOf(m.gave);
  if (quotes.length) asked.quotes = quotes;
  m.said = asked;
  chat.history.push(asked);
  chat.phase = "waiting";
  chat.req = ++chatReq;
  ask(m, asked);
  layoutChat();
  pet.render();
}

/** Looks for the files and folders the words `text` in box `m` name, and puts those not
 *  there yet in the box. With none new, it goes; otherwise the user sees them first. */
async function lookNamed(m, text) {
  const { seq } = chat;
  m.checking = true;
  drawFiles(m);
  const named = await invoke("ai_files", { chat: seq, paths: [], text }).catch(() => []);
  m.checking = false;
  m.checked = text;
  if (chat?.seq !== seq || !m.input) return;
  const fresh = named.filter((f) => !m.files.some((x) => (f.id && x.id === f.id) || (x.path && x.path === f.path)));
  m.files.push(...fresh.map((f) => ({ ...f, named: true })));
  drawFiles(m, fresh.length > 0);
  layoutChat();
  if (!fresh.length && m.input.value.trim() === text) sendChat(m);
}

/** Message `m` goes to the model, as `asked` in the chat's history. `carry`: what its reply
 *  said before it broke off, to go on from there. */
async function ask(m, asked, carry = null) {
  const id = chat.req;
  chat.reading = asked.files.length > 0;
  // What is in them may be in any reply from here on.
  if (chat.reading) chat.looked = true;
  // What went to the model after the message stays with it, so that the chat sent along next
  // time starts the same; changed on the way ("asked-tail"), it is that instead.
  let tail;
  try {
    tail = await invoke("ai_chat", {
      id,
      chat: chat.seq,
      history: chat.history,
      now: chat.today,
      day: chat.day,
      clock: carry === null ? clock() : null,
      looked: chat.looked,
      opener: chat.opener || null,
      carry,
    });
  } catch (e) {
    // Turned down before it got going: no "error" is coming for it, so the reply ends here,
    // as gone wrong, rather than thinking for ever with nothing to be sent after it.
    onAi({ id, kind: "error", text: String(e?.message ?? e) });
    return;
  }
  asked.tail ??= tail || "";
}

/** What a reply under way is made of: the line on top saying what it is at, then what came
 *  before the answer, steps included (`work`), then the answer (showReply). */
function startReply(r) {
  r.head = el("button", "head live");
  r.head.disabled = true; // until there is something folded up under it
  r.head.setAttribute("aria-expanded", true); // open while it is at it (r.open)
  r.icon = el("span", "ico");
  r.words = el("span", "words");
  r.head.append(r.icon, r.words);
  r.head.insertAdjacentHTML("beforeend", FOLD_ICON);
  // As on the copy button: the focus stays in the unseen box.
  r.head.addEventListener("mousedown", (e) => e.preventDefault());
  r.head.onclick = (e) => {
    e.stopPropagation();
    fold(r, !r.open);
  };
  r.cites = chat.cites;
  r.work = el("div", "work");
  r.work.hidden = true;
  r.open = true;
  r.els = new Map(); // what is drawn, by piece of text and by step
  r.body.append(r.head, r.work);
  sayHead(r, { how: "think" });
}

/** What the reply is at: the step under way, or writing, or else thinking what to say. */
function doing(r) {
  const step = r.steps.findLast((s) => s.state === "busy");
  if (step) return step;
  return { how: r.buffer || now() - (r.typedAt || 0) < WRITE_MS ? "write" : "think" };
}

/** Brings the line over the reply up to date, once what it says has been up long enough. */
function updateHead(r) {
  clearTimeout(r.headTimer);
  if (r.finished || !r.head) return;
  const at = doing(r);
  const wait = (ms) => (r.headTimer = setTimeout(() => chat?.reply === r && updateHead(r), ms));
  if (headWords(at) !== r.saying) {
    const left = r.saidAt + HEAD_MS - now();
    if (left > 0) return wait(left);
    sayHead(r, at);
    layoutChat();
  }
  if (at.how === "write") wait(WRITE_MS); // and then it may be thinking again
}

function sayHead(r, at) {
  r.saying = headWords(at);
  r.saidAt = now();
  setHead(r, at.how, r.saying);
}

/** The line over the reply says this now: what it said blurs away upwards as this comes
 *  into focus from below. */
function setHead(r, icon, words, more = "") {
  for (const was of r.words.children) {
    if (was.classList.contains("was")) continue;
    was.classList.add("was");
    setTimeout(() => was.remove(), HEAD_OUT_MS);
  }
  const line = el("span", "now", words);
  if (more) line.append(el("small", "", more));
  r.words.append(line);
  r.icon.innerHTML = art(icon);
}

/** A step of the reply: something it went and did, from here on in what it says. `trip`: for
 *  one through Exa, which of those it is, as several may be out at once. */
function addStep(r, how, what = [], at = r.full.length, trip = undefined) {
  addStepTo(r.steps, how, what, at, trip);
  showReply(r);
  updateHead(r);
  layoutChat();
}

/** A step changed: how it stands, or what it is about. */
function stepChanged(r) {
  showReply(r);
  updateHead(r);
  layoutChat();
}

/** What each kind of event of the reply under way (ai.rs, the "ai" events) does to reply
 *  `r`, with what the event says (`text`). Kinds handled alike share one. */
const ON_AI = {
  text(r, text) {
    if (chat.phase === "waiting") {
      chat.phase = "typing";
      pet.render();
    }
    passSteps(r.steps);
    // Put shorter, the answer is coming (the shorter chat took the old one's place with
    // "short", as soon as it was put shorter).
    const short = shortening(r.steps);
    if (short) short.state = "done";
    r.full += text;
    r.buffer += text;
    typing.add(r);
    typeOn();
    updateHead(r);
  },
  unsay(r, text) {
    // What came last was the model thinking, unmarked until it ended: back to `text`,
    // which is what came before it.
    if (!r.full) return;
    unsay(r, text);
    if (!text) chat.phase = "waiting"; // nothing said yet after all
    if (r.buffer) {
      typing.add(r);
      typeOn();
    }
    stepChanged(r);
    pet.render();
  },
  look(r) {
    chat.looked = true;
    addStep(r, "look");
    pet.playOnce(ANIMS.chatSnap[0], { force: true, minMs: 0 });
  },
  "look-shot"(r, text) {
    // There to be seen in its card (look).
    const s = r.steps.findLast((x) => x.how === "look");
    if (s) s.shot = text;
    stepChanged(r);
  },
  "look-fail"(r, text, kind) {
    failLooks(r.steps, kind === "blind");
    stepChanged(r);
  },
  "web-start"(r, text) {
    // What it asked went out, whether or not anything comes back. The pet looks it up
    // meanwhile (chatSlug). One only told of once it was over goes before what the round
    // has said so far, which may be about it already.
    chat.searched = true;
    addStep(r, text.how, text.what, text.late ? (r.steps.at(-1)?.at ?? 0) : undefined, text.n);
    pet.render();
  },
  "web-what"(r, text) {
    const s = r.steps.findLast((x) => x.how === text.how && x.state === "busy");
    if (s) s.what = text.what;
    stepChanged(r);
  },
  "web-done"(r, text, kind) {
    const s = outOn(r.steps, text.how, text.n);
    if (s) s.state = kind === "web-done" ? "done" : "fail";
    stepChanged(r);
    pet.render();
  },
  sources(r, text) {
    for (const s of text.pages) keepSource(chat.sources, s);
    // They come just before the search, or the reading, they are from is done (ai.rs).
    const from = outOn(r.steps, "search", text.n) ?? outOn(r.steps, "read", text.n);
    if (from) from.found = text.pages.map((s) => s.n);
    for (const row of r.els.values()) if (row.looked) relookSteps(row);
  },
  "asked-tail"(r, text) {
    // The reminder sent with the question, changed on the way (its search turned down).
    const asked = chat.history.findLast((h) => h.role === "user");
    if (asked) asked.tail = text;
  },
  recall(r, text) {
    addStep(r, "recall", text);
  },
  setting(r, text) {
    addStep(r, "setting", [text]);
  },
  file(r, text) {
    // Read by the model, not only given: what it says may come from the file, as with a
    // screenshot (look). Set even when the reply is stopped before it ends.
    chat.looked = true;
    addStep(r, "file", [text]);
    pet.render();
  },
  "file-fail"(r) {
    const s = r.steps.findLast((x) => x.how === "file");
    if (s) s.state = "fail";
    stepChanged(r);
    pet.render();
  },
  "claude-ask"(r, text, kind, id) {
    // Where to open Claude, or whether to, is asked over the pet.
    addStep(r, text.task ? "claude" : "open");
    pet.askClaude({ id, ...text });
  },
  claude(r, text, kind) {
    // Only opened, with no work going to it (`bare`), that is what the step says.
    const how = text.bare ? "open" : "claude";
    if (!r.steps.some((s) => s.how === how && s.state === "busy")) addStep(r, how);
    settleClaude(r.steps.findLast((x) => x.how === how), kind, END_NAMES[text.end], text.why);
    stepChanged(r);
    if (kind === "claude" && !text.bare) pet.playOnce(ANIMS.claudeHandoff[0], { force: true, minMs: 0 });
  },
  retry(r, text) {
    // The same request gone wrong again, some words on or none: still the one step. What was
    // being said goes on from where it broke off, so the step goes before that.
    if (!retryGoesOn(r.steps, text.n)) addStep(r, "retry", [], r.steps.at(-1)?.at ?? 0);
    const s = r.steps.at(-1);
    retried(s, text, tell(text.why).title);
    stepChanged(r);
    // Its card is up: with this one in it too.
    for (const line of r.body.querySelectorAll(".step .line")) if (line.tries === s.tries) relook(line);
  },
  round(r) {
    addStep(r, "round");
  },
  shorten(r) {
    // It may take a few goes: still the one step.
    const short = shortening(r.steps);
    if (!short) return addStep(r, "shorten");
    short.state = "busy";
    stepChanged(r);
  },
  short(r, text) {
    // What was said was too long for the model, so the chat goes on with this instead: all but
    // the latest of it (`kept`) is a summary now. An edit of what went into that starts the
    // chat over (cutAt); one after it goes back to just before its entry, as ever.
    chat.history = putShorter(chat.history, text.history, text.kept);
    chat.folded = foldedAfter(chat.items, chat.history, text.kept, chat.folded);
    // Done, and stays done: the turn may still go wrong or be stopped after this.
    const short = shortening(r.steps);
    if (short) [short.kept, short.state] = [true, "done"];
    stepChanged(r);
  },
  halfway(r, text) {
    [r.aloud, r.searches] = [text.aloud, text.search];
  },
  done(r, text, kind) {
    r.tried = triedLast(r.steps.slice(r.stepsFrom ?? 0)); // and it still went wrong, if it did
    endReply(r);
    r.error = kind === "error" ? text : null;
    r.refused = kind === "done" && text === "refused";
    finishReply(r);
  },
};
ON_AI["blind"] = ON_AI["look-fail"];
ON_AI["web-fail"] = ON_AI["web-done"];
ON_AI["claude-no"] = ON_AI["claude"];
ON_AI["claude-fail"] = ON_AI["claude"];
ON_AI["error"] = ON_AI["done"];

export function onAi({ id, kind, text }) {
  if (!chat || id !== chat.req) return; // from a chat closed since, or an earlier message
  if (Object.hasOwn(ON_AI, kind)) ON_AI[kind](chat.reply, text, kind, id);
}

// A screen reader isn't told of a reply as it is typed out, which would be a word at a time:
// what it came to is read out once it is over, from a region of the page nobody sees.
const readOutEl = el("div", "read-out");
readOutEl.setAttribute("role", "status");
readOutEl.setAttribute("aria-live", "polite");

/** Reads out what reply `r` came to: the answer as drawn (not its Markdown), else what went wrong. */
function readOut(r) {
  const said = [...r.body.childNodes]
    .filter((n) => n !== r.head && n !== r.work)
    .map((n) => n.textContent.trim())
    .filter(Boolean)
    .join("\n");
  readOutEl.textContent = "";
  // Set anew in the next frame, so that the same words twice are read twice.
  requestAnimationFrame(() => (readOutEl.textContent = said));
}

/** Where Claude is opened (handoff.rs). */
export const END_NAMES = { desktop: "桌面版", cli: "命令行" };

/** Nothing more is coming of the reply: whatever was under way came to nothing. */
function endReply(r) {
  r.ended = true;
  endSteps(r.steps);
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
    r.typedAt = now();
    showReply(r);
  }
  layoutChat();
  if (typing.size) typeOn();
}

/** What of the reply is typed out so far, with its Markdown drawn, and its steps where they
 *  came in it: the answer, as far as that can be told yet, under all the rest (`work`).
 *  Formulas show as source until KaTeX has loaded, then the reply is drawn again. */
function showReply(r) {
  if (!r.work) return; // an error took its place
  // One per reply, so that KaTeX coming in draws it once, however many frames waited.
  r.redraw ||= () => {
    r.stale = !r.work?.isConnected; // away: drawn again once it is back on show (layoutChat)
    if (r.stale) return;
    drawAgain(r);
    refit(r);
  };
  const parts = grouped(partsOf(r.shown, r.steps));
  const answer = answerIn(parts, r.finished && !r.broke);
  const els = new Map();
  const nodes = parts.map((p, i) => {
    const key = p.steps?.[0] || p.key;
    const node = r.els.get(key) || el("div", p.steps ? "step" : "text md");
    els.set(key, node);
    // While it is still coming, a link or "**" half there waits to show until it closes.
    if (p.steps) drawStep(node, p.steps, r);
    else drawText(node, i === parts.length - 1 ? replyText(r, p.text) : p.text, r);
    return node;
  });
  r.els = els;
  place(r.work, nodes.filter((_, i) => i !== answer));
  r.work.hidden = !r.work.childNodes.length || (!r.open && !r.fold);
  for (const old of r.body.querySelectorAll(":scope > .text")) if (old !== nodes[answer]) old.remove();
  if (answer >= 0 && r.work.nextSibling !== nodes[answer]) r.work.after(nodes[answer]);
  placePeek(sameCite);
}

/** Draws the reply again from its Markdown, the same as it is. */
function drawAgain(r) {
  r.stale = false;
  for (const e of r.els.values()) e.src = null;
  showReply(r);
}

/** Puts `nodes` in `box`, those there already staying as they are. */
function place(box, nodes) {
  for (const old of [...box.childNodes]) if (!nodes.includes(old)) old.remove();
  nodes.forEach((n, i) => box.childNodes[i] !== n && box.insertBefore(n, box.childNodes[i] || null));
}

/** A reply still coming in is drawn again from its Markdown every frame; past this many
 *  characters in one piece of it, at most once in LONG_DRAW_MS, or a long one drops frames. */
const LONG_TEXT = 4000;
const LONG_DRAW_MS = 50;

function drawText(box, text, r) {
  if (box.src === text) return;
  if (!r.finished && text.length > LONG_TEXT && now() - (box.drawnAt || 0) < LONG_DRAW_MS) {
    // The latest of it is drawn a moment later, should nothing more come in by then.
    box.want = text;
    box.later ||= setTimeout(() => {
      box.later = 0;
      if (chat?.reply !== r || r.finished || !box.isConnected || box.src === box.want) return;
      drawText(box, box.want, r);
      layoutChat();
    }, LONG_DRAW_MS);
    return;
  }
  clearTimeout(box.later);
  box.later = 0;
  box.src = text;
  box.drawnAt = now();
  try {
    // Drawn as long lines are set to wrap (wrapCode): the blocks there already then compare
    // the same, and aren't drawn again every frame.
    drawBlocks(box, renderMarkdown(text, r.redraw, r.cites, !chatEl.classList.contains("nowrap")));
  } catch {
    box.textContent = text; // whatever trips the renderer, the reply still shows
  }
}

/**
 * A step among the words of reply `m`: its drawing, which moves while it is under way, what it
 * is, and what it is about. Several of a kind in a row are one, about the one it is at and, as
 * far as there is room, the others, with how many there are, and open up to show each. A try of
 * what went wrong says more of that in a card (look), and copies it when clicked; a screenshot
 * shows in one, big when clicked.
 */
function drawStep(row, steps, m) {
  const state = stateOf(steps);
  const at = steps.findLast((s) => s.state === "busy") ?? steps.at(-1);
  const many = steps.length > 1;
  const about = many ? aboutAll(steps, at) : detailOf(at);
  const shots = steps.filter((s) => s.shot);
  const src = JSON.stringify([state, steps.map((s) => [s.state, rowWords(s), detailOf(s), foundOf(s), s.shot])]);
  if (row.src === src) return;
  row.src = src;
  if (!row.firstChild) buildStep(row, at.how, m);
  const { line, words, what, count, each } = row.bits;
  for (const s of ["busy", "fail"]) row.classList.toggle(s, state === s);
  row.classList.toggle("many", many);
  row.classList.toggle("shot", shots.length > 0);
  swapWords(words, rowWords({ ...at, state }));
  swapWords(what, about);
  row.title = many || at.tries || online(at) || shots.length ? "" : about;
  line.tries = at.tries;
  row.shots = shots;
  // What it looked up is in its card (look), from the one it is at on.
  if (online(at)) [row.looked, row.first] = [steps, steps.indexOf(at)];
  // Only a row with something to it is a button: one alone is read out as what it says. One that
  // went online takes the focus all the same, for its card to come up with it (look); having
  // no title, as the card says it, it says in full what it looked up to a screen reader, as a
  // group, since a label on a plain div may go unread.
  if (many || at.tries || shots.length) {
    line.setAttribute("role", "button");
    line.tabIndex = 0;
  } else if (online(at)) {
    line.setAttribute("role", "group");
    line.tabIndex = 0;
  } else {
    line.removeAttribute("role");
    line.removeAttribute("tabindex");
  }
  if (!many && online(at)) line.setAttribute("aria-label", [rowWords({ ...at, state }), about].filter(Boolean).join(" "));
  else line.removeAttribute("aria-label");
  const [times, lost] = many ? countOf(steps) : [foundOf(at), ""];
  if (count.textContent !== times + lost) {
    row.bits.count = el("small", "count", times); // afresh, so that it pops
    row.bits.count.append(el("span", "lost", lost));
    count.replaceWith(row.bits.count);
  }
  if (!many) return relookSteps(row);
  line.setAttribute("aria-expanded", Boolean(row.open));
  steps.forEach((s, i) => {
    const one = each.children[i] ?? each.appendChild(el("div"));
    one.className = `one ${s.state}`;
    one.replaceChildren(el("span", "", detailOf(s) || `第 ${i + 1} 次`), el("small", "", foundOf(s)));
    if (s.shot) {
      one.shots = [s];
      one.classList.add("pic");
      one.tabIndex = 0;
      one.setAttribute("role", "button");
    }
    if (online(s)) {
      [one.looked, one.first] = [[s], 0];
      one.tabIndex = 0;
      one.setAttribute("role", "group");
      one.setAttribute("aria-label", [rowWords(s), detailOf(s)].filter(Boolean).join(" "));
    }
  });
  relookSteps(row);
}

/** The card for the steps of `row`, or one of them, if it is up: they may have come to more. */
function relookSteps(row) {
  for (const at of [row, ...row.bits.each.children]) if (at.looked) relook(at);
}

function buildStep(row, how, m) {
  row.dataset.how = how;
  row.classList.toggle("online", online({ how }));
  const line = el("div", "line");
  const [words, what, count] = [el("b"), el("span", "about"), el("small", "count")];
  line.innerHTML = `<span class="ico">${art(how)}</span>`;
  line.append(words, what, count);
  line.insertAdjacentHTML("beforeend", FOLD_ICON);
  const each = el("div", "each");
  each.hidden = true;
  row.append(line, each);
  row.bits = { line, words, what, count, each };
  line.onkeydown = (e) => {
    if ((e.key === "Enter" || e.key === " ") && line.role === "button") {
      e.preventDefault();
      line.click();
    }
  };
  line.onclick = (e) => {
    e.stopPropagation();
    if (line.role !== "button") return;
    if (line.tries) return copyTrouble(line);
    if (!row.classList.contains("many")) return zoom(row);
    unpeek(true); // what its card said is there now
    row.open = !row.open;
    row.classList.toggle("open", row.open);
    line.setAttribute("aria-expanded", row.open);
    if (row.open) stayWith(m, row);
    slide(m, each, row.open);
    if (!row.open && ![...m.els.values()].some((e) => e.open)) goOn(m);
  };
}

/** Whether the newest words of reply `m` are what its card shows, as they come. */
const follows = (m) => Boolean(chat) && m === chat.reply && (!m.finished || m.toEnd) && !m.stay;

/**
 * `row` opens up in reply `m`, and is what is looked at from here on: all of it comes into view as
 * it does (showRow), and the newest words of a reply under way aren't followed, until it is closed
 * again or the cursor has been off the reply for a while (goOn). Looking back through the chat,
 * that is until the wheel is turned back to them.
 */
function stayWith(m, row) {
  m.opening = row;
  const b = chat.browse;
  if (b) {
    if (!atNewest(b)) return;
    clearTimeout(chat.landing);
    b.back.to = clamp(b.back.to + (trailing(b.spans, b.back.to) ? -2 : 2), 0, b.max);
    b.back.v = b.back.to;
  } else if (follows(m) || m.stay) {
    m.stay = row;
    m.behind = null;
    if (!m.el.classList.contains("hover")) staySome(m);
  }
}

/** The cursor is off reply `m`: it is stayed with for a little yet, and for as long as it is still
 *  looked at in other ways, with the keyboard's focus in it or a card about it up. */
function staySome(m) {
  clearTimeout(m.staying);
  m.staying = setTimeout(() => {
    if (!chat || !m.stay || m.el.classList.contains("hover")) return;
    if (peekRect() || m.el.querySelector(":focus-visible")) return staySome(m);
    goOn(m);
  }, STAY_MS);
}

/** Nothing in reply `m` is stayed with any more, nor folded up later: it broke off, went, or goes
 *  on afresh. */
function unstay(m) {
  clearTimeout(m.staying);
  m.stay = m.opening = m.behind = null;
  m.foldLater = false;
}

/** Back to the newest words of reply `m`, which the view glides down to; done meanwhile, how it got
 *  to its answer folds up now. */
function goOn(m) {
  clearTimeout(m.staying);
  if (m.stay) {
    m.stay = m.opening = null;
    if (follows(m) || m.foldLater) {
      const { scrollTop, scrollHeight, clientHeight } = m.card;
      m.behind = new Spring(Math.max(0, scrollHeight - clientHeight - scrollTop), SCROLL);
      m.behind.to = 0;
    }
  }
  if (m.foldLater) {
    m.foldLater = false;
    fold(m, false, true);
  }
  animate();
}

/** How far the words of reply `m` are to have gone by for all of what opens up in it to show in a
 *  card `room` px high, or as much as there is room for from its top on; no less than they have
 *  (`gone`). */
function showRow(m, gone, room) {
  const { offsetTop: top, offsetHeight: height } = m.opening;
  // Clear of the line on top, which stays there while the reply is under way.
  const lead = m.head.classList.contains("live") ? 34 : 8;
  return Math.max(gone, Math.min(top + height + 9 - room, top - lead));
}

/** The same looking back, where it is the view that goes there. */
function showRowBack(m) {
  const b = chat.browse;
  const s = b.spans?.find((x) => x.m === m);
  if (!s || !m.opening.isConnected) return;
  const below = chatEl.classList.contains("below");
  // How far down the reply the view starts.
  const from = below ? b.back.v - s.near : s.far - b.back.v - b.view;
  const d = showRow(m, from, b.view) - from;
  if (d < 0.5) return;
  b.back.v = b.back.to = clamp(b.back.v + (below ? d : -d), m.finished ? 0 : 2, b.max);
  moveBack(b);
}

/** Opens up or closes `box` in bubble `m`, the bubble keeping to its size (stepFolds): it may get
 *  higher for it, and scrolls where there is no more room, but is no wider for a click. */
function slide(m, box, open) {
  const from = box.hidden ? 0 : box.offsetHeight;
  box.style.height = "";
  box.hidden = false;
  const height = new Spring(from, FOLD);
  height.to = open ? box.offsetHeight : 0;
  box.style.height = `${from}px`;
  (m.slides ??= new Map()).set(box, height);
  animate();
}

/** Folds away how the reply got to its answer, or opens it up again. `end`: the end of a
 *  long reply stays in view while it folds, rather than its start. */
function fold(m, open, end = false) {
  if (!m.work || m.open === open) return;
  m.open = open;
  m.head.classList.toggle("open", open);
  m.head.setAttribute("aria-expanded", open);
  m.head.title = open ? "收起过程" : "看看过程";
  m.stay = m.opening = null;
  m.foldLater = false;
  suit(m);
  const from = m.work.hidden ? 0 : m.work.offsetHeight;
  m.work.hidden = false;
  m.work.style.height = "";
  const full = m.work.offsetHeight;
  m.fold = new Spring(from, FOLD);
  m.fold.to = open ? full : 0;
  m.foldEnd = end;
  m.work.classList.add("folding");
  if (m.el.isConnected && m.sp) m.work.style.height = `${from}px`;
  else foldDone(m); // out of sight, looking back through the chat
  animate();
}

// ---- the sizes of a reply's box

const CALM = matchMedia("(prefers-reduced-motion: reduce)");

/** How high the chat gets, its question and all, with a reply's box of size `i`: no higher than
 *  the window has on screen. */
function highOf(i) {
  return Math.min(chatEl.clientHeight, i ? sizes[i].high : pet.chatHeight(SMALL_ROOM, chatEl.classList.contains("below")));
}

/** How big what is in `m` is, for its card to go around. */
function gauge(m) {
  m.nw = Math.ceil(m.body.offsetWidth) + 2 * CARD_BORDER;
  m.nh = Math.max(m.least || 0, Math.ceil(m.body.offsetHeight) + 2 * CARD_BORDER);
}

/** A reply under way that doesn't fit its box any more is blown up to the next size, if there is
 *  more room on screen than it takes now, and nothing opened in it is being looked at. `others`:
 *  how high what is up with it is. */
function swell(r, others) {
  if (r) r.filling = false;
  if (!r?.work || r.finished || !r.sp || r.stay) return;
  const room = highOf(r.size) - CHAT_TOP_ROOM - others;
  if (r.size === sizes.length - 1 || r.nh <= room) return void (r.fullAt = null);
  const wide = (i) => Math.min(sizes[i].words, chatEl.clientWidth - ACTS_ROOM.ai - SCROLLBAR);
  const next = r.size + 1;
  if (wide(next) < wide(r.size) + 20 && highOf(next) < highOf(r.size) + 20) return;
  r.fullAt ??= now();
  clearTimeout(r.swelling);
  const left = growsIn(now(), r.sizedAt ?? r.since, r.fullAt);
  if (left <= 0) return resize(r, next);
  // Looked at again then, as nothing more may come in for a while. Its words scroll by until
  // then, with no scrollbar for that little.
  r.filling = true;
  r.swelling = setTimeout(() => chat?.reply === r && layoutChat(), left);
}

/** A reply that is done has the smallest size of box that what shows of it fits in. */
function suit(m) {
  if (m.kind !== "ai") return;
  m.least = 0;
  const { work } = m;
  const was = work && [work.hidden, work.style.height];
  if (work) [work.hidden, work.style.height] = [!m.open, ""];
  // "继续说…" stands for the box for the next message, which NEXT_BOX is already kept for.
  const more = m.more?.parentNode === m.body && !m.more.hidden ? m.more : null;
  if (more) more.hidden = true;
  const tall = (i) => {
    m.el.dataset.size = i;
    return m.body.offsetHeight + 2 * CARD_BORDER;
  };
  // Not answered, its question stays up over it (finishReply), and takes room too.
  const asked = m.failed && chat?.items[chat.items.indexOf(m) - 1];
  const over = asked?.kind === "me" && asked.nh ? asked.nh + CHAT_GAP : 0;
  const size = fitting(sizes, tall, (i) => highOf(i) - CHAT_TOP_ROOM - NEXT_BOX - over);
  m.el.dataset.size = m.size;
  if (more) more.hidden = false;
  if (work) [work.hidden, work.style.height] = was;
  if (size !== m.size) resize(m, size);
}

/** What is in replies done (or just `m`) is laid out afresh, a formula drawn or long lines of code
 *  wrapping or not: each gets the size of box that fits it now, and the chat is laid out again. */
function refit(m) {
  for (const x of m ? [m] : msgs) if (x.finished && !x.gone && !x.fold && !x.foldLater) suit(x);
  layoutChat();
}

/** Box `m` goes over to size `i`, like a balloon that air is slowly blown into, or let out of: its
 *  words as they were fade out over them laid out afresh (ghostOf). */
function resize(m, i) {
  const up = i > m.size;
  const was = !CALM.matches && m.sp && m.el.isConnected && ghostOf(m);
  // Wider, what is in it takes less height. The box gets no lower for that, and fills up again as
  // more comes in; done, it is as high as it takes.
  m.least = up && !m.finished && m.sp ? m.sp.h.to : 0;
  const at = m.stay && m.stay.offsetTop - m.card.scrollTop;
  m.size = i;
  m.sizedAt = now();
  m.fullAt = null;
  m.el.dataset.size = i;
  // Laid out afresh, they are followed from where they end now.
  m.tall = undefined;
  m.rises = false;
  m.behind = null;
  gauge(m);
  // What is being read in it stays where it is on the card, as far as it can.
  if (m.stay) m.card.scrollTop = m.stay.offsetTop - at;
  if (!m.sp || !m.el.isConnected) return;
  // Without going past it, with less motion asked for.
  for (const s of [m.sp.w, m.sp.h]) [s.k, s.c, s.eps] = CALM.matches ? SIZE : BLOW;
  if (!CALM.matches) {
    m.sp.j.vel += up ? 0.3 : -0.2;
    if (up) puff(m);
    if (was) {
      for (const old of m.el.querySelectorAll(":scope > .ghost")) old.remove();
      m.el.append(was);
      setTimeout(() => was.remove(), GHOST_MS);
    }
  }
  animate();
}

/** What shows of the words of `m` as they are laid out now, to lie over it for a moment, on paper
 *  of its own: those under it are there in full all along, and what shows of either is never
 *  fainter than words are. The line on top stays where it is, clear of it. */
function ghostOf(m) {
  const { scrollTop: gone, scrollHeight, clientHeight } = m.card;
  const ghost = el("div", "ghost");
  ghost.inert = true;
  const head = m.head?.isConnected ? Math.max(0, m.head.offsetTop + m.head.offsetHeight - gone) : 0;
  ghost.style.setProperty("--clear", `${head}px`);
  // Words going by under that line come out from under it softly.
  ghost.style.setProperty("--soft", `${head && gone ? 12 : 2}px`);
  const body = m.body.cloneNode(true);
  // At their end, they stay there as the box gets higher, as those under it do.
  const ended = gone > 0 && scrollHeight - clientHeight - gone < 2;
  body.style.cssText = `position: absolute; width: ${m.body.offsetWidth}px; max-width: none; ${ended ? "bottom: 0" : `top: ${-gone}px`}`;
  ghost.append(body);
  return ghost;
}

/** Little pixels drift off all round box `m` (style.css). */
function puff(m) {
  const box = el("div", "puff");
  for (let i = 0; i < 10; i++) box.append(el("i"));
  m.el.append(box);
  setTimeout(() => box.remove(), 1300);
}

function foldDone(m) {
  m.fold = null;
  m.work.style.height = "";
  m.work.classList.remove("folding");
  m.work.hidden = !m.open;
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
  r.overAt = now();
  clearTimeout(r.headTimer);
  // Gone wrong with something to show for it, it stays as it is, to go on from there.
  r.broke = brokeOff(r);
  const fate = replyFate(r);
  if (fate === "keep") {
    keepSaid(r);
  } else if (fate === "blank") {
    // The question stays in the chat, for the next message to go by, with nothing for an
    // answer; memory doesn't go over it.
    r.said = { role: "assistant", text: "" };
    chat.history.push(r.said);
    chat.log.pop();
  } else {
    unask();
  }
  if (r.broke) breakOff(r);
  // Stopped, what there is may be from a search its provider has yet to tell of.
  else if (fate === "keep" && r.stopped && r.searches) chat.searched = true;
  if (!r.broke && (r.error || !r.full.trim())) {
    // Nothing to show for it. Not answered, the question stays up, to be asked again as it was.
    r.failed = !r.stopped;
    unstay(r);
    r.body.replaceChildren(r.stopped ? el("div", "err stopped", "停下了") : sayTrouble(r, "重试", askAgain));
    r.work = null;
  }
  if (r.error) pet.playOnce(pick(ANIMS.toolError), { force: true, minMs: 1500 });
  if (r.work && !r.broke) {
    // Typed out before it ended, its last line was drawn settled: now it is drawn whole,
    // with the answer told from how it got there.
    showReply(r);
    if (r.stopped) setHead(r, "stopped", replyKept(r) ? "停下了" : "停下了，这段没记下");
    else setHead(r, "done", "已完成", `用时 ${took(now() - r.since)}`);
    r.head.classList.remove("live");
    r.head.disabled = !r.work.childNodes.length;
    // Not from under what is being looked at in there (goOn).
    if (r.stay) r.foldLater = true;
    else if (!r.head.disabled) fold(r, false, true);
  }
  if (!r.foldLater && !r.fold) suit(r);
  chat.phase = "idle";
  readOut(r);
  // Typing straight away carries on the chat, unless the focus went elsewhere at any
  // point since the message was sent, or text in the reply is being selected.
  // Files dropped meanwhile bring the box up, on show, wherever the focus is: dropping them
  // from Explorer doesn't bring the pet forward.
  const free = getSelection().isCollapsed && !chat.standby && !chat.editing;
  if (free && (chat.held.length || (document.hasFocus() && chat.attended))) openCompose(true);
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

/** What reply `r` said goes on as part of the chat, with the pages it used. */
function keepSaid(r) {
  const text = r.full.trim();
  r.said = { role: "assistant", text, pages: pagesUsed(text, r.steps, (n) => chat.sources.get(n)) };
  chat.history.push(r.said);
  r.logged = logChat("assistant", text);
}

/** The question the reply was to goes neither on as context nor to memory, and the time may
 *  have gone with it. */
function unask() {
  chat.history.pop();
  chat.log.pop();
  chat.saidAt = 0;
}

/** A reply went wrong halfway: what there is of it stays, as far as it got, in the chat as
 *  well (replyFate), so that the next message has it to go by; under it, a way to have it go on. */
function breakOff(r) {
  r.failed = true; // the question stays up
  showReply(r);
  setHead(r, "stopped", r.full.trim() ? "说到一半断了" : "做到一半断了");
  r.head.classList.remove("live");
  r.trouble = sayTrouble(r, "重试，接着写完", carryOn);
  r.body.append(r.trouble);
  // Where that is, whatever was opened in it on the way.
  unstay(r);
  r.toEnd = true;
}

/** What went wrong with reply `r`, in a line that says more in a card (look) and copies it all
 *  when clicked, over a button `again` that does `act`; the settings are offered only when
 *  they are what's wrong. */
function sayTrouble(r, again, act) {
  const err = el("div", "err");
  if (r.error) {
    const { say, said } = tell(r.error);
    const tries = (r.tried && r.steps.at(-1).tries) || [];
    const more = said || tries.length;
    const why = el(more ? "button" : "div", "why", say);
    if (more) {
      why.tries = [...tries, { n: 0, why: r.error }]; // the last, after the tries
      why.onclick = (e) => {
        e.stopPropagation();
        copyTrouble(why);
      };
    }
    err.append(why);
  } else err.append("唔…一时不知道说啥了");
  if (r.tried) err.append(el("small", "tried", `自己重试了 ${r.tried} 次，还是不行`));
  const acts = el("div", "err-acts");
  r.again = linkButton(again, () => act(r));
  acts.append(r.again);
  if (fixInSettings(r.error)) acts.append(linkButton("去设置看看", () => invoke("open_settings")));
  err.append(acts);
  return err;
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

/** The message reply `r` is to, if something can be done about that reply now. */
function askedFor(r) {
  if (!chat || chat.reply !== r || chat.editing || chatEl.classList.contains("away")) return null;
  const asked = chat.items[chat.items.indexOf(r) - 1];
  return asked?.kind === "me" ? asked : null;
}

/** Has a reply that broke off go on from there, with what its tools gave it. */
function carryOn(r) {
  const asked = askedFor(r);
  if (!asked || chat.phase !== "idle") return;
  chat.draft = stow() || chat.draft;
  follow();
  chat.stack = [asked, r];
  chat.attended = true;
  // The chat is as it was then, ending with the question.
  if (r.said) {
    chat.history = cutAt(chat.history, [r], 0, "said");
    chat.log = cutAt(chat.log, [r], 0, "logged");
    r.said = r.logged = null;
  } else {
    chat.history.push(asked.said);
    chat.log.push(asked.logged);
  }
  r.trouble.remove();
  unstay(r);
  Object.assign(r, { trouble: null, again: null, ended: false, finished: false, broke: false, toEnd: false, failed: false, error: null, tried: undefined });
  r.stepsFrom = r.steps.length; // what goes wrong from here on is told of afresh
  r.since += now() - r.overAt;
  r.head.classList.add("live");
  sayHead(r, { how: "think" });
  chat.phase = "waiting";
  chat.req = ++chatReq;
  ask(asked, asked.said, r.full);
  layoutChat();
  pet.render();
}

/** Asks again what reply `r` is to, which goes, under way or not: the message is sent again as
 *  it was, as an edit of it would be. */
function askAgain(r) {
  const asked = askedFor(r);
  if (!asked) return;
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
  const on = chat.phase === "idle" && !chat.editing && last?.kind === "ai" ? last : null;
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

/** The reply under way stops where it is, and the chat goes on with what has come of it: by its
 *  button, or for an edit of its message. */
function stopReply() {
  const r = chat.reply;
  if (!r || r.finished) return;
  if (!r.ended) {
    invoke("ai_cancel");
    chat.req = ++chatReq; // whatever is still on its way from it is let go
    endReply(r);
    r.stopped = true;
  }
  unstay(r);
  // What has come in shows all at once.
  typing.delete(r);
  r.shown = r.full;
  r.buffer = "";
  finishReply(r);
}

/** Off it goes: floating up past the rest, sliding down towards the pet, or back down into
 *  the pet. One still in the chat can come back. */
function leave(m, way) {
  m.gone = true;
  m.el.classList.add("gone");
  m.el.classList.remove("hover"); // out of the DOM, it wouldn't hear the cursor leave
  // Not laid out yet, or scrolled out of view: there is nothing to see go.
  if (!m.sp || m.out) {
    m.el.remove();
    msgs.delete(m);
    m.sp = null;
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

/** The column the bubbles stack up in: over the pet, inside the part of the window on screen, as
 *  wide as the biggest box takes. Small ones keep to the middle of it (laneOf). */
export function fitChat() {
  sizes = sizesOn(screen.availWidth, screen.availHeight);
  sizes.forEach(({ words }, i) => chatEl.style.setProperty(`--box-${i}`, `${words}px`));
  const lo = 8 + pet.edges.left;
  const hi = innerWidth - 8 - pet.edges.right;
  const width = Math.min(columnOf(sizes[2]), hi - lo);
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

/** The box for the next message, if one is on show. */
const nextBox = () => chat.stack.find((m) => m.kind === "compose" && m !== chat.editing);

/** The bubbles on show, oldest first: following the chat, those up as it goes; looking
 *  back, all of it, and the box for the next message under it. */
function onShow() {
  if (!chat.browse) return chat.stack;
  const box = nextBox();
  return box ? [...chat.items, box] : chat.items;
}

/**
 * Starts looking back through the chat, all of it there to scroll through, from where it is
 * now: the words of a long reply stay where they are. False when there is nothing that way
 * (`dist`, as in scrollChat) that isn't on show already.
 *
 * A reply longer than the view keeps its card there too, as high as the view: coming to it,
 * the strip stops and the words go by in the card until they end. What of the chat is in
 * view is the same as if the reply lay there at its full height, so that is what all of it is
 * measured in, but for where the strip is (`at`).
 *
 * `browse`, from then on: back: how far back the view starts, px from the chat's newest end,
 * on a spring; max: the furthest it goes; view: how much of the chat is in view; at, end: how
 * far the strip has moved for that, and the furthest it does; fade: over how much it fades out
 * at its ends; edge: how far from the pet it starts, past the box for the next message (`box`);
 * height: where it is cut off at its far end; spans: where along the chat each bubble lies (as
 * wheelStop has them), newest first, with where in the strip (`y`) and how far its words have
 * gone by (`in`); pull: the tug at the end of a long reply, as tug has it; close: the bubble
 * the close button is on, and how far it still has to go there; wheeled: the wheel turned
 * since the cursor came onto the chat.
 */
function lookBack(dist) {
  const long = chat.stack.find((m) => m.sp && m.card.classList.contains("scroll"));
  const more = chat.items.some((m) => !chat.stack.includes(m));
  if (!long && (dist < 0 || !more)) return false;
  let back = 0;
  if (long) {
    const { scrollTop, scrollHeight, clientHeight } = long.card;
    const all = scrollHeight - clientHeight;
    back = chatEl.classList.contains("below") ? scrollTop : all - scrollTop;
    if (dist < 0 ? back < 1 : back > all - 1 && !more && chat.stack[0] === long) return false;
  }
  for (const m of chat.items) m.stay = m.opening = m.behind = null;
  chat.browse = { back: new Spring(Math.max(0, Math.round(back)), SCROLL), at: 0, edge: null, spans: null, long, pull: null, close: null, wheeled: false };
  for (const m of chat.items) m.carded = false;
  layoutChat();
  return true;
}

/** A turn of the wheel: the chat goes `dist` px further back (or, below 0, on towards its
 *  newest end), a long reply's own words first. */
function scrollChat(dist) {
  const t = now();
  // A turn of its own, not one more step of the last one.
  const fresh = t - (chat.wheelAt ?? -Infinity) > GESTURE_GAP_MS;
  chat.wheelAt = chat.quietSince = t;
  if (chat.reply) chat.reply.toEnd = false;
  clearTimeout(chat.landing);
  unpeek(true);
  for (const m of msgs) m.opening = null;
  if (!chat.browse && !pulled(dist, t)) return;
  if (!chat.browse && !lookBack(dist)) return nudge(dist);
  const b = chat.browse;
  const way = Math.sign(dist);
  dist = clamp(dist, -b.view * WHEEL_REACH, b.view * WHEEL_REACH);
  if (b.pull && b.pull.way !== way) letGo(b);
  const from = b.pull?.at ?? b.back.to;
  const stop = wheelStop(b.spans, from, dist);
  if (stop === null || stop <= 0 || stop >= b.max) {
    b.pull = null;
    const was = b.back.to;
    scrollTo(from + dist);
    if (b.back.to === was) nudge(dist);
  } else if (Math.abs(stop - from) >= 1) {
    b.pull = { at: stop, way, sum: 0, through: 0, open: false, last: t };
    scrollTo(stop);
  } else tug(b, stop, dist, fresh);
  // Back at the newest end: the chat is followed from there once the wheel rests.
  landSoon(way < 0);
}

/** Following the chat, with what came before folded away: the wheel turned back by `dist`
 *  pulls at the bubbles on show first, which give less and less, as a note over them fills up.
 *  Turned far enough before they spring back or soon after, the rest of the chat comes.
 *  Whether the wheel is to go on as ever. */
function pulled(dist, t) {
  const folded = !chat.stack.some((m) => m.card.classList.contains("scroll")) && chat.items.some((m) => !chat.stack.includes(m));
  if (dist < 0 || !folded) {
    letPull();
    return true;
  }
  const p = (chat.pull ??= { sum: 0, out: 0, last: t, timer: 0 });
  if (t - p.last > TUG_KEPT_MS) p.sum = 0;
  p.sum += dist;
  p.last = t;
  clearTimeout(p.timer);
  if (p.sum > PULL_FULL) {
    letPull();
    return true;
  }
  p.out = PULL_REACH * (1 - Math.exp(-p.sum / TUG));
  moreEl.style.setProperty("--full", p.sum / PULL_FULL);
  moreEl.classList.add("on");
  p.timer = setTimeout(() => {
    if (chat?.pull !== p) return;
    p.out = 0;
    moreEl.classList.remove("on");
    layoutChat();
  }, TUG_MS * 2);
  layoutChat();
  return false;
}

/** No more pull at the bubbles on show: they go back where they were, unless `back` is off
 *  (the chat being laid out anyway). */
function letPull(back = true) {
  const p = chat?.pull;
  if (!p) return;
  clearTimeout(p.timer);
  chat.pull = null;
  moreEl.classList.remove("on");
  if (back && p.out) layoutChat();
}

/** The wheel turned on at the end of a long reply, `at`: the rest of the chat shows a little,
 *  held back more and more, and springs back; turned far enough in a turn of its own
 *  (`fresh` starts one), it comes. `pull`, as well as where and which way: how much it was
 *  turned (`sum`), how much of that since the turn that got there was over (`open`,
 *  `through`), and when last. */
function tug(b, at, dist, fresh) {
  const t = now();
  const way = Math.sign(dist);
  const p = (b.pull ??= { at, way, sum: 0, through: 0, open: false, last: t });
  if (t - p.last > TUG_KEPT_MS) p.sum = p.through = 0;
  p.open ||= fresh;
  p.sum += Math.abs(dist);
  if (p.open) p.through += Math.abs(dist);
  p.last = t;
  const out = TUG_REACH * (1 - Math.exp(-p.sum / TUG));
  if (p.through > TUG) {
    b.pull = null;
    return scrollTo(at + way * out + dist);
  }
  scrollTo(at + way * out, PULL);
  clearTimeout(p.timer);
  p.timer = setTimeout(() => {
    if (chat?.browse !== b || b.pull !== p) return;
    scrollTo(p.at, PULL);
    landSoon(p.way < 0);
  }, TUG_MS);
}

/** No more tug: back to the end it was at. */
function letGo(b) {
  clearTimeout(b.pull.timer);
  b.back.to = b.pull.at;
  b.pull = null;
}

function scrollTo(back, spring = SCROLL) {
  const b = chat.browse;
  [b.back.k, b.back.c] = spring;
  b.back.to = clamp(Math.round(back), 0, b.max);
  animate();
}

/** Whether the view is where following the chat has it: at its newest end, or where a reply
 *  under way is being written, the far end of it when the chat goes down from the pet. */
function atNewest(b) {
  return b.back.to < 1 || trailing(b.spans, b.back.to);
}

/** Whether `at`, along the chat laid out as `spans`, is the far end of a reply under way when
 *  the chat goes down from the pet: where its newest words are, which following it shows. */
function trailing(spans, at) {
  const s = spans?.[0];
  const writing = s?.m === chat.reply && !chat.reply.finished;
  return writing && chatEl.classList.contains("below") && Math.abs(at - s.extra) < 1;
}

/** The chat is followed as it goes again soon, if the view is where following it has it.
 *  `home`: it was on its way there. Turned back with all of the chat in view, it is there as
 *  well, and stays, or what just came would go again. */
function landSoon(home = true) {
  const b = chat.browse;
  if (!atNewest(b) || (!home && b.back.to < 1)) return;
  clearTimeout(chat.landing);
  chat.landing = setTimeout(() => {
    if (!chat || chat.browse !== b || !atNewest(b)) return;
    if (chat.editing && !chat.stack.includes(chat.editing)) return; // it would go out of sight
    follow();
    layoutChat();
  }, LAND_MS);
}

/** Back to following the chat as it goes; layoutChat does the rest. */
function follow() {
  const b = chat.browse;
  if (!b) return;
  clearTimeout(chat.landing);
  chat.browse = null;
  // At the newest end, a reply that doesn't fit along with its question goes back into a card
  // that scrolls, its words staying put. One longer than the view never left its card.
  chat.landed = b.back.v < 1 && !b.spans[0]?.extra ? b.spans[0]?.m : null;
  // What was out of view comes in afresh, not across the pet.
  for (const m of chat.stack) if (m.out && m !== chat.landed) m.sp = null;
  if (chat.reply?.foldLater) goOn(chat.reply);
}

/** Brings bubble `m` into view, looking back. */
function reveal(m) {
  const b = chat?.browse;
  const at = b?.spans.find((s) => s.m === m);
  if (!at) return;
  b.pull = null;
  scrollTo(clamp(b.back.to, at.far - b.view + b.fade, at.near - b.fade));
}

/** No further that way: the bubbles give a little tug and settle back. */
function nudge(dist) {
  for (const m of msgs) if (m.sp && !m.gone) m.sp.y.vel -= dist * 0.7;
  animate();
}

/** Where each bubble should be, from the pet out, given what is in it now. */
export function layoutChat() {
  if (!chat) return;
  showMore();
  const b = chat.browse;
  const back = !b && chatEl.classList.contains("looking"); // just now
  chatEl.classList.toggle("looking", Boolean(b));
  const list = onShow();
  const on = new Set(list);
  const first = list.length ? order(list[0]) : Infinity;
  for (const m of msgs) if (!m.gone && !m.standby && !on.has(m)) leave(m, order(m) < first ? "up" : "near");
  if (!list.length) return animate();
  // What comes back on show comes in from beyond what stays: from further up the chat or
  // further down it.
  const staying = new Set(list.filter((m) => m.sp && m.el.isConnected && !m.gone));
  const top = Math.min(...[...staying].map(order).filter(Number.isFinite));
  if (b) letPull(false);
  for (const m of list) {
    if (m.gone) {
      // Back before it was quite gone: on from wherever it got to.
      m.gone = false;
      m.el.classList.remove("gone");
    }
    if (m.el.isConnected) continue;
    chatEl.append(m.el);
    msgs.add(m);
    m.sp = null;
    m.enter = Number.isFinite(top) && order(m) < top ? "far" : "near";
    m.wait = b && m.enter === "far" ? Math.min(COME_LAST, (top - order(m) - 1) * COME_EVERY) : 0;
    if (m.stale) drawAgain(m); // a formula's script loaded while it was away
  }
  for (const m of list) gauge(m);
  const all = () => list.reduce((sum, m) => sum + m.nh + CHAT_GAP, -CHAT_GAP);
  // Looking back, the chat stays on the side of the pet it was on. Which that is goes by how it
  // fits with a small box: one that gets bigger doesn't go over to the other side for it.
  if (!b) chat.need = Math.min(all() + CHAT_TOP_ROOM, pet.chatHeight(SMALL_ROOM));
  pet.pickSide(chatEl, chat.need);
  chatWidth = chatEl.clientWidth;
  if (list.includes(chat.reply)) swell(chat.reply, b ? 0 : all() - chat.reply.nh);
  const total = all();
  // As high as the biggest of the boxes brings with it.
  const height = highOf(Math.max(0, ...(b ? chat.items : list).map((m) => m.size)));
  // One close button, on the top bubble that has one (looking back, the view has its own);
  // one tail, on the bubble next to the pet.
  const closer = b ? null : list.find((m) => m.el.querySelector(":scope > .x"));
  const last = list.at(-1);
  for (const m of list) {
    m.el.classList.toggle("nox", m !== closer);
    m.el.classList.toggle("tailless", m !== last);
    const [copies, redoes, stops] = [Boolean(copyText(m)), canRedo(m), canStop(m)];
    m.el.classList.toggle("noacts", !copies && !redoes && !stops);
    m.el.classList.toggle("noredo", !redoes);
    // Over, stop goes, but not while the cursor is there (hover): "重新生成" would come in its
    // place just as it is clicked.
    if (stops || !m.el.classList.contains("hover")) m.el.classList.toggle("nostop", !stops);
    m.stop.disabled = !stops;
    m.copy.disabled = !copies;
  }
  if (back && closer) {
    // It is where the view's own was until now, so it doesn't pop up.
    const x = closer.el.querySelector(":scope > .x");
    x.style.transition = "none";
    void x.offsetWidth;
    x.style.transition = "";
  }
  if (b) layBack(b, height, staying);
  else {
    let y = 0;
    for (const m of [...list].reverse()) {
      // A long reply scrolls rather than pushing the rest out of the window.
      const h = m.kind === "ai" ? clamp(height - CHAT_TOP_ROOM - (total - m.nh), 56, m.nh) : m.nh;
      const scroll = h < m.nh;
      // Given more room, it is still too small for what is in it until it has grown: its words go
      // by under the line on top until then (frame), or that line would jump.
      m.growing = !scroll && Boolean(m.sp) && m.sp.h.v < m.nh - 1 && m.card.classList.contains("scroll");
      m.card.classList.toggle("scroll", scroll || m.growing);
      // Scrolled while the card was catching up with what is in it. Up and down the
      // browser brings it back itself as the card grows: with its border counted it has
      // nothing left to scroll at rest, and setting it here would jump to the top.
      m.card.scrollLeft = 0;
      const landed = m === chat.landed && staying.has(m);
      // About to grow, it has no scrollbar.
      m.card.classList.toggle("filling", Boolean(m.filling || m.growing));
      settle(m, { y: y - (chat.pull?.out ?? 0), w: m.nw + (scroll && !m.filling ? SCROLLBAR : 0), h, s: 1, o: 1 }, landed);
      if (landed) {
        m.el.style.height = `${m.sp.h.v}px`;
        m.card.scrollTop = chatEl.classList.contains("below") ? 0 : m.card.scrollHeight;
      }
      y += h + CHAT_GAP;
    }
    chat.landed = null;
    if (chat.pull) {
      // The note goes past the furthest bubble, over its middle.
      const far = `${Math.min(y - 2, height - 20)}px`;
      const below = chatEl.classList.contains("below");
      moreEl.style.top = below ? far : "";
      moreEl.style.bottom = below ? "" : far;
      moreEl.style.left = `${placeX(list[0], list[0].nw)[0] + list[0].nw / 2}px`;
    }
  }
  animate();
}

/** Looking back: all of the chat in one long strip, `back` px of it past the view at its
 *  newest end, and the box for the next message by the pet, where it stays. */
function layBack(b, height, staying) {
  const below = chatEl.classList.contains("below");
  const box = nextBox() || null;
  const edge = box ? box.nh + CHAT_GAP : 0;
  const view = Math.max(56, height - CHAT_TOP_ROOM - edge);
  const pushed = edge - (b.edge ?? edge);
  const started = !b.spans;
  const spans = [];
  let at = 0;
  let more = 0; // of the long replies so far, what their cards have no room for
  for (const m of [...chat.items].reverse()) {
    const extra = m.kind === "ai" ? Math.max(0, m.nh - view) : 0;
    const span = { m, near: at, far: at + m.nh, extra, y: at - more, in: 0 };
    const answer = m === chat.reply && m.work && m.body.querySelector(":scope > .text");
    if (answer) {
      const down = answer.offsetTop + CARD_BORDER;
      span.seam = below ? span.near + down : span.far - down;
    }
    spans.push(span);
    at = span.far + CHAT_GAP;
    more += extra;
  }
  const whole = Math.max(0, at - CHAT_GAP);
  // At the newest end, that is where the view stays; at the far end of a reply under way
  // below the pet, it stays there as the reply grows, with its newest words; elsewhere, with
  // what is being read.
  if (!started && spans[0]?.m === b.spans[0]?.m && trailing(b.spans, b.pull?.at ?? b.back.to)) {
    const d = spans[0].extra - b.spans[0].extra;
    b.back.v += d;
    b.back.to += d;
    if (b.pull) b.pull.at += d;
  } else if (!started && b.back.to > 0) {
    const folding = chat.items.find((m) => m.fold && m.foldEnd);
    const d = keepPlace(b.spans, spans, b.back.v, b.view, below, folding) - b.back.v;
    b.back.v += d;
    b.back.to += d;
    if (b.pull) b.pull.at += d;
    // The view got higher or lower on the pet's side, its drawing or the box taking less or
    // more: the words in a card that fills it stay where they are on the screen.
    const rest = b.pull?.at ?? b.back.to;
    const full = spans.find((s) => s.m.carded && rest >= s.near && rest <= s.far - b.view);
    if (full && b.view !== view) {
      const moved = clamp(rest + b.view - view, full.near, full.near + full.extra) - rest;
      b.back.to += moved;
      if (b.pull) b.pull.at += moved;
    }
  }
  const max = Math.max(0, whole - view);
  Object.assign(b, { box, edge, height, view, fade: Math.min(VIEW_FADE, view * VIEW_FADE_SHARE), spans, max, end: Math.max(0, max - more) });
  b.back.to = clamp(b.back.to, 0, b.max);
  goBack(b);
  for (const { m, y, extra } of spans) {
    const held = extra > 0;
    // All as one with the strip, but for what only now joins it, or is pushed along by the
    // box. A card as high as the view goes by that instead.
    const along = staying.has(m) && (!started || (m === b.long && !held));
    settle(m, { y: edge + y - b.at, w: m.nw + (held ? SCROLLBAR : 0), h: m.nh - extra, s: 1, o: 1 }, along, pushed, held || m.carded);
    m.carded = held;
    m.card.classList.toggle("scroll", held);
    m.card.scrollLeft = 0;
  }
  if (box) settle(box, { y: 0, w: box.nw, h: box.nh, s: 1, o: 1 });
  // With the gap between the strip and the box, where the wheel is meant for the strip too.
  const gap = box ? CHAT_GAP : 0;
  // Beside the widest of the bubbles.
  const [left, wide] = laneOf(Math.max(0, ...spans.map(({ m }) => m.sp.w.to)));
  b.left = left;
  viewEl.style.left = `${left}px`;
  viewEl.style.width = `${wide}px`;
  viewEl.style.height = `${Math.min(whole - more, view) + gap}px`;
  viewEl.style.top = below ? `${edge - gap}px` : "";
  viewEl.style.bottom = below ? "" : `${edge - gap}px`;
  showPlace(b);
}

/** How far the words of each long reply have gone by, and the strip has moved, for how far
 *  back the view is. */
function goBack(b) {
  b.at = b.back.v;
  for (const s of b.spans) b.at -= s.in = clamp(b.back.v - s.near, 0, s.extra);
}

/** The words in the card of the long reply at `span` go to where the view has them. */
function scrollCard({ m, in: gone }, below) {
  m.card.scrollTop = below ? gone : m.card.scrollHeight - m.card.clientHeight - gone;
}

/** A long reply's card scrolled by the browser, its scrollbar dragged, say, or text being
 *  selected past its edge: looking back, the view goes along. */
function onCardScroll(e) {
  const b = chat?.browse;
  const s = b?.spans.find(({ m }) => m.card === e.target);
  if (!s?.extra || !s.m.sp || s.m.sp.h.v !== s.m.sp.h.to) return;
  const { scrollTop, scrollHeight, clientHeight } = s.m.card;
  const gone = chatEl.classList.contains("below") ? scrollTop : scrollHeight - clientHeight - scrollTop;
  if (Math.abs(gone - s.in) < 2) return; // as scrollCard left it
  chat.quietSince = now();
  b.pull = null;
  b.back.v = b.back.to = s.near + clamp(Math.round(gone), 0, s.extra);
  b.back.vel = 0;
  moveBack(b);
  landSoon();
  animate();
}

/** Bubble `m` heads for `to`; or, `along` with the rest of the strip, is there already as
 *  far as it was before, but for the `lag` px it still has to go and, `grow`, its height. */
function settle(m, to, along = false, lag = 0, grow = false) {
  if (!m.sp) {
    // A new bubble pops up from just below where it belongs; one back on show slides in
    // from the side it comes from.
    // What was folded away comes from further off, and takes its time.
    const from = { far: 44, near: -22 }[m.enter] ?? -18;
    m.slow = m.enter === "far";
    const [move, pop, fade] = m.slow ? [COME, [...COME.slice(0, 2), POP[2]], COME_FADE] : [MOVE, POP, FADE];
    const small = { far: 0.88, near: 0.96 }[m.enter] ?? 0.5;
    m.sp = { y: new Spring(to.y + from, move), w: new Spring(to.w, SIZE), h: new Spring(to.h, SIZE), s: new Spring(small, pop), o: new Spring(0, fade), j: new Spring(0, WOBBLE) };
    m.enter = null;
  } else if (along) {
    m.sp.y.v += to.y - m.sp.y.to - lag;
    if (!grow) m.sp.h.v += to.h - m.sp.h.to;
  }
  for (const k in to) m.sp[k].to = to[k];
}

/** The strip goes on towards where the wheel has it, its bubbles all as one. Whether it
 *  still moves. */
function stepBack(dt) {
  const b = chat?.browse;
  if (!b) return false;
  const was = b.back.v;
  const moving = b.back.run(dt);
  if (b.back.v !== was) moveBack(b);
  return moving;
}

/** The strip follows how far back the view is by now. */
function moveBack(b) {
  const was = b.at;
  goBack(b);
  for (const { m } of b.spans) {
    if (!m.sp || m.gone) continue;
    m.sp.y.v -= b.at - was;
    m.sp.y.to -= b.at - was;
  }
  showPlace(b);
}

/** The bar beside the strip: how much of the chat is in view, and where in it. Not while only
 *  the words of the newest reply go by in its card, which has a scrollbar for that. */
function showPlace(b) {
  const own = b.spans[0]?.extra ?? 0;
  const size = Math.max(12, (b.view / (b.view + b.max)) * 100);
  const at = b.max ? clamp(b.back.v / b.max, 0, 1) : 0;
  barEl.hidden = !b.max || (own > 0 && (b.pull?.at ?? b.back.to) <= own);
  barEl.firstChild.style.height = `${size}%`;
  barEl.firstChild.style.top = `${(chatEl.classList.contains("below") ? at : 1 - at) * (100 - size)}%`;
  // The newest bubble has its tail only while it is the one by the pet.
  if (!b.box) b.spans[0]?.m.el.classList.toggle("tailless", b.at > 4);
}

/** The bar dragged, or clicked beside its thumb: the chat goes there. */
function dragBar(e) {
  const b = chat?.browse;
  if (!b || e.button) return;
  const thumb = barEl.firstChild.getBoundingClientRect();
  const grip = e.clientY >= thumb.top && e.clientY <= thumb.bottom ? e.clientY - thumb.top : thumb.height / 2;
  const move = (to) => {
    if (chat?.browse !== b) return;
    chat.quietSince = now();
    const { top, height } = barEl.getBoundingClientRect();
    const at = clamp((to.clientY - grip - top) / (height - thumb.height), 0, 1);
    b.pull = null;
    scrollTo((chatEl.classList.contains("below") ? at : 1 - at) * b.max);
  };
  barEl.setPointerCapture(e.pointerId);
  barEl.onpointermove = move;
  barEl.onlostpointercapture = () => {
    barEl.onpointermove = null;
    if (chat?.browse === b) landSoon();
  };
  move(e);
}

/** Looking back, over how much the strip fades out at the near and the far end of the view:
 *  not at all where the chat ends, or while the card of a long reply fills the view. */
function fades(b) {
  const full = Math.min(...b.spans.map((s) => (s.extra ? Math.abs(s.y - b.at) : Infinity)));
  return [b.at, b.end - b.at].map((past) => clamp(Math.min(past, full), 0, b.fade));
}

/** Looking back, shows of bubble `m` what is in view, fading out where the chat goes on
 *  past that. By clip-path too, so that what doesn't show takes no clicks. */
function cut(m, b, below, [fadeNear, fadeFar]) {
  const near = m.sp.y.v;
  const far = near + m.sp.h.v;
  const overNear = b.at > 0 && near < b.edge + fadeNear - 0.5;
  const overFar = b.at < b.end && far > b.height - fadeFar + 0.5;
  // The one past a card that fills the view starts a gap further on, just short of the end.
  const out = (overNear && far <= b.edge) || (overFar && near >= b.height - CHAT_TOP_ROOM + CHAT_GAP - 0.5);
  if (out !== Boolean(m.out)) m.el.classList.toggle("out", (m.out = out));
  if (!overNear && !overFar) return uncut(m);
  // How much of each end is out of view, and over how much it fades from there.
  const ends = [overFar ? [far - b.height, fadeFar] : [-CUT_ROOM, 0], overNear ? [b.edge - near, fadeNear] : [-CUT_ROOM, 0]];
  const [[top, fadeTop], [bottom, fadeBottom]] = below ? ends.reverse() : ends;
  const start = top + CUT_ROOM; // the mask starts CUT_ROOM above the bubble
  const end = m.sp.h.v - bottom + CUT_ROOM;
  m.el.style.clipPath = `inset(${top}px ${-SIDE_ROOM}px ${bottom}px)`;
  m.el.style.maskImage = `linear-gradient(transparent ${start}px, #000 ${start + fadeTop}px, #000 ${end - fadeBottom}px, transparent ${end}px)`;
  // Its buttons stay in view.
  m.el.style.setProperty("--lift", `${Math.max(0, Math.min(bottom + fadeBottom, m.sp.h.v - top - fadeTop - CLOSE_MIN))}px`);
  m.cut = true;
}

function uncut(m) {
  if (!m.cut) return;
  m.cut = false;
  m.el.style.clipPath = m.el.style.maskImage = "";
  m.el.style.removeProperty("--lift");
}

/** Looking back, the close button is on the corner of a reply as ever: the furthest one in
 *  view, or at the end of the view once its corner is past that. It glides over to the
 *  next. Whether it still moves. */
function placeClose(b, below, dt) {
  const end = b.edge + b.view;
  const shows = ({ m }) => m.sp && !m.gone && !m.out && Math.min(m.sp.y.v + m.sp.h.v, end) - Math.max(m.sp.y.v, b.edge);
  const inView = b.spans.filter((s) => shows(s) >= Math.min(CLOSE_MIN, s.m.sp.h.v - 1));
  const on = (inView.findLast(({ m }) => m.kind === "ai") ?? inView.at(-1) ?? b.spans[0])?.m;
  if (!on?.sp) return false;
  const width = on.sp.w.v;
  const x = placeX(on, width)[0] + width;
  const y = Math.min(on.sp.y.v + on.sp.h.v, end);
  const c = (b.close ??= { on, x, y, dx: new Spring(0, GLIDE), dy: new Spring(0, GLIDE) });
  if (c.on !== on) {
    c.on = on;
    c.dx.v = c.x - x;
    c.dy.v = c.y - y;
  }
  const moving = [c.dx.run(dt), c.dy.run(dt)].some(Boolean);
  c.x = x + c.dx.v;
  c.y = y + c.dy.v;
  const up = c.y - (b.edge - (b.box ? CHAT_GAP : 0)); // from where viewEl starts
  closeEl.style.translate = `${c.x - b.left}px ${below ? up : -up}px`;
  return moving;
}

/** Where the chat takes clicks and the wheel, for pet.js to tell main.rs. Looking back, no
 *  more of a bubble than shows; and once the wheel has turned, the gaps between them as
 *  well, which come by under the cursor, until it leaves the chat (cursorOut). */
export function chatRects() {
  if (chatEl.classList.contains("away")) return [];
  const rects = (parts) => [...chatEl.querySelectorAll(parts)].map((e) => e.getBoundingClientRect());
  const b = chat?.browse;
  const acts = [...chatEl.querySelectorAll(".msg:is(.hover, :has(:focus-visible)):not(.gone, .noacts, .standby, .out) > .acts")].map((e) => {
    const r = e.getBoundingClientRect();
    // With the cursor on the bubble, all the way along its side: it may be on its way over
    // from anywhere on it (aimAt).
    const side = e.parentElement.classList.contains("hover") && e.parentElement.querySelector(":scope > .card").getBoundingClientRect();
    if (!side) return r;
    const top = Math.min(r.top, b ? Math.max(side.top, viewEl.getBoundingClientRect().top) : side.top);
    return new DOMRect(r.x, top, r.width, Math.max(r.bottom, b ? 0 : side.bottom) - top);
  });
  for (const r of [peekRect(), pickRect()]) if (r) acts.push(r);
  if (!b) return [...rects(".msg:not(.gone, .standby) > .card, .msg:not(.gone, .standby, .nox) > .x"), ...acts];
  const around = [...rects(".view > .x, .view > .bar:not([hidden])"), ...acts];
  if (b.box) around.push(b.box.card.getBoundingClientRect());
  const view = viewEl.getBoundingClientRect();
  if (b.wheeled) return [view, ...around];
  const shown = b.spans.filter(({ m }) => !m.gone && !m.out).map(({ m }) => {
    const r = m.card.getBoundingClientRect();
    const top = Math.max(r.top, view.top);
    return new DOMRect(r.x, top, r.width, Math.max(0, Math.min(r.bottom, view.bottom) - top));
  });
  return [...shown.filter((r) => r.height > 0), ...around];
}

/**
 * A bubble's left edge, and its tail's place across from that. A short bubble grows from
 * its tail beside the pet across towards the other side, the reply rightwards and the
 * user's side leftwards; once it reaches CHAT_REACH past the middle it grows out on its
 * own side instead, so long replies stay on the left and long messages on the right.
 * The middle is the pet's (`petX`), which near a side of the screen isn't the column's.
 * Either way its buttons have their room beside it (ACTS_ROOM). All that is within its lane
 * (laneOf), so a reply too wide for the small one grows out to both sides.
 * The tail stays put, sliding along the bubble (clear of the rounded corners) only
 * when the bubble can't move any further.
 */
function placeX(m, w) {
  const [from, lane] = laneOf(m.kind === "ai" ? w : 0);
  const mid = petX - from;
  const room = Math.max(0, lane - w);
  if (m.kind === "ai") {
    const tail = mid - TAIL_REACH;
    const x = clamp(Math.min(tail - TAIL_INSET, mid + CHAT_REACH - w), 0, Math.max(0, room - ACTS_ROOM.ai));
    return [from + x, clamp(tail - x, 21, Math.max(21, w - 17))];
  }
  const tail = mid + TAIL_REACH;
  const least = m.kind === "me" ? Math.min(ACTS_ROOM.me, room) : 0;
  const x = clamp(Math.max(tail + TAIL_INSET - w, mid - CHAT_REACH), least, room);
  return [from + x, clamp(tail - x, 17, Math.max(17, w - 21))];
}

/** The part of the column a bubble `w` wide is placed in, where it starts and how wide it is: round
 *  the pet, as far as the column goes. */
function laneOf(w) {
  const lane = Math.min(chatWidth, Math.max(LANE, w + ACTS_ROOM.ai));
  return [clamp(petX - lane / 2, 0, chatWidth - lane), lane];
}

let animating = false;
let lastFrame = 0;
let chatWidth = 0;
/** The pet's middle across the chat's column. */
let petX = 150;
let lastHits = 0;

/** The three sizes of a reply's box on this screen. */
let sizes = sizesOn(screen.availWidth, screen.availHeight);

/** The room the biggest of them takes on this screen, for the window to have (pet.js, growRoom):
 *  px high and wide. */
export function chatRoom() {
  const big = sizesOn(screen.availWidth, screen.availHeight)[2];
  return { high: big.high, wide: columnOf(big) + 16 };
}

function animate() {
  if (animating) return;
  animating = true;
  lastFrame = performance.now();
  requestAnimationFrame(frame);
}

function frame(t) {
  const dt = Math.min(0.05, (t - lastFrame) / 1000);
  lastFrame = t;
  let moving = stepFolds(dt);
  if (stepBack(dt)) moving = true;
  const b = chat?.browse;
  const below = chatEl.classList.contains("below");
  const fade = b && fades(b);
  for (const m of msgs) {
    if (!m.sp) continue; // not laid out yet
    if (m.wait > 0 && !m.gone) {
      m.wait -= dt; // after the one before it (layoutChat)
      moving = true;
    } else {
      const still = Object.values(m.sp).filter((s) => s.run(dt)).length === 0;
      if (!still) moving = true;
      else if (m.slow) {
        // It is there: from here on it moves like any other.
        m.slow = false;
        for (const [k, spring] of [["y", MOVE], ["s", POP], ["o", FADE]]) [m.sp[k].k, m.sp[k].c] = spring;
      }
    }
    if (m.gone && m.sp.o.v < 0.03) {
      m.el.remove();
      msgs.delete(m);
      m.sp = null; // back on show later, it comes in afresh
      if (!msgs.size) pet.renderBubble(); // whatever the chat kept out of the way comes back
      continue;
    }
    // One on its way out goes as it was, cut where it was cut.
    if (b && !m.gone && m !== b.box) {
      cut(m, b, below, fade);
      if (m.out && m !== chat.editing) continue;
    } else if (!m.gone) {
      if (m.out) m.el.classList.toggle("out", (m.out = false));
      uncut(m);
    }
    const { y, w, h, s, o, j } = m.sp;
    // At its new size, or a while after it got it, as its words may keep it on the move, it goes
    // back to keeping up with them as ever.
    const settled = (x) => x.v === x.to || now() - (m.sizedAt ?? 0) > BLOW_MS;
    for (const x of [w, h]) if (x.k === BLOW[0] && settled(x)) [x.k, x.c, x.eps] = SIZE;
    const [width, height] = [clamp(w.v, 0, chatWidth), Math.max(0, h.v)];
    const [x, tail] = placeX(m, width);
    m.el.style.width = `${width}px`;
    m.el.style.height = `${height}px`;
    m.el.style.setProperty("--tail-x", `${tail}px`);
    // Grows out of, and shrinks back into, the tip of its tail; stacked up away from the
    // pet, or, below it, down.
    m.el.style.transformOrigin = below ? `${tail}px -14px` : `${tail}px ${height + 14}px`;
    m.el.style.transform = `translate(${x}px, ${below ? y.v : -y.v}px) scale(${s.v * (1 + j.v)}, ${s.v * (1 - 0.8 * j.v)})`;
    m.el.style.opacity = clamp(o.v, 0, 1);
    if (m.growing && (b || h.v >= m.nh - 1 || h.v === h.to)) {
      m.growing = false;
      if (!b) m.card.classList.remove("scroll", "filling");
    }
    const held = b && !m.gone && b.spans.find((s) => s.m === m && s.extra);
    if (held) scrollCard(held, below);
    // Followed as it is written, its last words are what shows, once the view is back with them.
    else if (m.fold ? m.foldEnd : follows(m)) {
      const rises = !m.fold && glide(m);
      if (m.behind?.run(dt)) moving = true;
      else m.behind = null;
      m.card.scrollTop = rises ? 0 : m.card.scrollHeight - m.card.clientHeight - (m.behind?.v ?? 0);
    } else if (m.fold) m.card.scrollTop = 0;
    else if (m.opening) {
      m.card.scrollTop = showRow(m, m.card.scrollTop, h.to - 2 * CARD_BORDER);
      if (!m.slides?.size) m.opening = null;
    }
  }
  if (b && placeClose(b, below, dt)) moving = true;
  placePeek(sameCite);
  placePick();
  if (t - lastHits > 120 || !moving) {
    lastHits = t;
    pet.queueHitRects();
  }
  animating = moving;
  if (moving) requestAnimationFrame(frame);
}

/** As reply `m`, followed, gets longer, its words go up smoothly rather than a line at a time. In a
 *  card that is getting as high as they are, they go with its top, the newest line coming into view
 *  under them (gives back true then); in one that scrolls, they catch up with their end on a
 *  spring. How far that is is kept here: the browser may have the card at the end by now. */
function glide(m) {
  const { scrollHeight: tall, clientHeight } = m.card;
  const rises = !m.card.classList.contains("scroll");
  // Until now all of them went with the top of the card.
  const left = m.rises ? tall - clientHeight : tall - (m.tall ?? tall);
  m.tall = tall;
  m.rises = rises;
  if (rises) m.behind = null;
  else if (left > 0 && !CALM.matches) {
    m.behind ??= new Spring(0, SCROLL);
    m.behind.v = Math.min(m.behind.v + left, tall - clientHeight);
  }
  return rises;
}

/** What is folding up or opening moves on by `dt`, its bubble keeping to its size all the
 *  way, so that the answer under it stays where it is. Whether anything still is. */
function stepFolds(dt) {
  const folding = [...msgs].filter((m) => m.fold || m.slides?.size);
  if (!folding.length || !chat) return false;
  for (const m of folding) {
    if (m.fold && !m.fold.run(dt)) foldDone(m);
    else if (m.fold) m.work.style.height = `${Math.max(0, m.fold.v)}px`;
    for (const [box, height] of m.slides ?? []) {
      const moving = height.run(dt);
      box.style.height = moving ? `${Math.max(0, height.v)}px` : "";
      if (moving) continue;
      box.hidden = !height.to;
      m.slides.delete(box);
    }
  }
  layoutChat();
  for (const m of folding) if (chat.browse && m.opening) showRowBack(m);
  for (const m of folding) {
    // On its way to another size of box, it gets there in its own time.
    if (!m.sp || now() - (m.sizedAt ?? 0) < BLOW_MS) continue;
    m.sp.h.v = m.sp.h.to;
    m.sp.h.vel = 0;
  }
  return folding.some((m) => m.fold || m.slides?.size);
}

// ---- the card that says more (peek.js)

/** What has one: the pages a reply points at, what it looked up on its way and the screenshots it
 *  took (steps taken together as one, or, opened up, each of them), the pictures it was given, and
 *  what went wrong. */
const PEEKS =
  '.cite, .step:is(.online, .shot):not(.open), .step.online.open .one, .step.open .one.pic, .files .chip.pic, .step[data-how="retry"] .line, .err button.why';

/** What draws the card for `at`, one of PEEKS, if it has one. */
function drawerOf(at) {
  if (at.tries) return (box) => (at.card = drawTrouble(box, at.tries, () => copyOut(report(at.tries))));
  const open = (url) => invoke("open_link", { url });
  if (at.dataset.cites) return (box) => (at.card = drawSources(box, pagesOf(at), open));
  if (at.file || at.shots?.length) {
    const name = (i) => (at.shots.length > 1 ? `它第 ${i + 1} 次看到的屏幕` : "它看到的屏幕");
    const list = at.file
      ? [{ name: at.file.name, picture: pictureOf(at.file.id) }]
      : at.shots.map((s, i) => ({ name: name(i), picture: pictureOf(s.shot) }));
    // The latest, or the one gone through to.
    const i = Math.min(cardOf(at)?.at() ?? Infinity, list.length - 1);
    return (box) => (at.card = drawPictures(box, list, { i, big: Boolean(at.big), zoom: () => zoom(at) }));
  }
  if (!at.looked) return null;
  if (at.looked[0].how !== "search") {
    const pages = at.looked.flatMap(readBy);
    // Drawn again with more come in, it stays on the page it was on.
    const i = Math.min(cardOf(at)?.at() ?? 0, pages.length - 1);
    return pages.length ? (box) => (at.card = drawSources(box, pages, open, i)) : null;
  }
  // Gone through to another search than it came up with, that one still shows as more comes in.
  const was = cardOf(at)?.at();
  const i = was === undefined || was === at.shown ? at.first : was;
  at.shown = at.first;
  return (box) => (at.card = drawSearches(box, at.looked, foundBy, open, i));
}

/** Picture number `id` of the chat, as the backend has it (files.rs): `img` once it is here, null
 *  if it can't be had, and `here`, which promises that. Asked for once. */
function pictureOf(id) {
  const { seq, pictures } = chat;
  if (pictures.has(id)) return pictures.get(id);
  const p = { img: undefined };
  const load = async () => {
    const img = new Image();
    img.draggable = false;
    img.src = (await invoke("ai_picture_get", { chat: seq, id })) ?? "";
    await img.decode();
    return img;
  };
  p.here = load()
    .catch(() => null)
    .then((img) => (p.img = img));
  pictures.set(id, p);
  return p;
}

/** A click on `at`, which has pictures, or on one in its card: as big as there is room for, or
 *  back to how it comes up. */
function zoom(at) {
  const up = peeksAt(at);
  if (!up) look(at, true);
  at.big = !(up && at.big);
  if (up) relook(at);
}

/** The pages search `step` found; nothing when the provider didn't say. */
const foundBy = (step) => step.found?.map((n) => chat.sources.get(n)).filter(Boolean);

/** The pages `step` opened, with what is known of them from a search. */
const readBy = (step) => (step.what ?? []).map((url) => [...chat.sources.values()].find((s) => s.url === url) ?? { url, title: "", date: "", about: "" });

/** The card for `at`, one of PEEKS; right away with `now`. */
function look(at, now = false) {
  const draw = chat && drawerOf(at);
  if (!draw) return;
  if (at.dataset.cites) at.spot = spotOf(at);
  if (!peeksAt(at)) at.big = false;
  // With what there is to say by the time it comes: there may be more by then.
  peek(at, (box) => (drawerOf(at) ?? draw)(box), now);
}

/** Where label `at` is, to find it again once its words are drawn again: its reply, and which
 *  of the labels there for the same pages it is (the numbers are the chat's, so a page may be
 *  pointed at more than once). */
function spotOf(at) {
  const msg = at.closest(".msg");
  return { msg, i: msg ? spotIn([...msg.querySelectorAll(".cite")], at) : -1 };
}

/** The card for `at` drawn again, if it is up: there is more to it now. */
function relook(at) {
  const draw = chat && drawerOf(at);
  if (draw) repeek(at, draw);
}

/** The card for `at`, if it is the one up: its pages as they are gone through there. */
const cardOf = (at) => (peeksAt(at) ? at.card : null);

/** The pages label `at` stands for. */
const pagesOf = (at) => at.dataset.cites.split(" ").map((n) => chat.sources.get(Number(n))).filter(Boolean);

/** The label that took the place of `was`, its words drawn again: in the same reply, the same
 *  one of those for its pages. */
function sameCite(was) {
  const { msg, i } = was.spot ?? {};
  if (!msg?.isConnected) return null;
  const now = atSpot([...msg.querySelectorAll(".cite")], was.dataset.cites, i);
  if (now) Object.assign(now, { card: was.card, spot: was.spot });
  return now;
}

/** A click on what went wrong copies it, the card saying so. */
function copyTrouble(at) {
  look(at, true);
  const done = copyOut(report(at.tries));
  setTimeout(() => at.card?.copied(done));
}

/** What the pet does while chatting, all at one desk. */
export function chatSlug() {
  if (pet.askingClaude()) return ANIMS.chatAsk[0];
  if (composing()) return ANIMS.chatListen[0];
  if (chat.reply?.steps.some((s) => s.state === "busy" && s.how === "file")) return ANIMS.chatFile[0];
  const web = chat.reply?.steps.find((s) => s.state === "busy" && ["search", "link", "read"].includes(s.how));
  if (web) return (web.how === "read" ? ANIMS.chatRead : ANIMS.chatSearch)[0];
  if (chat.phase === "waiting") return (chat.reading ? ANIMS.chatFile : ANIMS.chatPonder)[0];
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
  // Files given and waiting for a box hold it too.
  if (chat.phase !== "idle" || chat.held.length || boxHolds(composing(), chat.editing, document.hasFocus())) chat.quietSince = t;
  else if (t - chat.quietSince >= CHAT_IDLE_MS) closeChat();
}

/** Over the bubbles on show while the wheel pulls at them (pulled). */
const moreEl = el("div", "older");
moreEl.innerHTML = `${FOLD_ICON}<span>再滚一下，看前面聊的</span>`;

/** Looking back, the part of the chat's column the strip shows in: it takes the wheel in the
 *  gaps between the bubbles, and has the close button, which goes by the bubbles (placeClose),
 *  and the bar for where in the chat it is. */
const viewEl = el("div", "view");
const barEl = el("div", "bar");
const closeEl = closeButton();
barEl.append(el("i"));
viewEl.append(closeEl, barEl);

/** Whether long lines of code wrap, in every code block; kept for the next time as well. */
function wrapCode(on) {
  chatEl.classList.toggle("nowrap", !on);
  for (const b of chatEl.querySelectorAll(".code-wrap")) b.setAttribute("aria-pressed", on);
  try {
    localStorage.setItem("codeWrap", on);
  } catch {}
}

/** `p`: what the chat does things with (pet.js, `pet`). */
export function startChat(p) {
  pet = p;
  chatEl.prepend(viewEl, moreEl);
  // Not in the chat, which is hidden while a request is up: it would be read nothing from there.
  document.body.append(readOutEl);
  try {
    chatEl.classList.toggle("nowrap", localStorage.getItem("codeWrap") === "false");
  } catch {}
  startPeek(chatEl, () => pet.edges, pet.queueHitRects);
  startPick(chatEl, () => pet.edges, pet.queueHitRects, quoteWords);
  startIcons(async (url) => {
    // Only for pages its searches found or that it read, as the backend would say no to others
    // (ai/icons.rs); they may come in later, so nothing is settled about the site yet.
    const known = chat && [...chat.sources.values()].some((s) => s.url === url && s.n < OWN_LINKS);
    return known ? invoke("site_icon", { chat: chat.seq, url }) : undefined;
  });
  barEl.addEventListener("pointerdown", dragBar);
  // As on the copy button: the focus stays in the box.
  viewEl.addEventListener("mousedown", (e) => e.preventDefault());
  document.addEventListener("keydown", (e) => {
    if (!chat || composing()) return;
    if (e.key === "Escape") {
      // A card or a picture up big goes first, then the chat.
      if (!peekUp()) return closeChat();
      e.preventDefault();
      return unpeek(true);
    }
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
    if (composing() || e.target.closest("button, a, .peek") || !getSelection().isCollapsed) return;
    chat.attended = true; // clicked on, so being looked at
    focusStandby();
  });
  // The wheel over the bubbles scrolls through the chat.
  chatEl.addEventListener(
    "wheel",
    (e) => {
      if (!chat || chatEl.classList.contains("away")) return;
      // What the provider said, when there is more of it than shows, scrolls itself.
      const said = e.target.closest(".peek :is(.said, .hits)");
      if (said && said.scrollHeight > said.clientHeight + 1) return;
      if (e.target.closest(".peek")) return e.preventDefault();
      const dy = e.deltaY * ([1, 40, 400][e.deltaMode] ?? 1);
      if (!dy || Math.abs(e.deltaX) > Math.abs(dy)) return; // across a table or a formula
      // More typed than the box shows, or more files: the wheel over it is the box's own.
      const own = e.target.closest("textarea, .files");
      if (own && own.scrollHeight > own.clientHeight + 1) return;
      e.preventDefault();
      // Down goes to what is lower down: newer bubbles above the pet, older ones below it.
      scrollChat(chatEl.classList.contains("below") ? dy : -dy);
      if (chat.browse) chat.browse.wheeled = true;
    },
    { passive: false },
  );
  chatEl.addEventListener("scroll", onCardScroll, true); // it doesn't bubble
  // Its scrollbar, maybe, or a fold in it: where it is from here on is the user's doing.
  chatEl.addEventListener("pointerdown", () => chat?.reply && (chat.reply.toEnd = false));
  // Links in a reply open in the browser, not in the pet's page; a code block's button
  // copies the code.
  chatEl.addEventListener("click", (e) => {
    const copy = e.target.closest(".code-copy");
    if (copy) {
      e.stopPropagation();
      copyWith(copy.closest(".code").querySelector("pre")?.textContent, copy, "复制代码");
      return;
    }
    if (e.target.closest(".code-wrap")) {
      e.stopPropagation();
      wrapCode(chatEl.classList.contains("nowrap"));
      refit();
      return;
    }
    const pic = !e.target.closest(".drop") && e.target.closest(".files .chip.pic, .step.open .one.pic");
    if (pic) return zoom(pic);
    const cite = e.target.closest(".cite");
    if (cite) {
      // The one its card shows, if it is up.
      const page = cardOf(cite)?.current() ?? pagesOf(cite)[0];
      if (!peeksAt(cite)) unpeek(true); // clicked before its card came: it needn't any more
      if (page) invoke("open_link", { url: page.url });
      return;
    }
    const a = e.target.closest("a[href]");
    if (!a) return;
    e.preventDefault();
    invoke("open_link", { url: a.getAttribute("href") });
  });
  // A middle click on a link would open it in a window of the pet's own: in the browser too.
  chatEl.addEventListener("auxclick", (e) => {
    const a = e.target.closest("a[href]");
    if (!a) return;
    e.preventDefault();
    if (e.button === 1) invoke("open_link", { url: a.getAttribute("href") });
  });
  chatEl.addEventListener("pointerover", (e) => {
    const at = e.target.closest(PEEKS);
    if (at) look(at);
    else if (e.target.closest(".peek")) stayPeeking();
    else unpeek();
  });
  chatEl.addEventListener("pointerout", (e) => {
    if (!e.relatedTarget?.closest?.(`.peek, ${PEEKS}`)) unpeek();
  });
  chatEl.addEventListener("focusin", (e) => {
    const at = e.target.closest(PEEKS);
    if (at && e.target.matches(":focus-visible")) look(at, true);
    else if (e.target.closest(".peek")) stayPeeking();
  });
  chatEl.addEventListener("focusout", (e) => {
    if (e.target.closest(`.peek, ${PEEKS}`) && !e.relatedTarget?.closest?.(`.peek, ${PEEKS}`)) unpeek();
  });
  // The arrows go through the pages of a label with the focus on it, or the searches of a row, where
  // there is more than one; down goes into its card, for what is there to be opened. In the card,
  // the keys are its own (peekKeys).
  chatEl.addEventListener("keydown", (e) => {
    if (e.target.closest(".peek")) return peekKeys(e);
    const at = e.target.closest(PEEKS);
    if ((e.key === "Enter" || e.key === " ") && e.target.matches(".chip.pic .name, .one.pic")) {
      e.preventDefault();
      return zoom(at);
    }
    const card = at && cardOf(at);
    if (!card) return;
    const way = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
    if (way && card.count > 1) {
      e.preventDefault();
      card.go(way);
    } else if (e.key === "ArrowDown" && intoPeek()) e.preventDefault();
  });
  // As on the copy button: the focus stays where it was, so that keys typed next go on into
  // the chat.
  chatEl.addEventListener("mousedown", (e) => {
    if (e.target.closest(`.peek, .step .line, ${PEEKS}`)) e.preventDefault();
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
