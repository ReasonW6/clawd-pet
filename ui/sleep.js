// The pet's sleep windows (config.sleepWindows: { start, end }, "23:30"): which one a time of
// day is in, which are naps, which overlap. For the pet (pet.js) and the settings page. No
// page state in here.

import { parseHM, inRange } from "./util.js";

/** Up to this long a window is a nap; longer, the night. */
export const NAP_MAX_MINUTES = 180;

/** How long a window is, in minutes: from its start up to its end, past midnight if the end
 *  comes first. */
export const windowMinutes = (w) => (parseHM(w.end) - parseHM(w.start) + 1440) % 1440;

/** What the settings page calls a window: a nap ("午睡") or the night ("夜里"). */
export const windowName = (w) => (windowMinutes(w) <= NAP_MAX_MINUTES ? "午睡" : "夜里");

/** The first of `windows` that minute-of-day `t` is in, with its length in minutes, or null. */
export function windowAt(windows, t) {
  for (const w of windows) {
    const [from, to] = [parseHM(w.start), parseHM(w.end)];
    if (inRange(t, from, to)) return { key: `${w.start}-${w.end}`, start: w.start, minutes: (to - from + 1440) % 1440 };
  }
  return null;
}

/** Whether two windows share a minute; each runs from its start up to its end, past midnight
 *  if the end comes first (inRange in util.js). */
export function overlap(a, b) {
  const minutes = (w) => {
    const [from, to] = [parseHM(w.start), parseHM(w.end)];
    const set = new Set();
    for (let t = from; t !== to; t = (t + 1) % 1440) set.add(t);
    return set;
  };
  const inA = minutes(a);
  return [...minutes(b)].some((t) => inA.has(t));
}
