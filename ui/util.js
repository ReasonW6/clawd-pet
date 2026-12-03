// Small helpers the main window's modules share. No page state in here.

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
/** Is minute-of-day `t` inside [from, to), where the range may wrap past midnight? */
export const inRange = (t, from, to) => (from < to ? t >= from && t < to : from > to && (t >= from || t < to));

export const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));

export function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}
