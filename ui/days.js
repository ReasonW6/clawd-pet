// Days as memory and the recap count them ("YYYY-MM-DD", from 05:00 to 05:00), the weeks and
// months the recap shows them in, and the week the pet's weekly card is about: for the pet
// (pet.js) and the settings page. No page state in here.

import { hhmm } from "./util.js";

const HOUR = 3600 * 1000;

/** A date's day, "YYYY-MM-DD", by the local calendar. */
export const ymd = (d) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;

/** "YYYY-MM-DD" as a date, at its local midnight. */
export function parseDay(day) {
  const [y, m, d] = day.split("-").map(Number);
  return new Date(y, m - 1, d);
}

/** The day `n` days after `day` (before it, for a negative `n`). */
export function addDays(day, n) {
  const d = parseDay(day);
  d.setDate(d.getDate() + n);
  return ymd(d);
}

/** The day of the week, Monday 0 to Sunday 6. */
export const weekday = (day) => (parseDay(day).getDay() + 6) % 7;

/** The day as memory counts it at time `ms`: days start at 05:00, so a night's work belongs
 *  to the day before (memory.rs). */
export const memDayAt = (ms) => ymd(new Date(ms - 5 * HOUR));
/** The day as memory counts it now. */
export const memDay = () => memDayAt(Date.now());

/** "07:30" as minutes after 05:00: the order times of day come in within one such day. */
export function dayMinute(hm) {
  const [h, m] = hm.split(":").map(Number);
  return (h * 60 + m + 1440 - 300) % 1440;
}

/** "2026-12-05" as "2026年12月5日", as every date is written. */
export function longDay(day) {
  const [y, m, d] = day.split("-").map(Number);
  return `${y}年${m}月${d}日`;
}

/** When `ms` was, said on `now`: "今天 14:32", or with its day for an older one. */
export function timeOn(ms, now = new Date()) {
  const d = new Date(ms);
  return d.toDateString() === now.toDateString() ? `今天 ${hhmm(d)}` : `${longDay(ymd(d))} ${hhmm(d)}`;
}

// ---------------------------------------------------------------- the weekly card

/** From this hour on a Sunday, the card is about that week; until then, the week before. */
export const CARD_FROM_HOUR = 19;

/** The Monday of the week the weekly card is due for at `date`, on memory's day `day`: the
 *  week before, but on Sunday evening (or its small hours, which still count as Sunday) the
 *  week that is ending. */
export function cardWeek(day, date) {
  const wd = weekday(day);
  const monday = addDays(day, -wd);
  const sundayNight = wd === 6 && (date.getHours() >= CARD_FROM_HOUR || date.getHours() < 5);
  return sundayNight ? monday : addDays(monday, -7);
}

/** The week from Monday `week` as dates are written everywhere: "2026年12月7日–13日",
 *  "…–1月4日" into another month (the next year's too, which would not fit on one line of
 *  the card with its year). */
export function weekRange(week) {
  const [a, b] = [week, addDays(week, 6)].map((x) => x.split("-").map(Number));
  return `${a[0]}年${a[1]}月${a[2]}日–${a[1] !== b[1] ? `${b[1]}月` : ""}${b[2]}日`;
}

/** What the weekly card says of the week from Monday `week`, with the recap's `days` (by
 *  day: `done`, tasks done by hour; `last`, when work last stopped) and memory's `today`:
 *  null with nothing done that week. */
export function weekCard(days, week, today) {
  const week7 = [...Array(7)].map((_, i) => days[addDays(week, i)] || null);
  const sum = (a) => a.reduce((x, y) => x + y, 0);
  const tasks = week7.map((x) => (x ? sum(x.done) : 0));
  const total = sum(tasks);
  if (!total) return null;
  const last = week7.map((x) => x?.last).filter(Boolean).sort((a, b) => dayMinute(b) - dayMinute(a))[0] || "";
  const when = addDays(week, 6) === today ? "这周" : "上周";
  // Past midnight it was a long one; it says so, gently.
  const sub = last ? `最晚忙到 ${last.replace(/^0/, "")}${dayMinute(last) >= 19 * 60 ? "，辛苦啦" : "～"}` : "";
  return { when, range: weekRange(week), total, sub, tasks, seen: week7.map(Boolean) };
}

// ---------------------------------------------------------------- the recap's periods

/** The first day of the period `view` ("day", "week" or "month") that `day` is in. */
export function periodStart(view, day) {
  if (view === "week") return addDays(day, -weekday(day));
  if (view === "month") return `${day.slice(0, 8)}01`;
  return day;
}

/** The days of the period `view` that starts on `start`. */
export function periodDays(view, start) {
  if (view === "day") return [start];
  const n = view === "week" ? 7 : new Date(parseDay(start).getFullYear(), parseDay(start).getMonth() + 1, 0).getDate();
  return [...Array(n)].map((_, i) => addDays(start, i));
}

/** The start of the period `by` periods after the one that starts on `start`. */
export function shiftPeriod(view, start, by) {
  if (view === "day") return addDays(start, by);
  if (view === "week") return addDays(start, 7 * by);
  const d = parseDay(start);
  return ymd(new Date(d.getFullYear(), d.getMonth() + by, 1));
}

/** `secs` as [number, unit], the number possibly with a unit of its own inside: "3 小时 5 分". */
export function durationText(secs) {
  const m = Math.round(secs / 60);
  if (m < 60) return [m, "分钟"];
  // Past ten hours the minutes no longer matter, and would not fit; past a hundred, nor do the
  // tenths of one.
  if (m >= 6000) return [Math.round(m / 60), "小时"];
  if (m >= 600) return [Math.round(m / 6) / 10, "小时"];
  const h = Math.floor(m / 60);
  return m % 60 ? [`${h}<small>小时</small>${m % 60}`, "分"] : [h, "小时"];
}
