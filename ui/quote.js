// Words picked in the chat (chat.js): a little button by them quotes them, as what the next
// message is about, and the menu on a bubble (pet.js) copies them, or all of it, as plain text.
// The words of a reply are drawn from Markdown; here they come back out of the page as text.

import { el, pix, clamp } from "./util.js";
import { tidy } from "./thread.js";

/** Between the words and the button, and the least between the button and the window's edge. */
const GAP = 5;
const MARGIN = 6;
/** How long the button says where the words went, when there is no box yet for them to show in. */
const SAID_MS = 1600;

/** What is in a bubble but isn't words said in it: how a reply got there, the labels of its
 *  sources, buttons, files. */
const NOT_WORDS = "button, .head, .step, .cite, .code-bar, .files, .ghost, .acts, .x, .tail";

/** The words in `part`, taken out of the page (a clone): lists with their marks, formulas as
 *  they were written. `from`: the number its first list starts at, if it starts inside one. */
export function wordsIn(part, from = null) {
  const box = el("div");
  box.append(part);
  for (const x of box.querySelectorAll(NOT_WORDS)) x.remove();
  for (const f of box.querySelectorAll(".katex")) {
    const tex = f.querySelector("annotation")?.textContent;
    if (tex) f.replaceWith(f.closest(".math") ? `$$${tex}$$` : `$${tex}$`);
  }
  const first = box.querySelector("ol, ul");
  for (const li of box.querySelectorAll("li")) {
    const list = li.parentElement;
    const start = list === first && from !== null ? from : list.start || 1;
    const mark = list.tagName === "OL" ? `${start + [...list.children].indexOf(li)}. ` : "• ";
    const text = li.firstElementChild?.tagName === "P" && !li.firstChild.textContent.trim() ? li.firstElementChild : li;
    text.prepend(mark);
  }
  // In the page, though out of sight: only there does it know what starts a new line.
  box.style.cssText = "position: fixed; left: -9999px; width: 9000px; white-space: normal";
  document.body.append(box);
  const text = box.innerText;
  box.remove();
  return tidy(text);
}

/** The words picked in range `r`. */
function wordsOf(r) {
  const at = (n) => (n.nodeType === 1 ? n : n.parentElement);
  const li = at(r.startContainer).closest("li");
  const from = li && li.parentElement.tagName === "OL" ? (li.parentElement.start || 1) + [...li.parentElement.children].indexOf(li) : null;
  const part = r.cloneContents();
  const list = at(r.commonAncestorContainer);
  if (!/^(OL|UL)$/.test(list.tagName)) return wordsIn(part, from);
  // Items alone, without the list they are in.
  const whole = list.cloneNode(false);
  whole.append(part);
  return wordsIn(whole, from);
}

let box = null;
let around = null;
let moved = null;
let quote = null;
/** The left button is down: the words are still being picked. */
let picking = false;
/** Where it last was, so as not to write the same again. */
let spot = "";

const button = el("button", "pick");
button.hidden = true;
/** The menu on a bubble quotes them as well (pet.js): not both at once. */
const menu = document.getElementById("menu");

/** The range of words picked in the chat's bubbles, not in a box being typed in; null when there
 *  are none. */
function picked() {
  const s = getSelection();
  if (!s.rangeCount || s.isCollapsed) return null;
  const r = s.getRangeAt(0);
  const bubble = (n) => (n.nodeType === 1 ? n : n.parentElement)?.closest(".msg:not(.compose, .gone) .body");
  return box?.contains(r.commonAncestorContainer) && (bubble(r.startContainer) || bubble(r.endContainer)) ? r : null;
}

/** The words picked in the chat, "" for none. */
export function pickedWords() {
  const r = picked();
  return r ? wordsOf(r) : "";
}

/** No words are picked any more. */
export function unpick() {
  if (picked()) getSelection().removeAllRanges();
  hide();
}

function hide() {
  if (button.hidden) return;
  clearTimeout(button.saying);
  button.hidden = true;
  spot = "";
  moved();
}

function draw(text) {
  button.innerHTML = pix("quote");
  button.append(text);
}

/** Puts the button by the words picked: over the first line of them in view, or under the last
 *  one where there is no room over it; away while there are none, or none of them shows. */
export function placePick() {
  if (button.saying) return;
  const r = !picking && menu.hidden && !box?.classList.contains("away") && picked();
  if (!r) return hide();
  const card = (n) => (n.nodeType === 1 ? n : n.parentElement).closest(".msg")?.querySelector(":scope > .card");
  const views = [...new Set([card(r.startContainer), card(r.endContainer)])].filter(Boolean).map((c) => c.getBoundingClientRect());
  const lines = [...r.getClientRects()].filter((l) => l.width > 1 && views.some((v) => (l.top + l.bottom) / 2 > v.top && (l.top + l.bottom) / 2 < v.bottom));
  if (!lines.length) return hide();
  const fresh = button.hidden;
  if (fresh) draw("引用");
  button.hidden = false;
  const { offsetWidth: w, offsetHeight: h } = button;
  const edges = around();
  const [left, right] = [MARGIN + edges.left, innerWidth - MARGIN - edges.right - w];
  const first = lines.reduce((a, l) => (l.top < a.top ? l : a));
  const last = lines.reduce((a, l) => (l.bottom > a.bottom ? l : a));
  const over = first.top - GAP - h >= MARGIN + edges.top;
  const line = over ? first : last;
  const x = Math.round(clamp((line.left + line.right) / 2 - w / 2, left, Math.max(left, right)));
  const y = Math.round(over ? first.top - GAP - h : last.bottom + GAP);
  const now = `${x} ${y}`;
  if (now === spot) return;
  spot = now;
  button.style.left = `${x}px`;
  button.style.top = `${y}px`;
  moved();
}

/** Where the button is, at its full size while it still pops up, for the window to take clicks
 *  there; undefined while it is away. */
export const pickRect = () => (button.hidden ? undefined : new DOMRect(button.offsetLeft, button.offsetTop, button.offsetWidth, button.offsetHeight));

/** The button says where the words quoted went, while there is no box yet for them to show in:
 *  where it is, or with it away, by `at` (`{ x, y }` in the window: where the menu that quoted
 *  them was opened). */
export function waiting(at = null) {
  if (button.hidden && !at) return;
  clearTimeout(button.saying);
  draw("等它说完，会放进输入框");
  if (button.hidden) {
    button.hidden = false;
    const { offsetWidth: w, offsetHeight: h } = button;
    const edges = around();
    const [left, right] = [MARGIN + edges.left, innerWidth - MARGIN - edges.right - w];
    const [top, bottom] = [MARGIN + edges.top, innerHeight - MARGIN - edges.bottom - h];
    const over = at.y - GAP - h >= top;
    button.style.left = `${Math.round(clamp(at.x - w / 2, left, Math.max(left, right)))}px`;
    button.style.top = `${Math.round(clamp(over ? at.y - GAP - h : at.y + GAP, top, Math.max(top, bottom)))}px`;
    spot = "";
  }
  button.saying = setTimeout(() => {
    button.saying = 0;
    hide();
  }, SAID_MS);
  moved();
}

/** `chatEl`: what the bubbles are in; `edges`: how much of the window is off screen on each side;
 *  `onMove`: called when the button comes, goes or moves; `give`: takes the words quoted, and
 *  says whether they are in a box now (or else wait for one). */
export function startPick(chatEl, edges, onMove, give) {
  [box, around, moved, quote] = [chatEl, edges, onMove, give];
  document.body.append(button);
  // The words stay picked, and the focus where it is.
  button.addEventListener("mousedown", (e) => e.preventDefault());
  button.onclick = () => {
    const text = pickedWords();
    if (!text || button.saying) return;
    const shown = quote(text);
    getSelection().removeAllRanges();
    if (shown) return hide();
    waiting();
  };
  chatEl.addEventListener("pointerdown", (e) => {
    if (e.button === 0) picking = true;
    placePick();
  });
  const done = () => {
    if (!picking) return;
    picking = false;
    placePick();
  };
  window.addEventListener("pointerup", done, true);
  window.addEventListener("pointercancel", done, true);
  // Let go of where the page didn't hear of it.
  window.addEventListener("pointermove", (e) => !(e.buttons & 1) && done(), true);
  document.addEventListener("selectionchange", placePick);
  chatEl.addEventListener("scroll", placePick, true);
}
