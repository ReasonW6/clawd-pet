// The memory's notes as the settings page shows them: their kinds, their names, where each
// is listed, and the path a new one gets, which has to be the one memory.rs keeps it under.
// No page state in here.

import { hhmm } from "./util.js";
import { ymd, longDay } from "./days.js";

/** What the pet makes of the user, which these pages treat as a note (memory.rs calls it the
 *  same). */
export const PORTRAIT = "#portrait";

/** The kinds of note, as memory.rs keeps them: one note each, or many under a name
 *  ("习惯/作息"); the group the list puts them in, as Claude's memory has You, Topics and
 *  Areas; and what one might write in it. Those that are one note each: what they are about,
 *  said to the user, for the model's words they start with (`default_about` in memory.rs).
 *  And what the pet makes of the user, a paragraph rather than lines. */
export const NOTE_KINDS = [
  { path: "关于用户", name: "关于你", about: "你是谁、做什么", model: "用户是谁、做什么", group: "you", example: "在杭州做前端开发\n养了一只猫，叫豆豆" },
  { path: "偏好", name: "偏好", about: "你希望它怎么说话、怎么做事", model: "用户希望你怎么说话、怎么做事", group: "you", example: "回答短一点，先说结论\n别用太多感叹号" },
  { path: PORTRAIT, name: "它眼里的你", about: "下次整理笔记时它会写，也可以自己写", group: "you" },
  { path: "习惯", name: "习惯和喜好", many: true, group: "topics", example: "常熬夜，一点后才睡\n爱喝无糖冰美式", sample: "作息" },
  { path: "人", name: "身边的人", many: true, group: "topics", example: "大学室友，在上海工作\n下个月结婚", sample: "小林" },
  { path: "我们", name: "我们之间", about: "你和它之间的事、共同的梗", model: "你们之间的事、共同的梗", group: "topics", example: "约好每天一起散步\n“摸鱼”是我们的暗号" },
  { path: "在忙", name: "在忙的事", many: true, group: "areas", example: "在准备十二月的考试\n每周三交周报", sample: "考研" },
];
export const NOTE_GROUPS = [
  { id: "you", name: "你" },
  { id: "topics", name: "主题" },
  { id: "areas", name: "在忙的事" },
];

/** As long as a line can be, and a note's name (`LINE_MAX`, `NAME_MAX` in memory.rs). */
export const LINE_MAX = 100;
/** As long as what the user writes of themselves can be (`PORTRAIT_MINE_MAX` in memory.rs). */
export const PORTRAIT_MINE_MAX = 2000;
export const NAME_MAX = 12;

export const kindOf = (path) => NOTE_KINDS.find((k) => (k.many ? path.startsWith(`${k.path}/`) : path === k.path));

/** A note's name: what is after the slash, or its kind's. "其他" says of what: there is
 *  one under 习惯 and one under 人, both listed under 主题. */
export function noteName(path) {
  if (!path.includes("/")) return kindOf(path)?.name ?? path;
  const name = path.slice(path.indexOf("/") + 1);
  return name === "其他" ? `其他${kindOf(path)?.name ?? ""}` : name;
}

/** Where a note is listed: "主题 › 作息". */
export function whereName(path) {
  const group = NOTE_GROUPS.find((g) => g.id === kindOf(path)?.group);
  return group ? `${group.name} › ${noteName(path)}` : noteName(path);
}

/** What a note is about, as the user is told it. */
export function aboutOf(note) {
  const kind = kindOf(note.path);
  return note.about && note.about === kind?.model ? kind.about : note.about;
}

/** The note a new one of `kind` (one of those that are many) named `name` is, as memory.rs
 *  keeps its path ("" without a name): in the order `note_path` cleans it, so that the two
 *  agree. Without slashes or colons, as a model writes "<path>：…" about it; and without
 *  control characters. */
export function newNotePath(kind, name) {
  const cleaned = [
    ...name
      .trim()
      .replace(/[<>「」`*]+$/, "")
      .replace(/[/／\\:：\u0000-\u001f\u007f-\u009f]/g, "")
      .trim(),
  ]
    .slice(0, NAME_MAX)
    .join("")
    .trim();
  return cleaned ? `${kind}/${cleaned}` : "";
}

/** The first of the lines written in `text` that is too long to be kept whole, or -1. */
export const longLine = (text) => text.split("\n").findIndex((l) => [...l.trim()].length > LINE_MAX);

/** When a note changed (`day`), as the list says it on memory's `today`: lately, how long
 *  ago; else the day. */
export function updatedAgo(day, today) {
  const days = Math.round((Date.parse(today) - Date.parse(day)) / 864e5);
  if (Number.isNaN(days)) return "";
  if (days <= 0) return "更新于 今天";
  if (days === 1) return "更新于 昨天";
  if (days < 7) return `更新于 ${days} 天前`;
  return `更新于 ${longDay(day)}`;
}

/** When the notes were last put in order (`lastTidied`, ms), said on `now`: to the second;
 *  only the day (`lastDream`) for a tidy from before the time was kept. */
export function tidiedText({ lastTidied, lastDream }, now = new Date()) {
  if (!lastTidied) return lastDream ? `上次整理：${longDay(lastDream)}` : "还没整理过";
  const d = new Date(lastTidied);
  const yesterday = new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1);
  const day = ymd(d) === ymd(now) ? "今天" : ymd(d) === ymd(yesterday) ? "昨天" : longDay(ymd(d));
  return `上次整理：${day} ${hhmm(d)}:${String(d.getSeconds()).padStart(2, "0")}`;
}

/** What a change asked for in words made (`Made` in memory.rs), in words; "" for nothing. */
export function madeText(made) {
  const kinds = [
    [made?.added, "加了", "行"],
    [made?.changed, "改了", "行"],
    [made?.dropped, "删了", "行"],
    [made?.about, "改了", "条摘要"],
  ];
  return kinds
    .filter(([n]) => n)
    .map(([n, verb, unit]) => `${verb} ${n} ${unit}`)
    .join("、");
}

/** The lines written in `text`, a thing each: trimmed, the empty ones left out. */
export const linesIn = (text) =>
  text
    .split("\n")
    .map((l) => l.trim())
    .filter(Boolean);
