// The heat map in the settings page's recap (settings-recap.js): half a year of days, a column for each
// week from Monday down to Sunday, this week last. Which day goes where, where the months start,
// the line round the days on show, and from how much on a day takes the next shade. No page state
// in here.

/** Half a year, about as long as the recap keeps its days (recap.rs). */
export const WEEKS = 26;

// Days go by their number since 1970, a Thursday.
const DAY = 864e5;
const numberOf = (day) => Date.parse(`${day}T00:00:00Z`) / DAY;
const nameOf = (n) => new Date(n * DAY).toISOString().slice(0, 10);
const weekday = (n) => (n + 3) % 7;

/** The Monday the first column starts on, with `today` in the last. */
const startOf = (today) => numberOf(today) - weekday(numberOf(today)) - 7 * (WEEKS - 1);

/** Every day on the map up to `today`, "YYYY-MM-DD", with its column and row. */
export function cellsTo(today) {
  const start = startOf(today);
  return [...Array(numberOf(today) - start + 1)].map((_, i) => ({ day: nameOf(start + i), col: Math.floor(i / 7), row: i % 7 }));
}

/** The names over the columns: `month`, 1 to 12, over the one its first day (`first`) is in. The
 *  month the map starts in has its name over the first column, where the next one's leaves room. */
export function monthsTo(today) {
  const months = [];
  for (const { day, col } of cellsTo(today)) {
    const first = `${day.slice(0, 8)}01`;
    if (months.at(-1)?.first !== first) months.push({ first, month: Number(day.slice(5, 7)), col });
  }
  return months[1]?.col < 2 ? months.slice(1) : months;
}

/** The line round the days `from` to `to` (a day, a week from Monday on, a month), as corners
 *  `[column, row]` counted in cells; null with none of them on the map. */
export function outlineOf(from, to, today) {
  const start = startOf(today);
  const [a, b] = [Math.max(numberOf(from) - start, 0), Math.min(numberOf(to) - start, 7 * WEEKS - 1)];
  if (a > b) return null;
  const [left, top, right, bottom] = [Math.floor(a / 7), a % 7, Math.floor(b / 7), b % 7];
  // prettier-ignore
  if (left === right) return [[left, top], [left + 1, top], [left + 1, bottom + 1], [left, bottom + 1]];
  // The first column may start, and the last one end, on the way down: a step in the line at each.
  const corners = [[left, top], [left + 1, top], [left + 1, 0], [right + 1, 0], [right + 1, bottom + 1], [right, bottom + 1], [right, 7], [left, 7]];
  return corners.filter(([x, y], i) => {
    const [[px, py], [nx, ny]] = [corners.at(i - 1), corners[(i + 1) % corners.length]];
    return !(px === x && py === y) && !(px === x && nx === x) && !(py === y && ny === y);
  });
}

/** Numbers of minutes and of tokens that are easy to read. */
export const MINUTES = [5, 10, 15, 20, 30, 45, 60, 90, 120, 180, 240, 300, 360, 480, 600, 720, 900, 1080, 1260];
export const TOKENS = [...Array(13)].flatMap((_, i) => [1, 2, 3, 5].map((n) => n * 10 ** i));

/** From how much on a day takes the next shade: three of the numbers in `round`, so that over all
 *  there is, whichever days are on show, each shade has about as many of the days with anything
 *  in them. Days can be told apart by them, then, whether someone does a lot or a little. */
export function stepsOf(amounts, round) {
  const all = amounts.filter((n) => n > 0).sort((a, b) => a - b);
  let last = -1;
  return [0.25, 0.5, 0.75].map((share, i) => {
    const n = all.length ? all[Math.floor(share * (all.length - 1))] : 0;
    // The nearest one, by how many times it is as much; more than the one before it, and with
    // some left for those after.
    const far = (at) => Math.abs(Math.log(round[at] / n));
    let best = last + 1;
    if (n) for (let at = best; at < round.length - 2 + i; at++) if (far(at) < far(best)) best = at;
    last = best;
    return round[best];
  });
}

/** The shade of a day with `n`, 0 for none, up to 4. */
export const shadeOf = (n, steps) => (n ? 1 + steps.filter((s) => n >= s).length : 0);

/** A step in minutes, as the legend has it: "45 分钟", "1.5 小时". */
export const minutesText = (m) => (m < 60 ? `${m} 分钟` : `${m / 60} 小时`);
