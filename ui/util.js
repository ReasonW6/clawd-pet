// Small helpers both windows' modules share (the pet's and the settings page's). No page state
// in here.

export const MIN = 60 * 1000;
export const now = () => Date.now();

/** Picks from a list, or from a { key: weight } map by weight. */
export function pick(pool) {
  if (Array.isArray(pool)) return pool[Math.floor(Math.random() * pool.length)];
  const entries = Object.entries(pool);
  let r = Math.random() * entries.reduce((sum, e) => sum + e[1], 0);
  return (entries.find((e) => (r -= e[1]) < 0) || entries[0])[0];
}

/** "07:30" to minutes of the day. */
export const parseHM = (s) => {
  const [h, m] = s.split(":").map(Number);
  return h * 60 + m;
};
export const minutesOf = (d) => d.getHours() * 60 + d.getMinutes();
/** A date's time of day as "07:30". */
export const hhmm = (d) => `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
/** Is minute-of-day `t` inside [from, to), where the range may wrap past midnight? */
export const inRange = (t, from, to) => (from < to ? t >= from && t < to : from > to && (t >= from || t < to));

export const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));

export function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

/** As Claude Code's: the Enter that sends, drawn in lines. On the chat's button and the
 *  settings page's memory box. */
export const SEND_ICON = '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M14.5 2v7.25H1.25M5.75 5.25l-4.5 4 4.5 4"/></svg>';

/** Little icons on a 7×7 pixel grid, like the pet (the settings page draws its own the same
 *  way): done, a warning, words quoted. */
const PIX = {
  tick: ["......X", ".....XX", "X...XX.", "XX.XX..", ".XXX...", "..X....", "......."],
  bang: ["..XXX..", "..XXX..", "..XXX..", "..XXX..", ".......", "..XXX..", "..XXX.."],
  quote: [".......", "XX..XX.", "XX..XX.", "XX..XX.", ".X...X.", "X...X..", "......."],
};

/** One of PIX as an inline SVG in the text's colour (`.pix` in style.css). */
export function pix(name) {
  const rows = PIX[name];
  const rects = rows.flatMap((row, y) => [...row].map((c, x) => (c === "X" ? `<rect x="${x}" y="${y}" width="1" height="1"/>` : "")));
  return `<svg class="pix" viewBox="0 0 ${rows[0].length} ${rows.length}" aria-hidden="true">${rects.join("")}</svg>`;
}
