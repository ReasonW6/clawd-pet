// The tokens Claude Code used, for the heat map of them in the settings page's recap
// (settings-recap.js): the backend counts them by quarters of an hour (tokens.rs), here they go into
// the user's own days and into words. No page state in here.

/** A day starts at this hour, as everywhere in the recap. */
const DAY_START = 5;

const pad = (n) => String(n).padStart(2, "0");

/**
 * `slots`, `[quarter of an hour since 1970, new, written, read, back]` each, as days: "YYYY-MM-DD"
 * to `{ sent, written, read, back, all }`, for those anything was used in. `first`: the first of
 * them, null for none; before it nothing is known.
 */
export function daysOf(slots) {
  const days = new Map();
  for (const [quarter, sent, written, read, back] of slots) {
    const t = new Date(quarter * 900e3);
    if (t.getHours() < DAY_START) t.setDate(t.getDate() - 1);
    const day = `${t.getFullYear()}-${pad(t.getMonth() + 1)}-${pad(t.getDate())}`;
    days.set(day, sumOf([days.get(day), { sent, written, read, back, all: sent + written + read + back }]));
  }
  return { days, first: [...days.keys()].sort()[0] ?? null };
}

/** All of `days` together, those with nothing in them left out. */
export function sumOf(days) {
  const sum = { sent: 0, written: 0, read: 0, back: 0, all: 0 };
  for (const d of days) if (d) for (const k in sum) sum[k] += d[k];
  return sum;
}

/** "850", "3.2 万", "640 万", "1.2 亿". */
export function countText(n) {
  const [unit, word] = n >= 99_995_000 ? [1e8, " 亿"] : n >= 1e4 ? [1e4, " 万"] : [1, ""];
  const v = n / unit;
  return `${unit > 1 && v < 10 ? Math.round(v * 10) / 10 : Math.round(v)}${word}`;
}
