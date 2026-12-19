// What a reply does on its way (chat.js): looking things up, reading pages, a look at the
// screen... in words, and as little pixel drawings that move while it is at it. No page
// state in here.

/** `head`: the line over the reply while it is at it; `row`: the step among its words;
 *  `failed`: the same once it came to nothing. */
const WORDS = {
  think: { head: "正在思考" },
  write: { head: "正在回复" },
  search: { head: "正在搜索网页", row: "搜索网页", failed: "没搜成" },
  link: { head: "正在打开链接", row: "打开链接", failed: "没打开链接" },
  read: { head: "正在阅读网页", row: "阅读网页", failed: "没读成网页" },
  look: { head: "正在看屏幕", row: "看一眼屏幕", failed: "没看成屏幕" },
  recall: { head: "正在翻笔记", row: "翻翻笔记", failed: "没翻成笔记" },
  setting: { head: "正在改设置", row: "改设置", failed: "没改成设置" },
  file: { head: "正在读文件", row: "读文件", failed: "没读成文件" },
  claude: { head: "要交给 Claude", row: "交给 Claude 去做", failed: "没交给 Claude" },
  open: { head: "要打开 Claude", row: "打开 Claude", failed: "没打开 Claude" },
  shorten: { head: "聊得太长，正在压缩", row: "压缩太长的内容", failed: "没压缩成" },
  retry: { head: "出错了，正在重试", row: "重试", failed: "重试没成" },
};

/** Which try it is at, for a step that tries again (`n` of `of`). */
const tries = ({ n, of }) => (n ? ` ${n}/${of}` : "");
export const headWords = (step) => WORDS[step.how].head + tries(step);
export const rowWords = (step) => WORDS[step.how][step.state === "fail" ? "failed" : "row"] + tries(step);

/** How many times the request that went wrong last was tried again, if it was: its tries are
 *  the last step, whether or not some of its words came before it went wrong. A step after
 *  them (the round's tools, the next round) means they came to something. */
export function triedLast(steps) {
  const last = steps.at(-1);
  return last?.how === "retry" ? last.n : undefined;
}

/** Where pages are, for a step that opens them: their sites, each once. */
function sites(urls) {
  const hosts = urls.map((u) => {
    try {
      return new URL(u).hostname.replace(/^www\./, "");
    } catch {
      return u;
    }
  });
  return [...new Set(hosts)].join("、");
}

/** What a step was about: what it searched for, the sites it read, the notes it looked up,
 *  the setting it changed, the file it read, where the work went (`what`, as the backend
 *  tells it). */
export function detailOf({ how, what = [], note }) {
  if (note) return note;
  return how === "read" || how === "link" ? sites(what) : what.join("、");
}

/** What steps taken together were about, in one line, as much of it as there is room for: the
 *  one it is at (`at`) first, and then the others, the latest first; each thing once. */
export function aboutAll(steps, at) {
  const all = [at, ...steps.filter((s) => s !== at).reverse()].map(detailOf).filter(Boolean);
  return [...new Set(all)].join(" · ");
}

/** How many pages a search found, in words; nothing where that isn't known. */
export const foundOf = ({ how, state, found }) => (how === "search" && state === "done" && found ? `${found.length} 个网页` : "");

/** Whether a step went online, and has a card for what it looked up (peek.js). */
export const online = ({ how }) => how === "search" || how === "read" || how === "link";

/** How steps taken together (thread.js `grouped`) stand: at it while one is, come to nothing
 *  only if they all did. */
export function stateOf(steps) {
  if (steps.some((s) => s.state === "busy")) return "busy";
  return steps.every((s) => s.state === "fail") ? "fail" : "done";
}

/** How many of them there were, and how many of those came to nothing, if only some did. */
export function countOf(steps) {
  const lost = steps.filter((s) => s.state === "fail").length;
  return [`${steps.length} 次`, lost && lost < steps.length ? `，${lost} 次没成` : ""];
}

/** How long a reply took: "12 秒", "1 分 5 秒". */
export function took(ms) {
  const s = Math.max(1, Math.round(ms / 1000));
  if (s < 60) return `${s} 秒`;
  return s % 60 ? `${Math.floor(s / 60)} 分 ${s % 60} 秒` : `${s / 60} 分钟`;
}

// ---- how the steps of a reply (`r.steps`, oldest first) go, as the backend tells of them
// (chat.js `onAi`). Each is { how, what, at, trip, state: "busy" | "done" | "fail", ... }:
// `at`, where among the reply's words it came; `trip`, which trip online it was, for those
// that go online.

/** The steps that don't tell when they are over are, once anything else comes. */
export function passSteps(steps) {
  for (const s of steps) if (s.state === "busy" && ["look", "recall", "setting", "file", "retry"].includes(s.how)) s.state = "done";
}

/** A step begun. A round is done as it comes; anything else first ends those that don't tell
 *  when they are over. `at` is where among the reply's words it came: chat.js `addStep` passes
 *  the length said so far, and so should any other caller (0 puts it before every word). */
export function addStepTo(steps, how, what = [], at = 0, trip = undefined) {
  if (how !== "round") passSteps(steps);
  steps.push({ how, what, at, trip, state: how === "round" ? "done" : "busy" });
}

/** The step under way that went online as `how`, on that `trip` if it has one. */
export const outOn = (steps, how, trip) => steps.find((s) => s.how === how && s.trip === trip && s.state === "busy");

/** The step for the chat being put shorter, if it was. */
export const shortening = (steps) => steps.find((s) => s.how === "shorten");

/** Put shorter, but nothing came of it: the chat is as it was, and the step goes. */
export function dropShortening(steps) {
  const s = shortening(steps);
  if (s && !s.kept) steps.splice(steps.indexOf(s), 1);
}

/** Nothing more is coming of the reply: whatever was under way came to nothing. */
export function endSteps(steps) {
  passSteps(steps);
  dropShortening(steps);
  for (const s of steps) if (s.state === "busy") s.state = "fail";
}

/** A look at the screen came to nothing: the one under way, or with the model unable to see
 *  pictures at all (`blind`), every one, saying so. */
export function failLooks(steps, blind) {
  for (const s of steps) {
    if (s.how !== "look" || (!blind && s.state !== "busy")) continue;
    s.state = "fail";
    if (blind) s.note = "这个模型看不了图";
  }
}

/** Whether try `n` of a request that went wrong again goes on the retry step there is (the
 *  last one), rather than a new one: it does while that one's tries count up. */
export function retryGoesOn(steps, n) {
  const s = steps.at(-1);
  return s?.how === "retry" && !(s.n >= n);
}

/** Retry step `s` at try `n` of `of`, gone wrong `why` (said as `title`), `secs` before the
 *  next; its tries, all of them, are kept for its card. */
export function retried(s, { n, of, why, secs }, title) {
  s.state = "busy";
  (s.tries ??= []).push({ n, why, secs });
  Object.assign(s, { n, of, what: [title] });
}

/** Handing work to Claude (or only opening it, `open`) as step `s` came to `kind`: "claude",
 *  done, in `where`; "claude-no", the user said not now; "claude-fail", for reason `why`. */
export function settleClaude(s, kind, where, why) {
  s.state = kind === "claude" ? "done" : "fail";
  if (kind === "claude") s.what = [where];
  else s.note = kind === "claude-no" ? "你说先不了" : why;
}

// ---- the drawings: 9×9 pixels, like the pet's, each a few frames. The first is how it
// stands still.

const INK = {
  K: "#2b2b2b", // outlines
  O: "#e17f50", // Clawd's orange, and its shadow
  D: "#b05025",
  P: "#ffd3ba", // bare wood
  W: "#fffdf9",
  L: "#d8c3b0", // lines of writing
  B: "#a5d3e2", // glass, sea
  G: "#6fab74",
  T: "#3f6f78", // a screen
  C: "#8fc5c4", // what's on it
  M: "#a79a8c",
  Y: "#ffe27a", // a folder, the sun
  F: "#e9ac45",
  R: "#cc4b37",
};

const SIZE = 9;
const BLANK = ".".repeat(SIZE);

/** `rows` moved `x` right and `y` down. */
const moved = (rows, x, y) =>
  Array.from({ length: SIZE }, (_, i) => (rows[i - y] ?? BLANK)).map((r) => (".".repeat(x) + r).slice(0, SIZE));
/** `rows` with others in place of some of them, by number. */
const redrawn = (rows, some) => rows.map((r, i) => some[i] ?? r);

const LENS = ["..KKK....", ".KBWBK...", "KBWBBBK..", "KBBBBBK..", ".KBBBK...", "..KKKO...", ".....DO..", "......DO.", BLANK];
const PAGE = [".KKKKKK..", ".KWWWWKK.", ".KLLLWWK.", ".KWWWWWK.", ".KLLLLWK.", ".KWWWWWK.", ".KLLLWWK.", ".KWWWWWK.", ".KKKKKKK."];
const SCREEN = ["KKKKKKKKK", "KTTTTTTTK", "KTCCCTTTK", "KTTTTTTTK", "KTCCCCCTK", "KTTTTTTTK", "KKKKKKKKK", "...KKK...", "..KKKKK.."];
const BOOK = [BLANK, "KKKK.KKKK", "KWWWKWWWK", "KWLLKLLWK", "KWWWKWWWK", "KWLLKLLWK", "KWWWKWWWK", "KOOOKOOOK", ".KKK.KKK."];
const PENCIL = [".....KK..", "....KOOK.", "...KOODK.", "..KOODK..", ".KPODK...", ".KPPK....", ".KKK.....", BLANK, BLANK];

/** A globe with the land gone `turn` pixels round. */
function globe(turn) {
  const land = ["BBBGGBBBBBBB", "BBGGGGBBBGGB", "BGGGGBBBGGGG", "BBGGBBBBGGGB", "BBBGGBBBBGBB", "BBBGBBBBBBBG", "BBBBBBBGGBBB"];
  return [
    "..KKKKK..",
    ...land.map((row, y) => {
      const inset = y === 0 || y === 6 ? 2 : 1;
      const wide = SIZE - 2 * inset;
      const sea = (row + row).slice(turn + inset, turn + inset + wide);
      return ".".repeat(inset - 1) + "K" + sea + "K" + ".".repeat(inset - 1);
    }),
    "..KKKKK..",
  ];
}

/** Two arrows after each other round a ring. */
const TURN = ["..OOOO.O.", ".OO..OOO.", "OO...OOO.", "O........", BLANK, "........D", ".DDD...DD", ".DDD..DD.", ".D.DDDD.."];
/** `rows` a quarter of a turn round. */
const turned = (rows) => rows.map((_, y) => rows.map((_, x) => rows[SIZE - 1 - x][y]).join(""));

/** Two sliders, their knobs `a` and `b` along. */
function sliders(a, b) {
  const knob = (x, mid) => (".".repeat(x) + (mid ? "KOK" : "KKK")).padEnd(SIZE, ".").replace(/\./g, mid ? "M" : ".");
  return [BLANK, knob(a), knob(a, true), knob(a), BLANK, knob(b), knob(b, true), knob(b), BLANK];
}

/** A page being read: its lines go by, `at` of them gone. */
function scrolled(at) {
  const lines = ["LLLWW", "WWWWW", "LLLLW", "WWWWW"];
  return [".KKKKKKK.", ...Array.from({ length: 7 }, (_, i) => `.K${lines[(i + at) % lines.length]}K.`), ".KKKKKKK."];
}

/** Clawd, off with something to do. */
const CLAWD = [".OOOOOOO.", ".OKOOOKO.", "OOKOOOKOO", "OOOOOOOOO", ".OOOOOOO.", ".O.O.O.O.", ".O.O.O.O.", BLANK, BLANK];

const SPARK = [
  [BLANK, BLANK, BLANK, "....O....", "...OOO...", "....O....", BLANK, BLANK, BLANK],
  [BLANK, "....O....", "....O....", "...OOO...", ".OOOOOOO.", "...OOO...", "....O....", "....O....", BLANK],
  ["....O....", ".O..O..O.", "..O.O.O..", "...OOO...", "OOOODOOOO", "...OOO...", "..O.O.O..", ".O..O..O.", "....O...."],
  ["....O....", ".OO.O.OO.", ".OOOOOOO.", "..OODOO..", "OOODDDOOO", "..OODOO..", ".OOOOOOO.", ".OO.O.OO.", "....O...."],
];

const ART = {
  think: [SPARK[2], SPARK[3], SPARK[2], SPARK[1], SPARK[0], SPARK[1]],
  write: [
    redrawn(PENCIL, { 8: "LL......." }),
    redrawn(moved(PENCIL, 1, 1), { 8: "LLL......" }),
    redrawn(moved(PENCIL, 2, 0), { 8: "LLLLL...." }),
    redrawn(moved(PENCIL, 1, 1), { 8: "LLLLLL..." }),
  ],
  search: [LENS, moved(LENS, 1, 0), moved(LENS, 1, 1), moved(LENS, 0, 1)],
  read: [redrawn(PAGE, { 2: ".KOOOWWK." }), redrawn(PAGE, { 4: ".KOOOOWK." }), redrawn(PAGE, { 6: ".KOOOWWK." })],
  link: [globe(0), globe(3), globe(6), globe(9)],
  look: [
    SCREEN,
    redrawn(SCREEN, { 1: "KWWWWWWWK" }),
    redrawn(SCREEN, { 2: "KWWWWWWWK" }),
    redrawn(SCREEN, { 3: "KWWWWWWWK" }),
    redrawn(SCREEN, { 4: "KWWWWWWWK" }),
    redrawn(SCREEN, { 5: "KWWWWWWWK" }),
  ],
  recall: [
    BOOK,
    redrawn(BOOK, { 0: "......KK.", 1: "KKKK.KWK.", 2: "KWWWKWWK." }),
    redrawn(BOOK, { 0: "....KK...", 1: "KKKKKWKKK", 2: "KWWWKWKWK", 3: "KWLLKWKWK" }),
    redrawn(BOOK, { 0: ".KK......", 1: ".KWK.KKKK", 2: ".KWWKWWWK" }),
  ],
  setting: [sliders(1, 5), sliders(3, 3), sliders(5, 1), sliders(3, 3)],
  shorten: [
    ["..OOOOO..", "...OOO...", "....O....", "KKKKKKKKK", BLANK, "KKKKKKKKK", "....O....", "...OOO...", "..OOOOO.."],
    [BLANK, "..OOOOO..", "...OOO...", "....O....", "KKKKKKKKK", "....O....", "...OOO...", "..OOOOO..", BLANK],
  ],
  retry: [TURN, turned(TURN)],
  file: [scrolled(0), scrolled(1), scrolled(2), scrolled(3)],
  claude: [moved(CLAWD, 0, 2), CLAWD],
  open: [moved(CLAWD, 0, 2), CLAWD],
  // What the user gave it, by kind (files.js).
  doc: [PAGE],
  pdf: [redrawn(PAGE, { 5: ".KRRRRRK.", 6: ".KRRRRRK." })],
  picture: [["KKKKKKKKK", "KBBBBBBBK", "KBYYBBBBK", "KBYYBBBBK", "KBBBBBGBK", "KBGBBGGGK", "KGGGGGGGK", "KGGGGGGGK", "KKKKKKKKK"]],
  folder: [[BLANK, "FFFF.....", "FFFFFFFFF", "FYYYYYYYF", "FYYYYYYYF", "FYYYYYYYF", "FYYYYYYYF", "FFFFFFFFF", BLANK]],
  broken: [redrawn(PAGE, { 2: ".KWWWWWK.", 3: ".KRWWWRK.", 4: ".KWRWRWK.", 5: ".KWWRWWK.", 6: ".KWRWRWK.", 7: ".KRWWWRK." })],
  trouble: [["...KKK...", "...KYK...", "..KYYYK..", "..KYKYK..", ".KYYKYYK.", ".KYYKYYK.", "KYYYYYYYK", "KYYYKYYYK", "KKKKKKKKK"]],
  done: [[BLANK, ".......GG", "......GGG", "GG...GGG.", "GGG.GGG..", ".GGGGG...", "..GGG....", "...G.....", BLANK]],
  stopped: [[BLANK, "..MMMMM..", ".MMMMMMM.", ".MMMMMMM.", ".MMMMMMM.", ".MMMMMMM.", ".MMMMMMM.", "..MMMMM..", BLANK]],
};

/** One frame as rects, a run of the same colour in a row as one. */
function rects(rows) {
  let out = "";
  rows.forEach((row, y) => {
    for (const m of row.matchAll(/([A-Z])\1*/g)) out += `<rect x="${m.index}" y="${y}" width="${m[0].length}" height="1" fill="${INK[m[1]]}"/>`;
  });
  return out;
}

/** One of the drawings as an inline SVG, its frames laid over each other; style.css shows
 *  them in turn while it moves (`.art` there, by how many there are). */
export function art(name) {
  const frames = ART[name];
  const n = frames.length;
  const groups = frames.map((rows, i) => `<g style="--at:${(i / n).toFixed(3)}">${rects(rows)}</g>`);
  return `<svg class="art f${n}" viewBox="0 0 ${SIZE} ${SIZE}" aria-hidden="true">${groups.join("")}</svg>`;
}

/** Every drawing's frames, for the tests. */
export const drawings = ART;
