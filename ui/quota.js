// The Claude plan's 5-hour and weekly windows (quota.rs), worked out from the numbers
// the backend sent: which number counts now, how the times read, and when to say
// something. No page state in here; pet.js draws the bars and the card from it, and
// tests/quota.test.mjs runs it.

import { MIN } from "./util.js";

/** Numbers this old may be off and look it; this much older still, the bars go away. */
export const QUOTA_STALE_MS = 40 * MIN;
export const QUOTA_HIDE_MS = 24 * 60 * MIN;
/** Percentages it reacts to, once each per window. */
export const QUOTA_LEVELS = [80, 95];
/** From how much on a bar is yellow, and red; blue until then, as in Claude itself. */
const COLOURS = [75, 90];
export const QUOTA_NAMES = { five: "5 小时", week: "本周" };

/**
 * One window from both sources as of `t`: { pct, at, resets, rough, over, reset, src }, or null.
 * The fresher number wins. When it starts over (`resets`) only the terminal knows; without
 * that, it is what quota.rs made of the desktop app's numbers, if anything (`rough`). Either
 * holds only until it comes.
 * @param quota { desktop, cli } as quota.rs sends it
 * @param key "five" | "week"
 */
export function quotaWindow(quota, key, t) {
  const d = quota.desktop?.[key] != null ? { pct: quota.desktop[key], at: quota.desktop.t, src: "desktop" } : null;
  const w = quota.cli?.[key];
  const c = w ? { pct: w.pct, at: quota.cli.t, resets: w.resets ? w.resets * 1000 : null, src: "cli" } : null;
  const v = [d, c].filter(Boolean).sort((a, b) => b.at - a.at)[0];
  if (!v) return null;
  const guess = quota.desktop?.[`${key}_resets`] ?? null;
  // A reset the terminal told of has come since these numbers: the window started over.
  if (c?.resets && c.resets <= t && v.at < c.resets) return { pct: 0, at: c.resets, resets: null, rough: false, over: false, reset: true, src: v.src };
  const known = c?.resets > t;
  const rough = !known && guess > t;
  // Past when quota.rs made out it would start over, with nothing newer: it most likely has, but
  // that is only a guess, so the old number stays, as no longer counting (`over`).
  const over = !known && guess !== null && guess <= t && v.at < guess;
  return { pct: v.pct, at: v.at, resets: known ? c.resets : rough ? guess : null, rough: rough || over, over, reset: false, src: v.src };
}

export const quotaStale = (w, t) => t - w.at > QUOTA_STALE_MS;

/** How its bar looks (style.css), by the number the card says: "" blue, "hot" yellow, "full"
 *  red, or grey with no number that still counts, out of date or from before it most likely
 *  started over. */
export function quotaLook(w, t) {
  if (!w || w.over || quotaStale(w, t)) return "stale";
  return ["", "hot", "full"][COLOURS.filter((from) => Math.round(w.pct) >= from).length];
}

const pad2 = (n) => String(n).padStart(2, "0");
export const hm = (ms) => `${pad2(new Date(ms).getHours())}:${pad2(new Date(ms).getMinutes())}`;
const sameDay = (a, b) => new Date(a).toDateString() === new Date(b).toDateString();
/** "21:30" later today, "明天 01:30" within a day but past midnight, "周四 18:00" further off. */
export const whenShort = (ms, t) =>
  ms - t < 24 * 60 * MIN ? (sameDay(ms, t) ? hm(ms) : `明天 ${hm(ms)}`) : `周${"日一二三四五六"[new Date(ms).getDay()]} ${hm(ms)}`;

export function untilText(ms, t) {
  const m = Math.max(1, Math.round((ms - t) / MIN));
  if (m < 60) return `${m} 分钟后重置`;
  if (m < 24 * 60) return `${Math.floor(m / 60)} 小时 ${m % 60} 分后重置 · ${whenShort(ms, t)}`;
  return `${whenShort(ms, t)} 重置 · 还有 ${Math.floor(m / (24 * 60))} 天`;
}

/** The line under a window in the card: when it starts over. */
export function resetText(w, t) {
  if (!w) return "还没有数据";
  if (w.reset) return "已重置";
  if (w.over) return "约已重置";
  if (!w.resets) return "重置时间暂时估不准";
  return `${w.rough ? "约 " : ""}${untilText(w.resets, t)}`;
}

export function agoText(ms, t) {
  const m = Math.round((t - ms) / MIN);
  if (m < 1) return "刚刚";
  if (m < 60) return `${m} 分钟前`;
  if (m < 24 * 60) return `${Math.floor(m / 60)} 小时前`;
  return `${Math.floor(m / (24 * 60))} 天前`;
}

/**
 * What to warn about, once per level per window; of two at once, the more urgent one.
 * Quiet, nothing new is warned about (or marked as warned): that waits for the quiet to
 * end. A window well down again is to be warned about afresh.
 * @param warned { five, week }: the level each was last warned at
 * @returns { warned, changed, worst: { key, w, level } | null, text }
 */
export function quotaWarning(wins, warned, quiet, t) {
  warned = { ...warned };
  let changed = false;
  let worst = null;
  for (const [key, w] of Object.entries(wins)) {
    if (!w || w.reset || w.over || quotaStale(w, t)) continue;
    const level = QUOTA_LEVELS.filter((l) => w.pct >= l).length;
    const was = warned[key] || 0;
    if (w.pct < 50 && was) {
      warned[key] = 0;
      changed = true;
    } else if (level > was && !quiet) {
      warned[key] = level;
      changed = true;
      if (!worst || level > worst.level) worst = { key, w, level };
    }
  }
  let text = null;
  if (worst) {
    const { key, w, level } = worst;
    const pct = Math.round(w.pct);
    // The reset time on a line of its own, so that it doesn't break in two.
    const when = w.resets ? `\n${w.rough ? "约 " : ""}${whenShort(w.resets, t)} 重置` : "";
    text = level > 1 ? `${QUOTA_NAMES[key]}额度快见底了，用掉 ${pct}%${when}` : `${QUOTA_NAMES[key]}额度用掉 ${pct}% 了${when}`;
  }
  return { warned, changed, worst, text };
}
