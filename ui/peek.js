// The little card that comes up over the chat with the cursor (or the keyboard's focus) on
// something that has more to it: the pages a reply points at, what it looked up on its way, the
// pictures it was given or took, and what went wrong with it. One at a time, by what it is
// about, inside the part of the window on screen.

import { el, clamp } from "./util.js";
import { art, rowWords } from "./steps.js";
import { hostOf, siteOf } from "./cites.js";
import { iconHere, iconOf } from "./icons.js";
import { tell } from "./trouble.js";

/** The cursor is on a thing this long before its card comes: one only passing by brings up none. */
export const SHOW_MS = 400;
/** The same with another card up already: sooner, to go from one to the next, but not at once, as
 *  there may be others on the way to that card. */
const NEXT_MS = 250;
/** The cursor may be off both for this long on its way over. */
const HIDE_MS = 180;
/** With a picture up big, off it for this long: the window grows for that, and under way, the cursor
 *  may seem to be off what it is still on. */
const HIDE_BIG_MS = 1200;
/** Room left round the card, and between it and what it is about (part of the card's box, so
 *  that the cursor gets across). */
const MARGIN = 6;
const GAP = 7;
/** How long what was there before takes to go (style.css `head-out`). */
const SWAP_MS = 320;

let host = null;
let edges = () => ({ left: 0, top: 0, right: 0, bottom: 0 });
let moved = () => {};
/** { el, about, above } while it is up. */
let card = null;
let timer = 0;
/** What the card coming up is about, until it is up. */
let coming = null;

/** `box`: what the card goes in; `around`: how much of each side of the window is off the
 *  screen; `onMove`: called when the card comes, goes or moves. */
export function startPeek(box, around, onMove) {
  [host, edges, moved] = [box, around, onMove];
}

/** The card for `about` in a moment, filled by `draw(box)`; right away with `now`. The moment
 *  counts from the first call: the cursor going on to another part of the same thing doesn't
 *  start it again. */
export function peek(about, draw, now = false) {
  if (coming === about && !now) return;
  stayPeeking();
  if (card?.about === about) return;
  coming = about;
  timer = setTimeout(() => show(about, draw), now ? 0 : card ? NEXT_MS : SHOW_MS);
}

/** The cursor went off it: so does the card, unless it comes back in time. */
export function unpeek(now = false) {
  stayPeeking();
  if (now) drop();
  else timer = setTimeout(drop, card?.el.querySelector(".big") ? HIDE_BIG_MS : HIDE_MS);
}

/** The cursor is on the card: it stays, and no other comes. */
export function stayPeeking() {
  clearTimeout(timer);
  coming = null;
}

/** Where the card takes clicks, if it is up. */
export const peekRect = () => card?.el.getBoundingClientRect();

/** Whether a card is up at all. */
export const peekUp = () => card !== null;

/** Whether the card is about `node`. */
export const peeksAt = (node) => card?.about === node;

/** The card for `about`, if it is up, drawn afresh by `draw(box)`. With the keyboard's focus in
 *  it, that stays on the same one of what can be opened there. */
export function repeek(about, draw) {
  if (card?.about !== about) return;
  const paper = card.el.firstChild;
  const had = openers().indexOf(document.activeElement);
  paper.replaceChildren();
  paper.className = "paper";
  paper.onclick = null;
  draw(paper);
  if (had >= 0) (openers()[had] ?? openers().at(-1) ?? focusOf(about))?.focus();
  placePeek();
  moved();
}

/** What can be opened on the page the card shows: its links to pages. */
function openers() {
  const page = card?.el.querySelector(".stage > :last-child");
  if (!page) return [];
  return page.matches("button") ? [page] : [...page.querySelectorAll("button")];
}

/** What takes the focus for the card about `about`. */
const focusOf = (about) => (about?.matches("[tabindex], button, a") ? about : about?.querySelector("[tabindex]"));

/** The keyboard's focus goes into the card, on the first of what can be opened there; whether it
 *  did. */
export function intoPeek() {
  const first = openers()[0];
  first?.focus();
  return Boolean(first);
}

/** A key with the focus in the card: up and down go through what can be opened on its page, left
 *  and right through its pages; Escape, or up from the first, goes back to what it is about. */
export function peekKeys(e) {
  if (!card) return;
  const list = openers();
  const i = list.indexOf(document.activeElement);
  const way = { ArrowUp: -1, ArrowDown: 1, ArrowLeft: -1, ArrowRight: 1 }[e.key];
  if (e.key === "Escape" || (e.key === "ArrowUp" && i <= 0)) {
    e.preventDefault();
    e.stopPropagation(); // not the chat closing
    focusOf(card.about)?.focus();
  } else if (e.key === "ArrowUp" || e.key === "ArrowDown") {
    e.preventDefault();
    list[clamp(i + way, 0, list.length - 1)]?.focus();
  } else if (way) {
    const turn = card.el.querySelector(way < 0 ? ".pager .back" : ".pager .next");
    if (!turn) return;
    e.preventDefault();
    turn.click();
    // A page with nothing to open keeps the focus on its row, for Escape to go back from.
    (openers()[0] ?? focusOf(card.about))?.focus();
  }
}

function drop() {
  if (!card) return;
  const { el: gone } = card;
  card = null;
  gone.classList.add("gone");
  setTimeout(() => gone.remove(), 160);
  moved();
}

function show(about, draw) {
  coming = null;
  drop();
  if (!about.isConnected) return;
  const box = el("div", "peek");
  const paper = el("div", "paper");
  box.append(paper);
  draw(paper);
  host.append(box);
  card = { el: box, about };
  placePeek();
  moved();
}

/** Puts the card by what it is about, which may have moved; drops it with that gone. `same`
 *  finds what took its place, when the words around it were drawn again. */
export function placePeek(same = () => null) {
  if (!card) return;
  if (!card.about.isConnected) card.about = same(card.about);
  const at = card.about?.getBoundingClientRect();
  if (!at?.width) return drop();
  const { offsetWidth: w, offsetHeight: h } = card.el;
  const size = { width: innerWidth, height: innerHeight };
  const spot = cardSpot({ at, seen: shown(card.about), off: edges(), w, h, ...size });
  if (!spot) return drop();
  putCard(card.el, spot);
}

/** Puts a card (`.peek`) where `cardSpot` said. */
export function putCard(box, { x, above, edge, arrow }) {
  box.classList.toggle("under", !above);
  box.style.left = `${x}px`;
  box.style.top = above ? "" : `${edge}px`;
  box.style.bottom = above ? `${innerHeight - edge}px` : "";
  box.style.setProperty("--at", `${arrow}px`);
  box.style.setProperty("--gap", `${GAP}px`);
}

/** Where a card `w` by `h` goes for a thing at `at` (a rect), seen only between `seen.top` and
 *  `seen.bottom`, in a window `width` by `height` with `off` of each side off the screen: `x`
 *  its left; `above` it or under it; `edge`, the side next to the thing, from the top; `arrow`,
 *  where it points, from the card's left. Nothing when the thing is out of sight. */
export function cardSpot({ at, seen, off, w, h, width, height }) {
  const [top, bottom] = [off.top + MARGIN, height - off.bottom - MARGIN];
  // Scrolled out of what it is in, or off the screen: nothing to point at.
  if (at.bottom <= Math.max(seen.top, off.top) || at.top >= Math.min(seen.bottom, height - off.bottom)) return null;
  // Over it, where there is room: under it the hand is in the way.
  const above = at.top - h >= top || at.top - top > bottom - at.bottom;
  const left = off.left + MARGIN;
  const mid = at.left + Math.min(at.width, 120) / 2;
  const x = clamp(mid - w / 2, left, Math.max(left, width - off.right - MARGIN - w));
  // By the edge next to it, so that what changes in the card moves the other one; on the
  // screen all the same.
  const edge = above ? clamp(at.top, top + h, bottom) : clamp(at.bottom, top, Math.max(top, bottom - h));
  return { x, above, edge, arrow: clamp(mid - x, 16, w - 16) };
}

/** The part of the window `node` can be seen in: inside every box round it that cuts off what
 *  goes past it. */
function shown(node) {
  const boxes = [];
  for (let up = node.parentElement; up; up = up.parentElement) {
    if (getComputedStyle(up).overflowY !== "visible") boxes.push(up.getBoundingClientRect());
  }
  return within(boxes);
}

/** What is inside all of `boxes` (rects), top to bottom. */
export function within(boxes) {
  let [top, bottom] = [-Infinity, Infinity];
  for (const r of boxes) [top, bottom] = [Math.max(top, r.top), Math.min(bottom, r.bottom)];
  return { top, bottom };
}

/** Words in `box` give way to `text`: those there blur away upwards as the new ones come into
 *  focus from below. The first ones are just there. */
export function swapWords(box, text) {
  const was = box.lastElementChild;
  if (was && !was.classList.contains("was") && was.textContent === text) return;
  for (const old of box.children) {
    if (old.classList.contains("was")) continue;
    old.classList.add("was");
    setTimeout(() => old.remove(), SWAP_MS);
  }
  if (text) box.append(el("span", was ? "now" : "now first", text));
}

// ---- the pages a reply points at

const TILES = ["#b05025", "#3f6f78", "#6fab74", "#8a6fae", "#c4862b", "#5b7fb5"];

/** A site as a little tile: its icon, or, until that is here and where there is none, its first
 *  letter on a colour of its own. */
function tileOf(url, tile = el("i", "tile")) {
  const name = siteOf(url);
  const site = hostOf(url);
  tile.dataset.site = site;
  const show = (icon) => {
    if (tile.dataset.site !== site) return; // it is for another page by now
    tile.classList.toggle("icon", Boolean(icon));
    tile.textContent = icon ? "" : name[0].toUpperCase();
    tile.style.background = icon ? `url("${icon}") center / contain no-repeat` : TILES[[...name].reduce((n, c) => n + c.charCodeAt(0), 0) % TILES.length];
  };
  const icon = iconHere(url);
  show(icon);
  if (icon === undefined) iconOf(url).then((icon) => icon && show(icon));
  return tile;
}

/**
 * The `count` things of one card, one at a time, with a way to go through them after what else is
 * on `top`. `draw(i)` gives the page for one, and brings what is on `top` up to date with it;
 * `what`: what they are called; `i`: the first one shown.
 */
function leaf(box, top, count, what, draw, i = 0) {
  const stage = el("div", "stage");
  const at = el("span", "count");
  const go = (way) => {
    if (count < 2) return;
    i = (i + way + count) % count;
    show(way);
  };
  if (count > 1) {
    const pager = el("div", "pager");
    for (const [cls, title, way] of [
      ["back", `上一${what}`, -1],
      ["next", `下一${what}`, 1],
    ]) {
      const b = el("button", cls);
      b.title = title;
      b.innerHTML = '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M6 3.5 10.5 8 6 12.5"/></svg>';
      b.onclick = () => go(way);
      pager.append(b);
    }
    pager.firstChild.after(at);
    top.append(pager);
  }
  box.append(top, stage);

  function show(way = 0) {
    at.textContent = `${i + 1}/${count}`;
    const page = draw(i);
    const was = stage.lastElementChild;
    stage.append(page);
    if (!was) return;
    // The one before slides off the way it is left, the stage going over to the new one's
    // height.
    const from = was.offsetHeight;
    page.style.setProperty("--way", `${way * 14}px`);
    page.classList.add("in");
    was.style.setProperty("--way", `${way * -14}px`);
    was.classList.remove("in");
    was.classList.add("off");
    stage.style.height = `${from}px`;
    void stage.offsetHeight;
    stage.style.height = `${page.offsetHeight}px`;
    setTimeout(() => {
      was.remove();
      if (stage.lastElementChild !== page) return;
      stage.style.height = "";
      moved();
    }, 240);
  }
  show();
  return { at: () => i, go, count };
}

/** Draws pages `list` (`{ url, title, date, about }`) into the card one at a time. `open` opens
 *  one; `i`: the first one shown. */
export function drawSources(box, list, open, i) {
  box.classList.add("sources");
  const top = el("div", "top");
  const tile = el("i", "tile");
  const site = el("span", "site");
  top.append(tile, site);
  const draw = (i) => {
    const s = list[i];
    tileOf(s.url, tile);
    swapWords(site, hostOf(s.url));
    const page = el("button", "page");
    page.title = s.url;
    page.append(el("b", "", s.title || s.url));
    if (s.about) page.append(el("span", "about", s.about));
    page.append(el("small", "", [s.date, "点开看原文 ↗"].filter(Boolean).join(" · ")));
    page.onclick = () => open(s.url);
    return page;
  };
  const card = leaf(box, top, list.length, "个来源", draw, i);
  return { ...card, current: () => list[card.at()] };
}

// ---- what it looked up on its way

/** Draws searches `steps` (steps.js) into the card one at a time: what for, and what came of it.
 *  `pages(step)`: the pages it found, or nothing where the provider doesn't say; `open` opens
 *  one; `i`: the first one shown. */
export function drawSearches(box, steps, pages, open, i) {
  box.classList.add("sources", "searches");
  const top = el("div", "top");
  const ico = el("span", "ico");
  ico.innerHTML = art("search");
  const said = el("span", "site");
  top.append(ico, said);
  const draw = (i) => {
    const s = steps[i];
    const found = pages(s);
    const none = found && !found.length;
    const came = s.state === "busy" ? "正在搜索…" : found?.length ? `搜到 ${found.length} 个网页` : none ? "没搜到能列出来的网页" : rowWords(s);
    swapWords(said, came);
    const page = el("div", "page");
    const what = (s.what ?? []).join("、");
    page.append(el("b", "", what || "搜索词没给出来"));
    if (found?.length) {
      const hits = el("div", "hits");
      for (const f of found) {
        const hit = el("button", "hit");
        hit.title = f.url;
        const words = el("span", "words");
        words.append(el("span", "", f.title || f.url), el("small", "", [hostOf(f.url), f.date].filter(Boolean).join(" · ")));
        hit.append(tileOf(f.url), words);
        hit.onclick = () => open(f.url);
        hits.append(hit);
      }
      page.append(hits);
    } else if (s.state === "done" && !found) page.append(el("small", "", "服务商自己搜的，没说搜到了哪些网页"));
    return page;
  };
  return leaf(box, top, steps.length, "次搜索", draw, i);
}

// ---- pictures

/** Draws pictures `list` into the card one at a time: what each is (`name`), and the `picture`,
 *  whose `img` is there once it has loaded, `null` when it can't be had, and `here` promises that.
 *  `i`: the first one shown; `big`: as big as there is room for, and `zoom` is for a click to make
 *  it that, or small again. */
export function drawPictures(box, list, { i, big, zoom }) {
  box.classList.add("pictures");
  box.classList.toggle("big", big);
  const top = el("div", "top");
  const said = el("span", "site");
  top.append(said);
  const draw = (i) => {
    const { name, picture } = list[i];
    swapWords(said, name);
    const page = el("button", "page");
    page.title = big ? "缩小" : "看大图";
    page.onclick = zoom;
    const show = (img) => page.replaceChildren(img ?? el("small", "", "这张图已经不在了"));
    if (picture.img !== undefined) show(picture.img);
    else {
      page.classList.add("coming");
      picture.here.then((img) => {
        page.classList.remove("coming");
        show(img);
        if (!page.isConnected) return;
        placePeek();
        moved();
      });
    }
    return page;
  };
  return leaf(box, top, list.length, "张图", draw, i);
}

// ---- what went wrong

/** Draws what went wrong into the card, the latest of `tries` (trouble.js `report`) explained
 *  and the others under it; a click copies them all (`copy`, whether it did). */
export function drawTrouble(box, tries, copy) {
  box.classList.add("trouble");
  const last = tries.at(-1);
  const { title, what, said, code } = tell(last.why);
  const top = el("div", "top");
  top.innerHTML = `<span class="ico">${art("trouble")}</span>`;
  top.append(el("b", "", title));
  if (code) top.append(el("span", "code", code));
  box.append(top);
  if (what) box.append(el("p", "", what));
  if (said) box.append(el("code", "said", said));
  if (tries.length > 1 || last.secs) {
    const all = el("ol", "tries");
    for (const t of tries) {
      const row = el("li");
      row.append(el("span", "", t.n ? `第 ${t.n} 次` : "最后"), el("span", "", tell(t.why).title));
      if (t.secs) row.append(el("small", "", `等了 ${t.secs} 秒`));
      all.append(row);
    }
    box.append(all);
  }
  const hint = el("small", "hint");
  swapWords(hint, "单击复制出错信息");
  box.append(hint);
  box.onclick = () => copied(copy(), hint);
  return { copied: (done) => copied(done, hint) };
}

async function copied(done, hint) {
  if (!(await done)) return;
  hint.classList.add("done");
  swapWords(hint, "已复制 ✓");
  clearTimeout(hint.timer);
  hint.timer = setTimeout(() => {
    hint.classList.remove("done");
    swapWords(hint, "单击复制出错信息");
  }, 1400);
}
