// The settings page's recap tab (settings.html `tab-recap`), started by settings.js: what got
// done with Claude (recap.rs), a day, a week (Monday to Sunday) or a month at a time, under a
// heat map of half a year of days, on which those on show are marked (heat.js). Days start at
// 05:00. A day missing is no data (the pet wasn't running), shown apart from a zero.

import { el } from "./util.js";
import { $, icon } from "./settings-kit.js";
import { addDays, parseDay, weekday, memDay, dayMinute, longDay, periodStart, periodDays, shiftPeriod, durationText } from "./days.js";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

/** settings-nav.js `showTab`, to open the tab with. */
let showTab = () => {};

/** The hours of a day in the order they come: 05 … 23, 00 … 04. */
const RECAP_HOURS = [...Array(24)].map((_, i) => (i + 5) % 24);
const WEEKDAYS = "一二三四五六日";
let recap = { days: {} };
let recapView = "week";
/** What the heat map is of: time at work ("busy"), or the tokens used ("tokens"). */
let recapBy = "busy";
/** tokens.js and heat.js, once the page has them. */
let tokenKit = null;
let heatKit = null;
/** The tokens used by day, as tokens.js has them; null until they have been counted. */
let tokens = null;
/** The days on the heat map, up to `today`: { today, cells: [{ day, el }] }, and the one the
 *  cursor is on. */
let heat = null;
let heatDay = null;
/** The first day of the period shown, "YYYY-MM-DD". */
let recapStart = null;

async function showRecap() {
  [tokenKit, heatKit] = await Promise.all([import("./tokens.js"), import("./heat.js")]);
  recap = await invoke("recap_get");
  // Without the hooks there is nothing to count.
  $("recap-nohooks").hidden = (await invoke("hooks_state")) !== "missing";
  if (recap.open != null) openRecapWeek(recap.open);
  drawRecap();
  if (recapBy === "tokens") countTokens();
}

/** Has the backend count the tokens used up to now, which takes a while the first time, and
 *  shows them. */
async function countTokens() {
  try {
    tokens = tokenKit.daysOf((await invoke("tokens_get")).slots);
  } catch (e) {
    if (!tokens && recapBy === "tokens") {
      $("heat-map").classList.remove("counting");
      [$("heat-total").textContent, $("heat-since").textContent] = ["没能数出来", String(e)];
      $("heat-since").classList.add("bad");
    }
    return;
  }
  if (recapBy === "tokens") drawRecap();
}

/** `week`: its Monday, or "" for this week (the menu's "回顾…"). */
function openRecapWeek(week) {
  setPeriod("week", week || memDay());
  showTab("recap");
}

/** The day, week or month (`view`) that `day` is in. */
function setPeriod(view, day) {
  recapView = view;
  recapStart = periodStart(view, day);
  document.querySelector(`input[name=recap-view][value="${view}"]`).checked = true;
}

function drawRecap() {
  if (!heatKit) return;
  const today = memDay();
  recapStart ??= periodStart(recapView, today);
  const days = periodDays(recapView, recapStart);
  const data = days.map((d) => recap.days[d] || null);
  const end = days.at(-1);
  const known = [Object.keys(recap.days).sort()[0], recapBy === "tokens" && tokens?.first];
  const earliest = known.filter(Boolean).sort()[0] || today;
  $("recap-prev").disabled = recapStart <= earliest;
  $("recap-next").disabled = end >= today;
  $("recap-range").textContent = rangeText(days, today);
  drawHeat(days, today);
  drawStats(days, data);
  drawProjects(data);
}

function rangeText(days, today) {
  const [a, b] = [parseDay(days[0]), parseDay(days.at(-1))];
  if (recapView === "day") {
    const name = days[0] === today ? "今天" : days[0] === addDays(today, -1) ? "昨天" : `周${WEEKDAYS[weekday(days[0])]}`;
    return `${longDay(days[0])} · ${name}`;
  }
  if (recapView === "week") {
    const name = days[0] === periodStart("week", today) ? "本周" : days[0] === periodStart("week", addDays(today, -7)) ? "上周" : "";
    // What the end has that the start doesn't say: "2026年12月7日–13日", "–1月4日" in another month.
    const end =
      a.getFullYear() !== b.getFullYear() ? longDay(days.at(-1)) : a.getMonth() !== b.getMonth() ? `${b.getMonth() + 1}月${b.getDate()}日` : `${b.getDate()}日`;
    const span = `${longDay(days[0])}–${end}`;
    return name ? `${span} · ${name}` : span;
  }
  return `${a.getFullYear()}年${a.getMonth() + 1}月`;
}

const sum = (list) => list.reduce((a, b) => a + b, 0);

function drawStats(days, data) {
  const box = $("recap-stats");
  box.innerHTML = "";
  const seen = data.filter(Boolean);
  const tasks = sum(seen.map((d) => sum(d.done)));
  const busy = sum(seen.map((d) => sum(d.busy)));
  // The latest finish, and on which day when there is more than one.
  let last = null;
  data.forEach((d, i) => {
    if (d?.last && (!last || dayMinute(d.last) > dayMinute(last.at))) last = { at: d.last, day: days[i] };
  });
  // Finished between 23:00 and 05:00.
  const late = sum(seen.map((d) => d.done[23] + d.done[0] + d.done[1] + d.done[2] + d.done[3] + d.done[4]));
  const hours = RECAP_HOURS.map((h) => sum(seen.map((d) => d.busy[h])));
  const peak = Math.max(...hours);
  const peakHour = RECAP_HOURS[hours.indexOf(peak)];
  const none = !seen.length;
  const tiles = [
    ["done", "搞定的任务", tasks, "个"],
    ["busy", "一起忙了", ...durationText(busy)],
    ["last", "最晚收工", last ? last.at.replace(/^0/, "") : "", last && recapView !== "day" ? `周${WEEKDAYS[weekday(last.day)]}` : ""],
    ["late", "深夜收工", late, "次"],
    ["sessions", "会话", sum(seen.map((d) => d.sessions)), "个"],
    ["approvals", "批过的权限", sum(seen.map((d) => d.approvals)), "次"],
    ["errors", "出错", sum(seen.map((d) => d.errors)), "次"],
    ["peak", "最忙的钟点", peak ? `${peakHour}–${(peakHour + 1) % 24}` : "", peak ? "点" : ""],
  ];
  for (const [name, title, value, unit] of tiles) {
    const tile = el("div", "stat");
    tile.innerHTML = `<span class="name">${icon(name)}${title}</span><span class="value"></span>`;
    const v = tile.querySelector(".value");
    // No data is a dash; nothing done is a zero.
    if (none || value === "") {
      v.textContent = "—";
      v.classList.add("empty");
    } else {
      v.innerHTML = `${value}<small>${unit}</small>`;
    }
    box.append(tile);
  }
  const counted = recapBy === "tokens" && tokens;
  $("recap-tokens-note").hidden = !counted;
  if (counted) box.append(tokenTile(tokenKit.sumOf(days.map((day) => tokens.days.get(day)))));
}

/** Under the others, as wide as all of them: the tokens used, and what they were. */
function tokenTile(t) {
  const tile = el("div", "stat all");
  tile.innerHTML = `<span class="name">${icon("tokens")}Token</span>`;
  const value = el("span", "value", tokenKit.countText(t.all));
  const parts = el("span", "parts");
  parts.append(...tokenParts(t).map(([name, n]) => partOf(name, n)));
  tile.append(value, parts);
  return tile;
}

/** What `t` tokens were, each with how many. */
const tokenParts = (t) => [["输出", t.back], ["新输入", t.sent], ["写缓存", t.written], ["读缓存", t.read]];

function partOf(name, n) {
  const part = el("span", "", `${name} `);
  part.append(el("b", "", tokenKit.countText(n)));
  return part;
}

/** "12月3日", for a day of this half year. */
const shortDay = (day) => longDay(day).split("年")[1];

/** What the heat map is of: each day's `amount` (null with nothing known of it), from how much on
 *  it takes the next shade, what is said of them all, and of one of them with the cursor on it. */
function heatOf(cells) {
  const { MINUTES, TOKENS, stepsOf, minutesText } = heatKit;
  if (recapBy === "tokens") {
    const on = (day) => tokens?.days.get(day);
    const all = tokenKit.sumOf(cells.map(({ day }) => on(day))).all;
    return {
      amount: (day) => (!tokens?.first || day < tokens.first ? null : (on(day)?.all ?? 0)),
      steps: stepsOf([...(tokens?.days.values() ?? [])].map((t) => t.all), TOKENS),
      stepText: tokenKit.countText,
      unknown: "没有记录",
      zero: "没用",
      total: tokens ? `${tokenKit.countText(all)} token` : "正在数…",
      since: tokens ? (first, n) => `${first}以来，有 ${n} 天用过` : () => "在翻 Claude Code 的对话记录，第一次要等几秒",
      tell: (day) => [`${tokenKit.countText(on(day).all)} Token`, ...tokenParts(on(day)).map(([name, n]) => partOf(name, n))],
    };
  }
  const minutes = (day) => Math.round(sum(recap.days[day].busy) / 60);
  return {
    amount: (day) => (recap.days[day] ? minutes(day) : null),
    steps: stepsOf(Object.keys(recap.days).map(minutes), MINUTES),
    stepText: minutesText,
    unknown: "没开着",
    zero: "没在忙",
    total: plain(durationText(sum(cells.map(({ day }) => (recap.days[day] ? sum(recap.days[day].busy) : 0))))),
    since: (first, n) => `${first}以来，有 ${n} 天在忙`,
    tell: (day) => {
      const { done, last } = recap.days[day];
      const n = sum(done);
      return [plain(durationText(sum(recap.days[day].busy))), ...(n ? [el("span", "", `搞定 ${n} 个任务`)] : []), ...(last ? [el("span", "", `${last.replace(/^0/, "")} 收工`)] : [])];
    },
  };
}

/** What `durationText` gives, as words alone: "3 小时 5 分". */
const plain = ([n, unit]) => `${String(n).replace(/<.?small>/g, " ")} ${unit}`;

/** Half a year of days, a shade each, with a line round `days`, those on show. */
function drawHeat(days, today) {
  if (heat?.today !== today) buildHeat(today);
  const of = heatOf(heat.cells);
  const amounts = heat.cells.map(({ day }) => of.amount(day));
  heat.cells.forEach(({ day, el: cell }, i) => {
    cell.className = `cell ${amounts[i] === null ? "none" : `l${heatKit.shadeOf(amounts[i], of.steps)}`}`;
    cell.ariaLabel = `${shortDay(day)} 周${WEEKDAYS[weekday(day)]}，${dayWords(of, day, amounts[i])}`;
  });
  const path = heatKit.outlineOf(days[0], days.at(-1), today);
  heat.line.style.opacity = path ? 1 : 0;
  if (path) {
    const d = `M${path.map((at) => at.join(" ")).join("L")}Z`;
    heat.line.setAttribute("d", d);
    // As a style too, for it to slide from one week to the next.
    heat.line.style.d = `path("${d}")`;
  }
  const known = heat.cells[amounts.findIndex((n) => n !== null)]?.day;
  const counting = recapBy === "tokens" && !tokens;
  $("heat-map").classList.toggle("counting", counting);
  $("heat-total").textContent = of.total;
  $("heat-since").classList.remove("bad");
  $("heat-since").textContent = known || counting ? of.since(known && shortDay(known), amounts.filter(Boolean).length) : "还没有记录";
  drawLegend(of, amounts);
  if (heatDay) showDayTip();
}

/** The map for `today`, its days still without their shades: those only change after that, so that
 *  they fade from one to the other. */
function buildHeat(today) {
  const box = $("heat-map");
  box.replaceChildren();
  box.role = "group";
  box.ariaLabel = "半年里的每一天：方向键换一天，回车看那天";
  for (const { first, month, col } of heatKit.monthsTo(today)) {
    // Two columns' room, but none past the last one: a column more would push the cells along.
    const last = col === heatKit.WEEKS - 1;
    const name = el("button", last ? "month last" : "month", `${month}月`);
    name.style.gridColumn = `${col + 2} / span ${last ? 1 : 2}`;
    name.onclick = () => {
      setPeriod("month", first);
      drawRecap();
    };
    box.append(name);
  }
  for (const row of [0, 2, 4, 6]) {
    const name = el("span", "weekday", WEEKDAYS[row]);
    name.style.gridRow = row + 2;
    box.append(name);
  }
  // Each day a button with what it was as its name (drawHeat); one of them at a time is reached
  // with Tab, the others from it with the arrow keys.
  const cells = heatKit.cellsTo(today).map(({ day, col, row }) => {
    const cell = el("i");
    cell.dataset.day = day;
    cell.role = "button";
    cell.tabIndex = day === today ? 0 : -1;
    cell.style.gridArea = `${row + 2} / ${col + 2}`;
    return { day, el: cell };
  });
  box.append(...cells.map((c) => c.el));
  box.insertAdjacentHTML("beforeend", `<svg viewBox="0 0 ${heatKit.WEEKS} 7" preserveAspectRatio="none" aria-hidden="true"><path /></svg>`);
  heat = { today, cells, line: box.querySelector("path") };
}

/** Under the map: what its shades stand for, from how much on each starts where two of them meet,
 *  and the days without one, if there are any. */
function drawLegend(of, amounts) {
  const item = (cls, text) => {
    const box = el("span");
    box.append(el("i", `cell ${cls}`), text);
    return box;
  };
  const items = [];
  if (amounts.includes(null)) items.push(item("none", of.unknown));
  if (amounts.includes(0)) items.push(item("l0", of.zero));
  const ramp = el("span", "ramp");
  ramp.append(...[1, 2, 3, 4].map((n) => el("i", `cell l${n}`)), ...of.steps.map((n) => el("small", "", of.stepText(n))));
  $("heat-legend").replaceChildren(...items, ramp);
  // With no shades on the map, there is nothing to tell of them; the room for it stays.
  $("heat-legend").classList.toggle("hush", !amounts.some(Boolean));
}

/** What `day`, with `amount`, was: first what the map's shade is of, then the rest. */
const dayParts = (of, day, amount) => (amount ? of.tell(day) : [amount === null ? of.unknown : of.zero]);

/** The same as words, for a screen reader: "2 小时 5 分，搞定 3 个任务". */
const dayWords = (of, day, amount) => dayParts(of, day, amount).map((part) => (typeof part === "string" ? part : part.textContent)).join("，");

/** What the day under the cursor, or with the focus on it, was: over it, or under it when there
 *  is no room above. */
function showDayTip() {
  const tip = $("heat-tip");
  const cell = heat.cells.find(({ day }) => day === heatDay);
  tip.hidden = !cell || !cell.el.offsetWidth;
  if (tip.hidden) return;
  const of = heatOf(heat.cells);
  const [said, ...more] = dayParts(of, heatDay, of.amount(heatDay));
  const parts = el("div", "parts");
  parts.append(...more);
  tip.replaceChildren(el("small", "", `${shortDay(heatDay)} 周${WEEKDAYS[weekday(heatDay)]}`), el("b", "", said), ...(more.length ? [parts] : []));
  const at = cell.el.getBoundingClientRect();
  const mid = at.left + at.width / 2;
  const left = Math.max(8, Math.min(mid - tip.offsetWidth / 2, innerWidth - 8 - tip.offsetWidth));
  // Not over the title bar either: the page scrolls under it.
  const above = at.top - tip.offsetHeight - 7;
  const under = above < document.querySelector("main").getBoundingClientRect().top + 4 && at.bottom + 7 + tip.offsetHeight <= innerHeight - 8;
  tip.classList.toggle("under", under);
  tip.style.left = `${left}px`;
  tip.style.top = `${under ? at.bottom + 7 : above}px`;
  tip.style.setProperty("--at", `${mid - left}px`);
}

function drawProjects(data) {
  const box = $("recap-projects");
  box.innerHTML = "";
  const totals = new Map();
  for (const d of data) for (const [name, [n, m]] of Object.entries(d?.projects || {})) {
    const t = totals.get(name) || [0, 0];
    totals.set(name, [t[0] + n, t[1] + m]);
  }
  const top = [...totals].sort((a, b) => b[1][0] - a[1][0] || b[1][1] - a[1][1]).slice(0, 6);
  if (!top.length) {
    const empty = el("div", "recap-empty");
    const seen = data.some(Boolean);
    // Sessions started without a folder count as tasks, under no project.
    const tasks = data.some((d) => d?.done.some(Boolean));
    empty.innerHTML = `<img src="assets/clawd/${seen ? "read_doze" : "life_bed_sleep"}.gif" alt="" /><span></span>`;
    empty.querySelector("span").textContent = tasks
      ? "这段时间的任务都在临时会话里，没有项目文件夹"
      : seen
        ? "这段时间还没一起完成任务，歇着也挺好～"
        : "这段时间我没开着，没有记录";
    box.append(empty);
    return;
  }
  const most = top[0][1][0];
  for (const [name, [n, m]] of top) {
    const row = el("div", "row project");
    const label = el("span", "text");
    label.append(el("b", "", name));
    const bar = el("span", "track");
    const fill = el("i");
    fill.style.width = `${Math.max(4, (n / most) * 100)}%`;
    bar.append(fill);
    const [v, unit] = m ? durationText(m * 60) : ["不到 1 ", "分钟"];
    const count = el("span", "count");
    count.innerHTML = `${n} 个<small> · ${v}${unit}</small>`;
    row.append(label, bar, count);
    row.title = name;
    box.append(row);
  }
}

/** Builds the tab; `open` is settings-nav.js `showTab`. */
export function initRecap(open) {
  showTab = open;
  for (const radio of document.querySelectorAll("input[name=recap-view]")) {
    radio.onchange = () => {
      // To the period around today if the one shown has it, else around its first day.
      const today = memDay();
      const days = periodDays(recapView, recapStart || today);
      setPeriod(radio.value, days.includes(today) ? today : days[0]);
      drawRecap();
    };
  }
  for (const radio of document.querySelectorAll("input[name=recap-by]")) {
    radio.onchange = () => {
      recapBy = radio.value;
      drawRecap();
      if (recapBy === "tokens") countTokens();
    };
  }
  $("recap-prev").onclick = () => {
    recapStart = shiftPeriod(recapView, recapStart, -1);
    drawRecap();
  };
  $("recap-next").onclick = () => {
    recapStart = shiftPeriod(recapView, recapStart, 1);
    drawRecap();
  };
  // On the map, a click on a day shows that day.
  const map = $("heat-map");
  map.onclick = (e) => {
    const { day } = e.target.dataset;
    if (!day) return;
    setPeriod("day", day);
    drawRecap();
  };
  const tipOf = (day) => {
    heatDay = day;
    if (day) showDayTip();
    else $("heat-tip").hidden = true;
  };
  map.onpointerover = (e) => tipOf(e.target.dataset.day);
  map.onpointerleave = () => tipOf(null);
  // From the keyboard: the day with the focus shows as the one under the cursor does, Enter or
  // Space opens it, and the arrows go a day up or down and a week left or right.
  // The day with the focus is the one Tab comes back to, whether it got there by the keys or a click.
  map.addEventListener("focusin", (e) => {
    const { day } = e.target.dataset;
    if (!day) return;
    for (const c of heat.cells) c.el.tabIndex = c.el === e.target ? 0 : -1;
    tipOf(day);
  });
  map.addEventListener("focusout", (e) => !map.contains(e.relatedTarget) && tipOf(null));
  map.addEventListener("keydown", (e) => {
    const { day } = e.target.dataset;
    if (!day) return;
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      e.target.click();
      return;
    }
    const step = { ArrowUp: -1, ArrowDown: 1, ArrowLeft: -7, ArrowRight: 7 }[e.key];
    if (!step || e.altKey) return;
    e.preventDefault();
    const to = heat.cells.find((c) => c.day === addDays(day, step));
    if (!to) return;
    to.el.focus();
  });
  // The map scrolls away from under it; the card of the day with the keyboard's focus goes along,
  // as a day only half in sight is scrolled to when the arrows get to it.
  document.querySelector("main").addEventListener("scroll", () => {
    const at = document.activeElement;
    tipOf(map.contains(at) && at.matches(":focus-visible") ? at.dataset.day : null);
  });
  document.querySelector('nav button[data-tab="recap"]').addEventListener("click", showRecap);
  listen("recap-open", (e) => {
    openRecapWeek(e.payload);
    showRecap();
  });
  // New numbers come in as Claude works: once a minute while the page shows them.
  setInterval(() => $("tab-recap").classList.contains("active") && showRecap(), 60 * 1000);
  showRecap();
}

