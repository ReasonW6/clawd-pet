// The tokens Claude Code used, for the heat map of them in the settings page's recap
// (settings.js): the backend counts them by quarters of an hour (tokens.rs), here they go into
// the user's own days and hours, shades and words. No page state in here.

/** A day starts at this hour, as everywhere in the recap. */
const DAY_START = 5;

const pad = (n) => String(n).padStart(2, "0");

/**
 * `slots`, `[quarter of an hour since 1970, new, written, read, back]` each, as days:
 * "YYYY-MM-DD" to its hours, by the clock, each `{ sent, written, read, back, all }` where
 * anything was used. `first`: the first day and hour there is anything of, null for none;
 * before it nothing is known.
 */
export function daysOf(slots) {
  const days = new Map();
  let first = null;
  for (const [quarter, sent, written, read, back] of slots) {
    const t = new Date(quarter * 900e3);
    const hour = t.getHours();
    if (hour < DAY_START) t.setDate(t.getDate() - 1);
    const day = `${t.getFullYear()}-${pad(t.getMonth() + 1)}-${pad(t.getDate())}`;
    if (!days.has(day)) days.set(day, Array(24).fill(null));
    const at = (days.get(day)[hour] ??= { sent: 0, written: 0, read: 0, back: 0, all: 0 });
    at.sent += sent;
    at.written += written;
    at.read += read;
    at.back += back;
    at.all += sent + written + read + back;
    if (!first || quarter < first.quarter) first = { quarter, day, hour };
  }
  return { days, first };
}

/** All of `hours` together, those with nothing in them (null) left out. */
export function sumOf(hours) {
  const sum = { sent: 0, written: 0, read: 0, back: 0, all: 0 };
  for (const h of hours) if (h) for (const k in sum) sum[k] += h[k];
  return sum;
}

/** Numbers easy to read: 1, 2, 3, 5 and so on. */
const ROUND = [1, 2, 3, 5];
const round = (i) => ROUND[((i % 4) + 4) % 4] * 10 ** Math.floor(i / 4);

/** From how many tokens in an hour on a cell takes the next shade, three round numbers: so that
 *  over all there is (`days`), whichever days are on show, each shade has about as many of the
 *  hours. Days can be told apart by them, then, whether someone uses a lot or a little. */
export function stepsOf(days) {
  const all = [...days.values()].flat().flatMap((h) => (h ? [h.all] : [])).sort((a, b) => a - b);
  if (!all.length) return [1e6, 3e6, 1e7];
  let last = -Infinity;
  return [0.25, 0.5, 0.75].map((share) => {
    const n = Math.max(1, all[Math.floor(share * (all.length - 1))]);
    // The nearest round one, by how many times it is as much; more than the one before it.
    const near = Math.floor(Math.log10(n)) * 4;
    let best = near;
    for (let i = near; i <= near + 4; i++) if (Math.abs(Math.log(round(i) / n)) < Math.abs(Math.log(round(best) / n))) best = i;
    last = Math.max(best, last + 1);
    return round(last);
  });
}

/** The shade of an hour with `n` tokens, 0 for none, up to 4. */
export const shadeOf = (n, steps) => (n ? 1 + steps.filter((s) => n >= s).length : 0);

/** "850", "3.2 万", "640 万", "1.2 亿". */
export function countText(n) {
  const [unit, word] = n >= 99_995_000 ? [1e8, " 亿"] : n >= 1e4 ? [1e4, " 万"] : [1, ""];
  const v = n / unit;
  return `${unit > 1 && v < 10 ? Math.round(v * 10) / 10 : Math.round(v)}${word}`;
}

/** What each of the four shades stands for, in the unit of them all. */
export function stepTexts(steps) {
  const [unit, word] = steps[0] >= 1e8 ? [1e8, "亿"] : steps[0] >= 1e4 ? [1e4, "万"] : [1, "个"];
  const [a, b, c] = steps.map((s) => s / unit);
  return { texts: [`<${a}`, `${a}–${b}`, `${b}–${c}`, `${c}+`], unit: word };
}
