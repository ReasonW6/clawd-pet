import { MIN, now, pick, parseHM, minutesOf, inRange, clamp, el, pix } from "./util.js";
import { pickSlug } from "./slug.js";
import { SHOW_MS, cardSpot, putCard } from "./peek.js";
import {
  AWAKE_AFTER_WORK_MS,
  DONE_SHOW_MS,
  STALE_BUSY_MS,
  sessions,
  session,
  rootOf,
  busyKin,
  wait,
  leader,
  anyBusy,
  tidySessions,
  fromDesktop,
  sessionName,
  onHook,
  labelLead,
  stateText,
} from "./sessions.js";
import {
  chat,
  msgs,
  openChat,
  chatPoke,
  closeChat,
  tidyChat,
  onAi,
  fitChat,
  layoutChat,
  chatSlug,
  startChat,
  chatRects,
  cursorOut,
  chatRoom,
  takeFiles,
  chatMenu,
  END_NAMES,
} from "./chat.js";
import { pickedWords, placePick } from "./quote.js";
import {
  QUOTA_STALE_MS,
  QUOTA_HIDE_MS,
  QUOTA_NAMES,
  quotaWindow as mergeQuota,
  quotaStale as staleAt,
  quotaLook,
  resetText,
  agoText,
  quotaWarning,
} from "./quota.js";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const { getCurrentWindow } = window.__TAURI__.window;
const { getCurrentWebview } = window.__TAURI__.webview;

const $ = (id) => document.getElementById(id);
const sprite = $("sprite");
const bubble = $("bubble");
const label = $("label");
const petHit = $("pet-hit");
const dot = $("dot");
const chatEl = $("chat");
const menuEl = $("menu");

const TOAST_MS = 4500;
const LONG_TASK_BREAK_MS = 4 * MIN;
const AWAKE_AFTER_POKE_MS = 1 * MIN;
/** Waiting about this long on an unanswered question / plan / form, it turns impatient. */
const PATIENT_MS = 45 * 1000;
/** A sleep window up to this long is a nap rather than a night's sleep. */
const NAP_MAX_MINUTES = 180;
/** Seconds it rests between scenes of its idle life, by liveliness (at 0 it only rests). */
const REST_SECONDS = [[120, 240], [30, 70], [10, 25], [3, 8]];
/** Seconds the looped steps of one scene last together. */
const SCENE_SECONDS = [20, 50];
const STEP_MIN_MS = 5000;
/** Calm time after anything else before the next scene starts. */
const CALM_AFTER_MS = 6000;
const QUIRK_CHANCE = 0.3;
/** Chance that the next scene is of the same kind as the last, up to STREAK_MAX in a row. */
const STREAK_CHANCE = 0.4;
const STREAK_MAX = 3;
/** Left alone this long, boredom turns into loneliness. */
const LONELY_AFTER_MS = 15 * MIN;
const SLEEPY_BEFORE_BED_MS = 30 * MIN;

let config = null;
const nick = () => (config.nickname ? `，${config.nickname}` : "");

// ---------------------------------------------------------------- memory

// With the AI chat and memory on, the pet remembers things about the user (memory.rs): it
// counts what happens here, dreams about it at night and asks how things went.

const memOn = () => config.ai.enabled && config.memory.enabled;
const todayText = () => new Date().toLocaleDateString("zh-CN", { dateStyle: "full" });

/** The day as memory counts it, "YYYY-MM-DD": days start at 05:00, so a night's work belongs to the day before. */
function memDay() {
  const d = new Date(Date.now() - 5 * 60 * MIN);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

/** Milestones reached, as what to say, until a quiet moment to celebrate them. */
const celebrations = [];

/** Something for memory to count (see `memory::event`). */
async function remember(kind, detail = null) {
  if (!memOn()) return;
  const reply = await invoke("memory_event", { kind, detail, day: memDay() });
  celebrations.push(...(reply?.celebrate || []));
}

/** Asks how something of the user's went, or, with `wonder`, something about them; a click on
 *  it starts a chat that opens with it. Resolves to whether there was anything to ask. */
async function bringUp(wonder) {
  // With the bubble taken, the topic isn't fetched: fetching it uses it up.
  if (!memOn() || !config.memory.proactive || !config.chatty || toastText) return false;
  const text = await invoke("memory_topic", { day: memDay(), wonder });
  // Something else (the weekly card) took the bubble meanwhile: it isn't put aside.
  if (!text || toastText) return false;
  const answer = () => {
    remember("answered");
    openChat(text);
  };
  toast(text, { ms: 12000, onClick: answer });
  return true;
}

// ---------------------------------------------------------------- recap

// A private recap of the work done with Claude (recap.rs), whatever the AI and memory
// switches say: tasks, time at work by hour, projects. The settings page shows it, and
// once a week the pet holds up a card about it.

const hhmm = (d) => `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;

function recap(kind, detail = null) {
  invoke("recap_event", { kind, detail, day: memDay(), at: hhmm(new Date()) });
}

/** Time at work is sampled this often, and told to the backend once a minute. It counts
 *  while a session thinks, works or compacts, not while it waits for the user. */
const RECAP_SAMPLE_MS = 10 * 1000;
let recapAt = now();
let recapBusy = 0;
let recapSamples = 0;

function recapSample() {
  const t = now();
  const step = t - recapAt;
  recapAt = t;
  // A step much longer than asked for is a computer that was asleep.
  // A session busy with no news for long is one that went away without a word (tick()
  // sets it idle, but not while the pet is hidden): not counted.
  const busy = (s) => s.state !== "idle" && s.state !== "waiting" && t - s.t <= STALE_BUSY_MS;
  if (step < 3 * RECAP_SAMPLE_MS && [...sessions.values()].some(busy)) recapBusy += step;
  if (++recapSamples % 6) return;
  recap("time", { busy: Math.round(recapBusy / 1000) });
  recapBusy = 0;
}

/** Sessions counted on the day: a session and those started from it count once. */
let recapSessions = { day: null, ids: new Set() };

function recapSession(s) {
  const day = memDay();
  if (recapSessions.day !== day) recapSessions = { day, ids: new Set() };
  const id = rootOf(s).id;
  if (recapSessions.ids.has(id)) return;
  recapSessions.ids.add(id);
  // The backend keeps the day's too (as hashes), so a restart doesn't count one again.
  recap("session", { id });
}

// The weekly card: from Sunday 19:00 on, the first quiet moment the user is around, the
// week's (Monday to Sunday, days from 05:00) in a card; past that Sunday, last week's.
const CARD_FROM_HOUR = 19;
const CARD_SHOW_MS = 20 * 1000;
let nextCardTry = now() + 2 * MIN;
/** The week the card was dealt with for, so as not to ask again. */
let cardDone = null;

/** "YYYY-MM-DD" of the day `n` days after `day`. */
function addDays(day, n) {
  const [y, m, d] = day.split("-").map(Number);
  const x = new Date(y, m - 1, d + n);
  return `${x.getFullYear()}-${String(x.getMonth() + 1).padStart(2, "0")}-${String(x.getDate()).padStart(2, "0")}`;
}

/** The Monday of the week the card is due for now. */
function cardWeek(d) {
  const day = memDay();
  const [y, m, dd] = day.split("-").map(Number);
  const weekday = (new Date(y, m - 1, dd).getDay() + 6) % 7; // Monday 0
  const monday = addDays(day, -weekday);
  // Sunday evening, or its small hours, which still count as Sunday.
  const sundayNight = weekday === 6 && (d.getHours() >= CARD_FROM_HOUR || d.getHours() < 5);
  return sundayNight ? monday : addDays(monday, -7);
}

async function weeklyCard(d) {
  const week = cardWeek(d);
  const { days, cardWeek: shown } = await invoke("recap_get");
  if (shown === week) cardDone = week;
  if (cardDone === week || toastText || anyBusy() || asleep || chat || leftAlone) return;
  const week7 = [...Array(7)].map((_, i) => days[addDays(week, i)] || null);
  const sum = (a) => a.reduce((x, y) => x + y, 0);
  const tasks = week7.map((x) => (x ? sum(x.done) : 0));
  const total = sum(tasks);
  cardDone = week;
  invoke("recap_card", { week });
  // Nothing done that week: no card for it, now or later.
  if (!total) return;
  const lateKey = (hm) => (parseHM(hm) + 1440 - 300) % 1440;
  const last = week7.map((x) => x?.last).filter(Boolean).sort((a, b) => lateKey(b) - lateKey(a))[0] || "";
  const when = addDays(week, 6) === memDay() ? "这周" : "上周";
  // Past midnight it was a long one; it says so, gently.
  const sub = last ? `最晚忙到 ${last.replace(/^0/, "")}${lateKey(last) >= 19 * 60 ? "，辛苦啦" : "～"}` : "";
  // As dates are written everywhere: "2026年12月7日–13日", "…–1月4日" into another month
  // (the next year's too, which would not fit on one line of the card with its year).
  const [a, b] = [week, addDays(week, 6)].map((x) => x.split("-").map(Number));
  const range = `${a[0]}年${a[1]}月${a[2]}日–${a[1] !== b[1] ? `${b[1]}月` : ""}${b[2]}日`;
  // It points at its chart for as long as the card is up.
  playOnce(pick(ANIMS.weeklyCard), { minMs: CARD_SHOW_MS });
  toast(`${when}一起搞定了 ${total} 个任务。${sub}`, {
    ms: CARD_SHOW_MS,
    card: { when, range, total, sub, tasks, seen: week7.map(Boolean) },
    onClick: () => invoke("recap_open", { week }),
  });
}

// ---------------------------------------------------------------- animations

let manifest = {}; // slug -> { ms, zh }
let allSlugs = [];
let funSlugs = [];
let currentSlug = null;
/** When currentSlug started from its first frame. */
let slugSince = 0;
let playSeq = 0;
/** False while the window is hidden, by the user or to make way for something full-screen. */
let shown = true;
let ticker = null;

function durationOf(slug) {
  return manifest[slug]?.ms || 2000;
}

function play(slug, restart = false) {
  if (!manifest[slug]) {
    console.warn("unknown animation", slug);
    slug = ANIMS.idle[0];
  }
  if (slug === currentSlug && !restart) return;
  currentSlug = slug;
  slugSince = now();
  if (!shown) return;
  // Seen for the gallery's collection, unless the gallery asked for it or it just goes on
  // after the pet was hidden.
  const preview = oneShot?.preview && oneShot.slug === slug;
  const again = slug === resumeSlug;
  resumeSlug = null;
  // A unique URL restarts the GIF from frame 0; swap only once it's loaded to avoid flicker.
  // The gaze frames change many times a second while the pet follows the cursor, and each
  // is the same looping breath, looking another way: they keep one URL, so the cached image
  // (see preloadGaze) comes up at once instead of being fetched and decoded again. The
  // catch: a direction comes back at wherever its own image last stopped, not in step with
  // the breath the one before was at (Chromium shares one image and clock per URL, and an
  // image not on show doesn't move on), and `play(slug, true)` doesn't restart one.
  const glance = ANIMS.gaze.includes(slug);
  const seq = ++playSeq;
  const url = glance ? `assets/clawd/${slug}.gif` : `assets/clawd/${slug}.gif?${seq}`;
  const pre = new Image();
  pre.onload = () => {
    if (seq !== playSeq) return;
    sprite.src = url;
    if (preview || again) return;
    // Each gaze direction counts once while the pet keeps looking.
    if (!glance) glanced.clear();
    else if (glanced.has(slug)) return;
    else glanced.add(slug);
    countedSlug = slug;
    collect(slug);
  };
  pre.src = url;
}

/** Held so the gaze frames stay decoded in memory; play() then shows them at once. */
const gazeImages = [];
function preloadGaze() {
  for (const slug of ANIMS.gaze) {
    if (!manifest[slug]) continue;
    const img = new Image();
    img.src = `assets/clawd/${slug}.gif`;
    gazeImages.push(img);
  }
}

/** A milestone of the gallery's collection, until a quiet moment with the user around. */
let collectCheer = 0;
/** The animation last counted for the collection, and the one to leave uncounted as the
 *  pet shows again. */
let countedSlug = null;
let resumeSlug = null;
/** The gaze directions counted since the pet started following the cursor. */
const glanced = new Set();

async function collect(slug) {
  const cheer = await invoke("collection_seen", { slug }).catch(() => null);
  if (cheer) collectCheer = cheer;
}

/** WebView2 goes on drawing a hidden window, so a hidden pet shows nothing and its
 *  own life stands still. What Claude is doing is still kept track of. */
function setShown(on) {
  if (on === shown) return;
  shown = on;
  clearInterval(ticker);
  if (on) {
    ticker = setInterval(tick, 1000);
    resumeSlug = countedSlug;
    currentSlug = null;
    render();
  } else {
    closeMenu();
    playSeq++; // drops an animation that is still loading
    sprite.removeAttribute("src");
    // Out of sight is unseen: showing again starts the hotkeys' wait over.
    for (const p of perms) p.shownAt = undefined;
    syncHotkeys();
    // And the cursor must stay a while again before it looks (the cursor loop in main.rs tells anew on show).
    gaze = { dir: gaze.dir, near: false };
    gazeUntil = 0;
    clearTimeout(gazeTimer);
  }
}

// A one-shot plays for at least `minMs` (whole loops), then hands back to the state
// machine. Unless forced, it stays hidden while Claude is busy. `life` marks a step
// of the pet's own idle life; any other one-shot cuts the scene in progress short.
let oneShot = null; // { slug, force, fresh, life, preview }
let oneShotTimer = null;

function playOnce(slug, { force = false, minMs = 1800, then, life = false, preview = false } = {}) {
  if (!life && scene) {
    scene = null;
    rest();
  }
  const ms = durationOf(slug);
  const total = ms * Math.max(1, Math.ceil(minMs / ms));
  oneShot = { slug, force, fresh: true, life, preview };
  clearTimeout(oneShotTimer);
  oneShotTimer = setTimeout(() => {
    oneShot = null;
    then?.();
    render();
  }, total);
  render();
  return total;
}

// ---------------------------------------------------------------- state

/** Pending permission requests: { id, payload }. */
const perms = [];

let idleBase = pick(ANIMS.idle);

// Sleep follows the schedule in the settings, not inactivity.
let asleep = false;
let sleepAnim = null;
let awakeUntil = now() + MIN; // stay up a moment after launch
let tuckedIn = null;
let napping = false;

// Dreaming: while a dream goes over its memory (memory.rs says when), and a while after,
// the sleeping pet plays dream animations for its pose instead of plain sleep.
const DREAM_AFTER_MS = 90 * 1000;
const DREAM_EACH_MS = 6400; // two loops of each dream
let dreamOn = false;
let dreamUntil = 0;

function dreamSlug() {
  if (!asleep || (!dreamOn && now() >= dreamUntil)) return null;
  const pool = (napping ? ANIMS.dreamNap : ANIMS.dreamNight).filter((s) => manifest[s]);
  return pool.length ? pool[Math.floor(now() / DREAM_EACH_MS) % pool.length] : null;
}

function onDream(on) {
  dreamOn = on;
  if (!on) dreamUntil = now() + DREAM_AFTER_MS;
  render();
}

// Left alone = no keyboard or mouse input for a while. The user may be gone, or just
// watching a video; either way the pet entertains itself.
let leftAlone = false;
let aloneSince = 0;

// An hour of quiet, from the menu (main.rs): no scenes, chatter or reactions of its own
// and no words over its head; what Claude asks still shows. Ends by itself.
let quietUntil = 0;
let quietTimer = 0;
const quiet = () => now() < quietUntil;

function setQuiet(until) {
  quietUntil = until;
  clearTimeout(quietTimer);
  if (quiet()) {
    // A scene goes on step by step without tick: it stops here.
    cancelLife();
    toast("好，我安静待一个小时～", { ms: 2500 });
    quietTimer = setTimeout(() => setQuiet(0), until - now());
  } else {
    // A quota warning held back meanwhile.
    renderQuota();
  }
  renderBubble();
  renderLabel();
  queueHitRects();
}

let dragging = false;
let dragAnim = null;
/** The drag in progress (DRAG in anims.js): how it was doing as it was picked up, the
 *  hold it goes on to after the lift, since when, and whether it got shaken about. */
let drag = null; // { feel, hold, since, liftTimer, shaken, last, turns }

/** Still looping its own waiting animation? Once PATIENT_MS is up it finishes the
 *  loop on screen before turning impatient, rather than cutting it off. */
function patient(s) {
  if (!s.waitAnim) return false;
  if (!s.waitUntil) {
    if (now() - s.waitSince < PATIENT_MS) return true;
    const loop = durationOf(s.waitAnim);
    const left = currentSlug === s.waitAnim ? loop - ((now() - slugSince) % loop) : 0;
    s.waitUntil = now() + left;
    if (left) setTimeout(render, left);
  }
  return now() < s.waitUntil;
}

/** Keep the pet up for `ms`; returns true if this woke it. */
function stir(ms) {
  awakeUntil = Math.max(awakeUntil, now() + ms);
  if (!asleep) return false;
  asleep = false;
  return true;
}

// ---------------------------------------------------------------- what Claude says

// The first line of each thing Claude says shows above the pet as it comes. When the
// turn ends its last words stay up for a while (sessions.js: DONE_SHOW_MS, less after a short
// turn) with a tick; a click on them or on
// the pet meanwhile goes to that session in the desktop app. Then they shrink into the pet.
let speech = null; // { sid, text, done, anim, timer, leaving }
const HUSH_MS = 320; // the .leaving animation in style.css
// The user can fold the words away: then a dot by the status line counts the sessions with
// something going on, until a click on it brings the words back.
let folded = false;
let folding = false;

function say(s, done, ms = DONE_SHOW_MS) {
  clearTimeout(speech?.timer);
  speech = { sid: s.id, text: s.reply, done, anim: null, timer: null, leaving: false };
  if (done) speech.timer = setTimeout(hush, ms);
  renderBubble();
  queueHitRects();
}

/** Shrinks the words into the pet, or just drops them if something else is showing. */
function hush() {
  if (!speech || speech.leaving) return;
  clearTimeout(speech.timer);
  if (!bubbleKey?.startsWith("speech-")) {
    speech = null;
    return;
  }
  speech.leaving = true;
  bubble.classList.add("leaving");
  const gone = speech;
  setTimeout(() => {
    if (speech === gone) speech = null;
    renderBubble();
    queueHitRects();
  }, HUSH_MS);
}

function fold() {
  if (folding || folded) return;
  folding = true;
  bubble.classList.add("leaving");
  setTimeout(() => {
    folding = false;
    folded = true;
    renderBubble();
    queueHitRects();
  }, HUSH_MS);
}

function unfold() {
  folded = false;
  renderBubble();
  queueHitRects();
}

/** Sessions with something to say: those at work, and the one whose words are up. A
 *  session and those started from it count once. */
function talkers() {
  const busy = [...sessions.values()].filter((s) => s.state !== "idle" || s.id === speech?.sid);
  return new Set(busy.map((s) => rootOf(s).id)).size;
}

function renderDot() {
  const n = folded ? talkers() : 0;
  dot.hidden = !n;
  dot.textContent = n > 99 ? "99+" : String(n);
  dot.title = `收起的话：${n} 个会话，点一下展开`;
}

/** The one-shot playing ends here and now. */
function endOnce() {
  clearTimeout(oneShotTimer);
  oneShot = null;
  render();
}

/** Over to this session in the desktop app; other sessions can't be gone to. Must run
 *  in the click handler itself (claude_app.rs). */
const goTo = (s) => s && fromDesktop(s) && invoke("focus_claude", { title: s.title || null });

/** A click on finished words or on the pet under them: back to that session. */
function followSpeech() {
  if (!speech?.done || speech.leaving) return false;
  goTo(sessions.get(speech.sid));
  if (speech.anim && oneShot?.slug === speech.anim) endOnce();
  hush();
  return true;
}

// ---------------------------------------------------------------- moods

// Something that happened leaves a mood for a few minutes; otherwise the mood follows
// the situation (left alone, close to bedtime). Moods colour the idle life below.
let feeling = null; // { name, until }

function feel(name, minutes) {
  feeling = { name, until: now() + minutes * MIN };
  idleBase = pick(restPool());
}

/** The current mood, a key of MOODS, or null. */
function mood() {
  if (feeling && now() < feeling.until) return feeling.name;
  if (leftAlone) return now() - aloneSince < LONELY_AFTER_MS ? "bored" : "lonely";
  const d = new Date();
  const soon = sleepWindowAt(new Date(d.getTime() + SLEEPY_BEFORE_BED_MS));
  if (soon && soon.minutes > NAP_MAX_MINUTES && !sleepWindowAt(d)) return "sleepy";
  return null;
}

const restPool = () => MOODS[mood()]?.rest || ANIMS.idle;

// ---------------------------------------------------------------- daily life

/** The sleep window covering `date`, with its length in minutes, or null. */
function sleepWindowAt(date) {
  if (!config.sleepEnabled) return null;
  const t = minutesOf(date);
  for (const w of config.sleepWindows) {
    const [from, to] = [parseHM(w.start), parseHM(w.end)];
    if (inRange(t, from, to)) return { key: `${w.start}-${w.end}`, start: w.start, minutes: (to - from + 1440) % 1440 };
  }
  return null;
}

function fallAsleep(win) {
  const nap = win.minutes <= NAP_MAX_MINUTES;
  // Past midnight, a window that started the evening before is still that night's.
  const d = new Date();
  const started = minutesOf(d) < parseHM(win.start) ? new Date(d.getTime() - 24 * 60 * MIN) : d;
  const key = `${started.toDateString()}|${win.key}`;
  // The first time in a window, as opposed to dozing off again after being woken.
  const first = tuckedIn !== key;
  tuckedIn = key;
  if (first && config.chatty && !quiet()) toast(nap ? "午休时间，我眯一会儿～" : `我先睡啦${nick()}，你也早点休息哦～`);
  // Its first sleep in a window is when it dreams about what is new (the "dream" event).
  if (first && memOn()) invoke("memory_dream", { day: memDay(), why: nap ? "nap" : "night" });
  const sleep = () => {
    if (anyBusy() || !sleepWindowAt(new Date())) return;
    asleep = true;
    napping = nap;
    sleepAnim = pick(nap ? ANIMS.sleepNap : ANIMS.sleepNight);
  };
  const yawn = () => playOnce(pick(ANIMS.yawn), { minMs: 3000, then: sleep });
  if (!first || nap) return yawn();
  // Ready for bed and a yawn, or tucked up in it already.
  if (Math.random() < 0.5) playOnce(pick(ANIMS.bedtime), { minMs: 4000, then: yawn });
  else playOnce(pick(ANIMS.bedtimeInBed), { minMs: 0, then: sleep });
}

function wakeUp(date) {
  asleep = false;
  playOnce(pick(ANIMS.wakeAlarm), {
    minMs: 2200,
    then: () => playOnce(pick(ANIMS.stretch), { minMs: 2000 }),
  });
  if (!config.chatty || quiet()) return;
  const hello = date.getHours() < 11 ? `早上好${nick()}！新的一天开始啦～` : "睡醒啦，继续开工～";
  // Nobody there to answer: asking would use the question up.
  if (leftAlone) return toastText || toast(hello);
  // How yesterday went, if there was something to ask about.
  bringUp(false).then((said) => (said ? topicSaid() : toastText || toast(hello)));
}

function holidaysToday(date) {
  return config.sys.holidays ? holidaysOn(date, config.birthday) : [];
}

function celebrate(holiday) {
  playOnce(pick(holiday.anims), { minMs: 3500 });
  toast(holiday.say, { ms: 7000 });
  remember("holiday", holiday.name);
}

let greetedDay = null;

/** One of `table`'s ways of coming or going (ARRIVE, LEAVE) at `date`: the part of the
 *  day's own half the time. */
function comeOrGo(table, date) {
  const own = table[partOfDay(date)];
  return pick(own && Math.random() < 0.5 ? own : table.any);
}

/** Starting up, it makes its entrance, then says hello (or celebrates the day). */
function greet() {
  const d = new Date();
  greetedDay = d.toDateString();
  const [holiday] = holidaysToday(d);
  playOnce(comeOrGo(ARRIVE, d), {
    force: true,
    minMs: 0,
    then: () => {
      if (holiday) return celebrate(holiday);
      if (!config.chatty) return;
      const h = d.getHours();
      const hello = h < 5 ? "夜深啦" : h < 11 ? "早上好" : h < 13 ? "中午好" : h < 18 ? "下午好" : "晚上好";
      toast(`${hello}${nick()}～`);
    },
  });
}

// Quitting from the menu, main.rs asks it to leave first ("farewell"): it plays a way of
// going, everything else put away, and then has the app quit (`quit_now`). main.rs goes
// anyway if that doesn't come.
let leaving = null;

function farewell() {
  if (leaving) return;
  // Out of sight, or tucked behind an edge where it would be cut off: it just goes.
  if (!shown || tucked()) return invoke("quit_now");
  cancelLife();
  closeMenu();
  if (chat) closeChat();
  clearToast();
  hush();
  document.body.classList.add("leaving");
  leaving = comeOrGo(LEAVE, new Date());
  render();
  // Each ends on an empty frame: by then there is nothing left to see.
  setTimeout(() => {
    sprite.removeAttribute("src");
    invoke("quit_now");
  }, durationOf(leaving));
}

// Its idle life: one scene after another (see LIFE in anims.js), resting in between.
let scene = null; // { kind, queue: [[slug, ms], ...] } while one is playing
let streak = { kind: null, n: 0 };
let recentScenes = [];
let nextSceneAt = 0;
let quirked = false;

/** Settle into a calm loop until the next scene is due. */
function rest(factor = 1) {
  const [lo, hi] = REST_SECONDS[config.liveliness];
  const pool = restPool().filter((slug) => slug !== idleBase);
  idleBase = pick(pool.length ? pool : restPool());
  nextSceneAt = now() + (lo + Math.random() * (hi - lo)) * 1000 * factor;
}

/** Draws the next scene: [kind, steps]. */
function pickScene(date) {
  const t = minutesOf(date);
  const slot = ROUTINE.find((x) => inRange(t, parseHM(x.from), parseHM(x.to)));
  const feels = MOODS[mood()];
  const tilt = (kind) => (slot.tilt[kind] ?? 1) * (feels?.tilt?.[kind] ?? 1);
  const pools = {
    ...LIFE,
    routine: slot.scenes,
    season: SEASONS[seasonOf(date)],
    oops: OOPS,
    mood: feels?.scenes,
    holiday: holidaysToday(date).flatMap((h) => h.anims.map((slug) => [slug])),
    surprise: [[pick(funSlugs)]], // anything goes
  };

  // Often carry on with what it was doing (another exercise, another costume)...
  let kind = streak.kind;
  const carryOn = LIFE[kind] && streak.n < STREAK_MAX && tilt(kind) > 0 && Math.random() < STREAK_CHANCE;
  if (!carryOn) {
    // ...otherwise draw by weight, for the time of day and whether anyone is around.
    const weights = {};
    for (const [k, w] of Object.entries(LIFE_WEIGHTS)) weights[k] = pools[k]?.length ? w[leftAlone ? 1 : 0] * tilt(k) : 0;
    kind = pick(weights);
  }
  streak = { kind, n: kind === streak.kind ? streak.n + 1 : 1 };

  const fresh = pools[kind].filter((steps) => !recentScenes.includes(steps));
  const steps = pick(fresh.length ? fresh : pools[kind]);
  recentScenes = [...recentScenes.slice(-2), steps];
  return [kind, steps];
}

function startScene(kind, steps) {
  const looped = steps.filter((step) => typeof step === "string").length;
  const [lo, hi] = SCENE_SECONDS;
  // A single animation on its own gets the short end of the range.
  const total = (lo + (Math.random() * (hi - lo)) / (looped > 1 ? 1 : 3)) * 1000;
  const each = Math.max(STEP_MIN_MS, total / looped);
  const queue = steps.map((step) => (typeof step === "string" ? [step, each] : [step[0], step[1] * durationOf(step[0])]));
  if (SCENE_INTRO[kind] && streak.n === 1) queue.unshift([SCENE_INTRO[kind], 0]);
  scene = { kind, queue };
  nextStep();
}

function nextStep() {
  const step = scene.queue.shift();
  if (step) {
    playOnce(step[0], { minMs: step[1], life: true, then: nextStep });
  } else {
    scene = null;
    rest();
  }
}

/** Drop the scene or quirk in progress. */
function cancelLife() {
  scene = null;
  clearTimeout(oneShotTimer);
  oneShot = null;
}

const firedNudges = new Set();

/** A new version downloaded (update.rs), put in once nothing is going on. */
let updateReady = null;
/** Between deciding to put it in and the installer starting. */
let updateGoing = false;

/**
 * Nothing going on that the installer would cut off, on this side: what `tick` calls calm
 * (no busy session, request, one-shot animation, drag or chat), no bubble but `own`, not
 * hidden (a full-screen game would get the installer's window), not quiet.
 */
function updateCalm(own = null) {
  return (
    config.autoUpdate && shown && !leader() && !perms.length && !claudeCard() && !oneShot && !dragging && !chat && (!toastText || toastText === own) && !quiet()
  );
}

async function installUpdate() {
  const version = updateReady;
  updateReady = null;
  updateGoing = true;
  const later = (ms) => {
    updateGoing = false;
    setTimeout(() => (updateReady ??= version), ms);
  };
  // The other side: no memory rewrite running or waiting, the settings window closed.
  if (!(await invoke("update_idle").catch(() => false))) return later(MIN);
  if (!updateCalm()) return later(0);
  const text = `要换上新版本 v${version} 啦，马上回来～`;
  toast(text, { ms: 4000 });
  setTimeout(async () => {
    // Something may have come up while it said so: then it waits for calm again.
    if (!updateCalm(text)) return later(0);
    try {
      await invoke("update_install", { auto: true });
      updateGoing = false; // doesn't get here when the installer starts: the pet quits
    } catch (e) {
      // Busy after all: soon again.
      if (e === "busy") return later(MIN);
      // The installer didn't start: a while later, if it is still downloaded. A download
      // that couldn't be read back is dropped (back to idle) and comes again with the next
      // check, which says it is ready.
      const s = await invoke("update_get").catch(() => null);
      if (s?.phase === "ready" && s.version === version) later(60 * MIN);
      else updateGoing = false;
    }
  }, 3000);
}

function tick() {
  const t = now();
  const d = new Date();
  memoryTick(t, d);

  tidySessions(t);

  // A coffee break now and then during long tasks.
  const lead = leader();
  if (lead && lead.turnStart && t > lead.nextBreak && (lead.state === "working" || lead.state === "thinking") && !perms.length && !quiet()) {
    lead.nextBreak = t + LONG_TASK_BREAK_MS;
    playOnce(pick(ANIMS.longTask), { force: true, minMs: 3000 });
  }

  tidyChat(t);

  const calm = !lead && !perms.length && !claudeCard() && !oneShot && !dragging && !chat;
  if (!calm) nextSceneAt = Math.max(nextSceneAt, t + CALM_AFTER_MS);
  if (updateReady && !updateGoing && updateCalm()) return installUpdate();
  const win = sleepWindowAt(d);
  if (asleep && !win) {
    wakeUp(d);
  } else if (!asleep && win && calm && t > awakeUntil) {
    fallAsleep(win);
  } else if (!asleep && !win && calm && !quiet()) {
    idleLife(t, d);
  }
  render();
}

let memDayNow = null;
let lateAt = 0;

/** Tells memory about a new day (the pet is around to see it), and about the user still
 *  at the computer in the small hours. */
function memoryTick(t, d) {
  if (!memOn()) return;
  const day = memDay();
  if (day !== memDayNow) {
    memDayNow = day;
    remember("day");
  }
  if (d.getHours() < 5 && !leftAlone && t - lateAt >= 10 * MIN) {
    lateAt = t;
    remember("late", `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`);
  }
}

// What it asks about by itself, at most this often.
const TOPICS_PER_DAY = 2;
const TOPIC_GAP_MS = 2 * 60 * MIN;
let topicsSaid = { day: null, n: 0, at: 0 };
let nextTopicTry = now() + 10 * MIN;

/** Counts a topic brought up, today's, for the next to keep its distance. */
function topicSaid() {
  const day = memDay();
  if (topicsSaid.day !== day) topicsSaid = { day, n: 0, at: 0 };
  topicsSaid.n++;
  topicsSaid.at = now();
}

/** What the pet does on its own while nothing is going on. */
function idleLife(t, d) {
  const today = d.toDateString();
  if (today !== greetedDay && !toastText) {
    greetedDay = today;
    const [holiday] = holidaysToday(d);
    if (holiday) return celebrate(holiday);
  }

  // A milestone reached while it was busy, asleep or chatting.
  if (celebrations.length && !toastText) {
    playOnce(pick(ANIMS.milestone), { minMs: 3500 });
    return toast(celebrations.shift(), { ms: 8000 });
  }

  if (!leftAlone && !toastText && t >= nextCardTry && config.weeklyCard && cardWeek(d) !== cardDone) {
    nextCardTry = t + 10 * MIN;
    // One thing a beat: a topic brought up in the same one would take the card's place.
    return weeklyCard(d);
  }

  // A milestone of the gallery's collection, cheered with the user there to see it.
  if (collectCheer && !leftAlone && !toastText) {
    const all = collectCheer >= allSlugs.length;
    playOnce(pick(all ? ANIMS.collectedAll : ANIMS.collected), { minMs: 3500 });
    toast(all ? "动画图鉴全部收集齐啦！每个样子你都见过了！" : `动画图鉴收集突破 ${collectCheer} 个啦～`, { ms: 8000 });
    invoke("collection_cheered", { milestone: collectCheer }).catch(() => {});
    collectCheer = 0;
    return;
  }

  if (!leftAlone && !toastText && t >= nextTopicTry && memOn() && config.memory.proactive) {
    nextTopicTry = t + 10 * MIN;
    const day = memDay();
    if (topicsSaid.day !== day) topicsSaid = { day, n: 0, at: 0 };
    if (topicsSaid.n < TOPICS_PER_DAY && t - topicsSaid.at >= TOPIC_GAP_MS) {
      bringUp(true).then((said) => said && topicSaid());
    }
  }

  const mins = minutesOf(d);
  for (const n of NUDGES) {
    const at = parseHM(n.at);
    const key = `${today}|${n.at}`;
    if (config.chatty && !toastText && !firedNudges.has(key) && mins >= at && mins < at + 10) {
      firedNudges.add(key);
      playOnce(pick(n.anims), { minMs: 3000 });
      return toast(n.say, { ms: 7000 });
    }
  }

  if (t < nextSceneAt) return;
  if (config.liveliness === 0) {
    rest();
  } else if (!quirked && !mood() && Math.random() < QUIRK_CHANCE) {
    quirked = true; // never two in a row
    rest(0.5);
    playOnce(pick(QUIRKS), { minMs: 1500, life: true });
  } else {
    quirked = false;
    startScene(...pickScene(d));
  }
}

// ---------------------------------------------------------------- what the user does

const cooldowns = {};
let lastAppCategory = null;
/** Seconds before switching back to the same kind of app gets a reaction again. */
const APP_COOLDOWN_S = 600;

function onUserEvent({ kind, detail }) {
  if (kind === "alone") {
    leftAlone = true;
    aloneSince = now();
    idleBase = pick(restPool());
    render();
  } else if (kind === "back") {
    onBack();
  } else if (kind === "claude-open") {
    claudeApp = true;
    claudeAppNews++;
    checkClaudeOpen();
    reactTo(kind, SYS_EVENTS[kind]);
  } else if (kind === "claude-quit") {
    claudeApp = false;
    claudeAppNews++;
    // Its sessions went with it, whether or not their SessionEnd made it out.
    for (const [id, s] of sessions) if (fromDesktop(s)) sessions.delete(id);
    if (speech && !sessions.has(speech.sid)) hush();
    reactTo(kind, SYS_EVENTS[kind]);
    render();
  } else if (kind === "app") {
    const category = Object.keys(APP_CATEGORIES).find((c) => APP_CATEGORIES[c].includes(detail)) || null;
    if (category && category !== lastAppCategory) reactTo(`app:${category}`, { anims: APP_ANIMS[category], cooldown: APP_COOLDOWN_S });
    lastAppCategory = category;
  } else {
    if (kind.startsWith("git-")) remember("git", kind.slice(4));
    reactTo(kind, SYS_EVENTS[kind]);
  }
}

function reactTo(key, def) {
  if (!def || asleep || quiet()) return;
  const t = now();
  if (t < (cooldowns[key] || 0)) return;
  cooldowns[key] = t + (def.cooldown || 20) * 1000;
  playOnce(pick(def.anims), { minMs: 2600 });
  // Not chatty, it only acts it out.
  if (def.say && config.chatty && !anyBusy()) toast(def.say);
}

/** The user touched the keyboard or mouse again after a while without. The pet has
 *  been getting on with its own life meanwhile, so it doesn't drop it to say hello. */
function onBack() {
  leftAlone = false;
  render();
}

// ---------------------------------------------------------------- labels


// ---------------------------------------------------------------- render

function desiredSlug() {
  const lead = leader();
  return pickSlug({
    anims: ANIMS,
    leaving,
    dragging,
    dragAnim,
    perms,
    tucked: tucked(),
    peekSlug,
    lead,
    oneShot,
    chat: Boolean(chat),
    chatSlug,
    patient: () => patient(lead),
    asleep,
    dreamSlug,
    sleepAnim,
    gazing: gazing(),
    gazeDir: gaze.dir,
    idleBase,
  });
}

function render() {
  checkClaudeOpen();
  // Its own life makes way as soon as Claude has something going on.
  if (oneShot?.life && (perms.length || anyBusy())) cancelLife();
  peekDrawn = peekState();
  const slug = desiredSlug();
  // Bubbles sit just above where this animation's drawing starts.
  const top = manifest[slug]?.top ?? 0;
  const topChanged = top !== contentTop;
  contentTop = top;
  document.documentElement.style.setProperty("--content-top", contentTop);
  // The room above changed with it: the chat may go back up, or down (the bubble is
  // looked at again in renderBubble). Above, it slides along and is laid out at the end.
  if (topChanged && chat && chatEl.classList.contains("below")) layoutChat();
  const restart = Boolean(oneShot?.fresh && slug === oneShot.slug);
  if (restart) oneShot.fresh = false;
  play(slug, restart);
  renderLabel();
  renderBubble();
  queueHitRects();
}

function renderLabel() {
  const lead = labelLead(perms);
  let text = "";
  if (dragging && peekPush) {
    text = "松手就躲到边上";
  } else if (lead) {
    // Under the name of the session at the top of its family, with how many of those
    // started from it are busy.
    const root = rootOf(lead);
    const forks = busyKin(root).length;
    text = `${sessionName(root)} · ${stateText(lead, perms)}${forks ? ` · 分支 ×${forks}` : ""}`;
  } else if (petHit.matches(":hover") && quiet()) {
    text = `安静中 · 还剩 ${Math.ceil((quietUntil - now()) / MIN)} 分钟`;
  } else if (petHit.matches(":hover")) {
    // What the pet is up to on its own, and how it feels.
    text = asleep ? (dreamSlug() ? "做梦中" : "睡觉中") : [manifest[currentSlug]?.zh, MOODS[mood()]?.label].filter(Boolean).join(" · ");
  }
  label.textContent = text;
  label.hidden = !text;
}

// ---------------------------------------------------------------- Claude plan usage

// How much of the Claude plan's 5-hour and weekly windows is used (quota.rs): two pixel
// bars by the status line, the details on hover. The desktop app's numbers come with no more
// than a guess at when they start over; the terminal's (through the status line relay) with
// the time itself.
const quotaEl = $("quota");
const quotaCard = $("quota-card");
let quota = { desktop: null, cli: null };
let quotaTimer = null;
/** The bars show only while Claude is open: the desktop app running (sysmon.rs), a
 *  Claude Code session still around, or the terminal's status line having sent numbers
 *  lately (it runs only while a terminal session is alive and replying, and needs no
 *  hooks). */
let claudeApp = false;
let claudeOpen = false;
/** Counts `claude-open` / `claude-quit`: an answer from `claude_running` that one of them
 *  overtook is out of date. */
let claudeAppNews = 0;

/** Looks again at whether Claude is open; redraws the bars when that changed. True when
 *  it redrew them. */
function checkClaudeOpen() {
  // Desktop sessions count too: the app may be running untracked (started after the pet
  // and never in front), and `claude-quit` takes its sessions away anyway.
  const cliFresh = Boolean(quota.cli) && now() - quota.cli.t < QUOTA_STALE_MS;
  const open = claudeApp || sessions.size > 0 || cliFresh;
  if (open === claudeOpen) return false;
  claudeOpen = open;
  renderQuota();
  return true;
}

/** Redraws the bars, after looking again at whether Claude is open. */
const refreshQuota = () => checkClaudeOpen() || renderQuota();

/** One window from both sources as of now (quota.js). */
const quotaWindow = (key) => mergeQuota(quota, key, now());
const quotaStale = (w) => staleAt(w, now());

function renderQuota() {
  clearTimeout(quotaTimer);
  const t = now();
  const wins = { five: quotaWindow("five"), week: quotaWindow("week") };
  const known = Object.values(wins).filter(Boolean);
  const newest = Math.max(0, ...known.map((w) => w.at));
  const on = Boolean(config?.quota) && claudeOpen && t - newest < QUOTA_HIDE_MS;
  quotaEl.hidden = !on;
  if (!on) {
    quotaCard.hidden = true;
  } else {
    for (const [key, w] of Object.entries(wins)) {
      const bar = quotaEl.querySelector(`.${key}`);
      // Ten pixels of 2 px with 1 px between; anything used shows at least one.
      bar.style.setProperty("--fill", `${w ? Math.ceil(w.pct / 10) * 3 : 0}px`);
      const look = quotaLook(w, t);
      for (const l of ["stale", "hot", "full"]) bar.classList.toggle(l, look === l);
    }
    const looks = known.map((w) => quotaLook(w, t));
    quotaEl.classList.toggle("stale", looks.every((l) => l === "stale"));
    const full = looks.includes("full");
    const near = full || looks.includes("hot");
    quotaEl.classList.toggle("near", near);
    // Past blue, a mark beside the bars says so too, whatever the colours do.
    const warn = quotaEl.querySelector(".warn");
    warn.hidden = !near;
    warn.classList.toggle("full", full);
    if (near && !warn.firstChild) warn.innerHTML = pix("bang");
    // What the bars show, in words, for a screen reader.
    const said = Object.entries(wins).map(([key, w]) => `${QUOTA_NAMES[key]} ${!w ? "还没有数据" : `${Math.round(w.pct)}%${w.over ? "（约已重置）" : quotaStale(w) ? "（可能已过时）" : ""}`}`);
    quotaEl.setAttribute("aria-label", `Claude 额度：${said.join("，")}${full ? "，快用完了" : near ? "，用了不少" : ""}`);
    if (!quotaCard.hidden) renderQuotaCard(wins);
    warnQuota(wins);
    // Looked at again when something changes by itself: numbers going stale, a window
    // starting over, the bars going away. No polling in between.
    // The terminal's numbers going stale may also mean Claude is no longer open.
    const next = known
      .flatMap((w) => [w.at + QUOTA_STALE_MS, w.resets || Infinity])
      .concat(newest + QUOTA_HIDE_MS, quota.cli ? quota.cli.t + QUOTA_STALE_MS : Infinity);
    const soonest = Math.min(...next.filter((x) => x > t));
    if (soonest < Infinity) quotaTimer = setTimeout(refreshQuota, Math.min(soonest - t + 500, 2 ** 31 - 1));
  }
  queueHitRects();
}

/** The details, over the bars while they are hovered: a card like the chat's (peek.js). */
function renderQuotaCard(wins) {
  const card = el("div", "paper");
  // Where the numbers on show came from: a window known to have started over shows none.
  const latest = Object.values(wins).filter((w) => w && !w.reset).sort((a, b) => b.at - a.at)[0];
  for (const [key, w] of Object.entries(wins)) {
    const row = el("div", "qrow");
    row.append(el("b", "", QUOTA_NAMES[key]), el("b", "qpct", w ? `${Math.round(w.pct)}%` : "–"));
    const bar = el("div", `qbar ${quotaLook(w, now())}`);
    const fill = el("i");
    // Twenty pixels of 8 px with 1 px between.
    fill.style.width = `${w ? Math.ceil(w.pct / 5) * 9 : 0}px`;
    bar.append(fill);
    // How long until it starts over, and at the other end the time it does.
    const when = el("div", "qsub");
    when.append(...resetText(w, now()).split(" · ").map((text) => el("span", "", text)));
    card.append(row, bar, when);
  }
  if (latest) {
    const from = latest.src === "cli" ? "终端" : "桌面版";
    const stale = quotaStale(latest);
    card.append(el("div", `qfoot${stale ? " stale" : ""}`, `${from} · ${agoText(latest.at, now())}${stale ? " · 可能不准了" : ""}`));
  }
  quotaCard.replaceChildren(card);
  placeQuotaCard();
}

/** Puts the card by the bars, which go along with the pet and the status label, and not in the
 *  middle of what shows of the window: near a side of the screen that is well off the pet. */
function placeQuotaCard() {
  if (quotaCard.hidden) return;
  const spot = cardSpot({
    at: quotaEl.getBoundingClientRect(),
    seen: { top: -Infinity, bottom: Infinity },
    off: edges,
    w: quotaCard.offsetWidth,
    h: quotaCard.offsetHeight,
    width: innerWidth,
    height: innerHeight,
  });
  if (spot) putCard(quotaCard, spot);
}

/** A gentle word when a window gets close to its limit (quota.js says when). */
function warnQuota(wins) {
  let was = {};
  try {
    was = JSON.parse(localStorage.getItem("quotaWarned")) || {};
  } catch {}
  // Quiet, it waits: told when the quiet ends (setQuiet).
  const { warned, changed, worst, text } = quotaWarning(wins, was, quiet(), now());
  if (worst) {
    if (!asleep) playOnce(pick(worst.level > 1 ? ANIMS.quotaOut : ANIMS.quotaNear), { force: true, minMs: 2500 });
    toast(text, { ms: 8000 });
  }
  if (changed) {
    try {
      localStorage.setItem("quotaWarned", JSON.stringify(warned));
    } catch {}
  }
}

let quotaHover = 0;
quotaEl.addEventListener("mouseenter", () => {
  // As with the chat's cards: not for a cursor on its way past.
  clearTimeout(quotaHover);
  quotaHover = setTimeout(() => {
    if (quotaEl.hidden) return;
    quotaCard.hidden = false;
    renderQuotaCard({ five: quotaWindow("five"), week: quotaWindow("week") });
  }, SHOW_MS);
});
quotaEl.addEventListener("mouseleave", () => {
  clearTimeout(quotaHover);
  quotaCard.hidden = true;
});

// ---------------------------------------------------------------- bubbles

let toastText = null;
let toastError = false;
let toastAction = null;
let toastTimer = null;
/** The weekly card, when the toast is one: { when, range, total, sub, tasks, seen }. */
let toastCard = null;
let bubbleKey = null;
/** What the hotkeys were last asked to be held for: "" none, "plain", or "always" too;
 *  null at first, so a reloaded page tells the backend even when it wants none. */
let hotkeysFor = null;
/** A request answers its hotkeys only once it has been on show this long: a second press
 *  meant for the one before, or one already on its way as it was answered elsewhere,
 *  doesn't answer one the user hasn't looked at. */
const HOTKEY_SETTLE_MS = 700;

/** `error`: something went wrong, marked so. */
function toast(text, { sticky = false, ms = TOAST_MS, onClick = null, card = null, error = false } = {}) {
  toastText = text;
  toastError = error;
  toastAction = onClick;
  toastCard = card;
  clearTimeout(toastTimer);
  if (!sticky) toastTimer = setTimeout(clearToast, ms);
  renderBubble();
  queueHitRects();
}

/** Shown at start when the hooks aren't in settings.json. Events reaching the pet say
 *  otherwise (hooks set up by hand, or in another settings file), so the first one
 *  takes it down and keeps it from coming, and the bubble is free for the work. */
const HOOKS_HINT = "还没连上 Claude Code，点这里去设置里安装联动～";
let heardFromClaude = false;

function heardClaude() {
  heardFromClaude = true;
  if (toastText === HOOKS_HINT) clearToast();
}

function clearToast() {
  clearTimeout(toastTimer);
  toastText = null;
  renderBubble();
  queueHitRects();
}

/** The line the permission bubble shows for a call's arguments. server.rs (`SHOWN_ARGS`,
 *  `CONTENT_ARGS`) sends only the one picked here, or the rest cut short. */
function summarize(input = {}) {
  if (input.command) return String(input.command);
  if (input.file_path) return String(input.file_path);
  if (input.notebook_path) return String(input.notebook_path);
  if (input.url) return String(input.url);
  if (input.query) return String(input.query);
  if (input.pattern) return String(input.pattern);
  // Anything else (MCP tools mostly): one "key: value" line per argument.
  const text = Object.entries(input)
    .map(([k, v]) => `${k}: ${typeof v === "string" ? v : JSON.stringify(v)}`)
    .join("\n");
  return text.length > 400 ? text.slice(0, 400) + "…" : text;
}

/** "mcp__github__create_pull_request" reads as "github · create_pull_request", without the
 *  prefixes claude.ai's and plugins' servers get; a server named by an id (a claude.ai
 *  connector's) leaves just the tool. The full name stays in the tooltip. */
function toolName(name = "") {
  const m = /^mcp__(.+?)__(.+)$/.exec(name);
  if (!m) return name;
  if (/^[0-9a-f]{8}-[0-9a-f]{4}-/i.test(m[1])) return m[2];
  return `${serverName(m[1])} · ${m[2]}`;
}

/** A plugin's server is "plugin_<plugin>_<server>". Plugin names are kebab-case, as Claude
 *  Code asks, so the plugin's ends at the first "_"; one with a "_" in it is allowed (with
 *  a warning), and leaves the rest of it in front of the server's, unless the server is
 *  named as the plugin is ("plugin_my_tool_my_tool"). */
function serverName(server) {
  server = server.replace(/^claude_ai_/, "");
  const plugin = /^plugin_(.+)$/.exec(server);
  if (!plugin) return server;
  const twice = /^(.+)_\1$/.exec(plugin[1]);
  return twice ? twice[1] : plugin[1].replace(/^[^_]+_/, "");
}

function suggestionText(sug) {
  if (sug.type === "addRules") {
    const r = (sug.rules || []).map((x) => (x.ruleContent ? `${x.toolName}(${x.ruleContent})` : x.toolName));
    return `以后自动允许：${r.join(", ")}`;
  }
  if (sug.type === "setMode") return `切换权限模式为 ${sug.mode}`;
  if (sug.type === "addDirectories") return `添加目录：${(sug.directories || []).join(", ")}`;
  return sug.type;
}

function renderBubble() {
  drawBubble();
  syncHotkeys();
  placeBubble();
  // Out from behind the edge for a bubble, or back in once it's gone.
  if (peekSide && peekState() !== peekDrawn) render();
}

/** The hotkeys are held only while the bubble shows a request (hotkeys.rs). */
function syncHotkeys() {
  // A question card has no allow / deny to give, so it holds no hotkeys.
  const req = shown && !perms[0]?.ask ? perms[0] : null;
  const want = !req ? "" : req.payload.permission_suggestions?.length ? "always" : "plain";
  if (want === hotkeysFor) return;
  hotkeysFor = want;
  invoke("permission_hotkeys", { on: Boolean(want), always: want === "always" });
}

/** A hotkey pressed: the request the bubble shows is answered as by its button, once it
 *  has been on show a moment (`HOTKEY_SETTLE_MS`). */
function onPermHotkey(action) {
  const req = perms[0];
  const sug = req?.payload.permission_suggestions?.[0];
  if (!req || !shown || bubble.hidden || req.ask || req.hotkeyed || (action === "always" && !sug)) return;
  // Not yet on show (undefined) counts as too soon too.
  if (!(performance.now() - req.shownAt >= HOTKEY_SETTLE_MS)) return;
  req.hotkeyed = true;
  // The button shows pressed for a moment first, so it's clear which answer went.
  bubble.querySelector(`.perm button[data-act="${action}"]`)?.classList.add("pressed");
  setTimeout(() => perms.includes(req) && decide(req, action, sug), 140);
}

/** A combo written the one way (`ctrl+shift+Y`) as hotkeys.rs `parse` takes it, or null for
 *  one it can't hold: no Ctrl, Alt or Win, a modifier it doesn't know or twice, or a key
 *  that isn't a letter, a digit or F1–F24. */
function comboOf(text) {
  const parts = text.split("+").map((x) => x.trim().toLowerCase());
  const key = parts.pop().toUpperCase();
  const mods = ["ctrl", "alt", "shift", "win"];
  if (parts.some((m, i) => !mods.includes(m) || parts.indexOf(m) !== i)) return null;
  if (!["ctrl", "alt", "win"].some((m) => parts.includes(m))) return null;
  if (!/^(?:[A-Z0-9]|F(?:[1-9]|1\d|2[0-4]))$/.test(key)) return null;
  return [...mods.filter((m) => parts.includes(m)), key].join("+");
}

/** The hotkey for `action` (config.hotkeys), as the backend holds it: none while they are
 *  off, for a combo it can't hold, nor for one an action before it already has (hotkeys.rs,
 *  `combos`). */
function hotkeyOf(action) {
  const keys = config.hotkeys;
  if (!keys?.enabled || !keys[action]) return "";
  const combo = comboOf(keys[action]);
  if (!combo) return "";
  const order = ["allow", "deny", "always"];
  const twin = order.slice(0, order.indexOf(action)).some((a) => keys[a] && comboOf(keys[a]) === combo);
  return twin ? "" : keys[action];
}

/** The first few requests show their hotkeys on the buttons, as little key caps; after
 *  that only the buttons' tooltips do. Counted across restarts. */
const HOTKEY_CAPS_FOR = 10;

function capsShown() {
  try {
    return Number(localStorage.getItem("hotkeyCaps")) || 0;
  } catch {
    return HOTKEY_CAPS_FOR;
  }
}

/** Marks a button with its action, for a hotkey press to show it pressed, and with its
 *  hotkey, if it has one: as a key cap while `caps`, else in the tooltip. */
function keyCap(b, action, caps) {
  b.dataset.act = action;
  const combo = hotkeyOf(action);
  if (!combo) return;
  b.title = [b.title, `快捷键 ${combo}`].filter(Boolean).join("\n");
  if (caps) b.append(el("kbd", "", combo));
}

function drawBubble() {
  renderDot();
  // The chat gives way to a permission request, or to where to open Claude, and otherwise has the space to itself.
  const claude = perms.length ? null : claudeCard();
  chatEl.classList.toggle("away", perms.length > 0 || Boolean(claude));
  if (claude) return drawClaude(claude);
  if ((chat || msgs.size) && !perms.length) {
    bubbleKey = null;
    bubble.hidden = true;
    bubble.innerHTML = "";
    return;
  }
  bubble.classList.toggle("leaving", Boolean((speech?.leaving || folding) && !perms.length && !toastText));
  if (perms.length) {
    const req = perms[0];
    if (shown && req.shownAt === undefined) req.shownAt = performance.now();
    if (req.ask) return drawAsk(req);
    // Whether this one shows the hotkeys on its buttons: decided once, the first time it is
    // seen, and before the key, so that coming in while the pet was hidden it gets them
    // once shown, and in sight it isn't drawn twice.
    if (req.caps === undefined && shown) {
      req.caps = ["allow", "deny"].some(hotkeyOf) && capsShown() < HOTKEY_CAPS_FOR;
      if (req.caps) {
        try {
          localStorage.setItem("hotkeyCaps", String(capsShown() + 1));
        } catch {}
      }
    }
    const key = `perm-${req.id}-${perms.length}-${req.caps}`;
    if (bubbleKey === key) return;
    bubbleKey = key;
    const p = req.payload;
    const s = sessions.get(p.session_id) || { entry: p._entry, cwd: p.cwd, title: p._title };
    const sug = (p.permission_suggestions || [])[0];
    bubble.innerHTML = "";
    const card = el("div", "perm");
    const who = el("div", "who", sessionName(s));
    who.title = sessionName(s);
    const what = el("div", "what", `想用 ${toolName(p.tool_name)}，可以吗？`);
    what.title = p.tool_name;
    card.append(who, what);
    const args = summarize(p.tool_input);
    if (args) card.append(el("pre", "", args));
    // Handing it back to Claude on the left, as on a question card; above the buttons
    // when they have key caps and there is no room for it beside them.
    const actions = el("div", req.caps ? "actions caps" : "actions");
    const answers = el("span", "answers");
    const side = el("span", "side");
    const pass = button("回 Claude 里处理", "link", () => decide(req, "pass"));
    pass.title = "气泡收起，在 Claude Code 里照常作答";
    side.append(pass);
    if (perms.length > 1) side.append(el("span", "", `还有 ${perms.length - 1} 个在排队`));
    const deny = button("拒绝", "deny", () => decide(req, "deny"));
    keyCap(deny, "deny", req.caps);
    answers.append(deny);
    if (sug) {
      const b = button("总是允许", "", () => decide(req, "always", sug));
      b.title = suggestionText(sug);
      keyCap(b, "always", req.caps);
      answers.append(b);
    }
    const allow = button("允许", "allow", () => decide(req, "allow"));
    keyCap(allow, "allow", req.caps);
    answers.append(allow);
    actions.append(side, answers);
    card.append(actions);
    bubble.append(card);
    bubble.hidden = false;
    return;
  }
  if (toastText) {
    if (bubbleKey === `toast-${toastText}`) return;
    bubbleKey = `toast-${toastText}`;
    bubble.innerHTML = "";
    const t = toastCard ? weeklyCardEl(toastCard) : el("div", toastError ? "toast error" : "toast", toastText);
    t.onclick = () => {
      toastAction?.();
      clearToast();
    };
    bubble.append(t);
    bubble.hidden = false;
    return;
  }
  if (speech && !folded && !tucked() && !quiet()) {
    // Whose words, when more than one session is going.
    const s = sessions.get(speech.sid);
    const busy = [...sessions.values()].filter((x) => x.state !== "idle" && x !== s).length;
    const who = s && busy ? sessionName(s) : "";
    const key = `speech-${speech.sid}-${speech.done}-${who}-${speech.text}`;
    if (bubbleKey === key) return;
    bubbleKey = key;
    bubble.innerHTML = "";
    const card = el("div", speech.done ? "speech done" : "speech");
    if (who) card.append(el("div", "who", who));
    const line = el("div", "line");
    const text = el("span", "text", speech.text);
    text.title = speech.text;
    line.append(text);
    if (speech.done) {
      const tick = el("span", "tick");
      tick.role = "img";
      tick.ariaLabel = "完成";
      tick.innerHTML = pix("tick");
      line.append(tick);
    }
    card.append(line);
    // Into the dot by the status line, which brings them back.
    const close = el("button", "fold");
    close.title = "收起到小圆点";
    close.setAttribute("aria-label", close.title);
    close.onclick = (e) => {
      e.stopPropagation();
      fold();
    };
    card.append(close);
    // Words of a turn still going stay up when clicked; only the session comes forward.
    const sid = speech.sid;
    card.onclick = speech.done ? followSpeech : () => goTo(sessions.get(sid));
    card.classList.toggle("go", Boolean(speech.done || (s && fromDesktop(s))));
    bubble.append(card);
    bubble.hidden = false;
    return;
  }
  bubbleKey = null;
  bubble.hidden = true;
  bubble.innerHTML = "";
}

// Whether to open Claude, which doesn't run, and where, when that is up to the user
// (handoff.rs): for answer `id` of the chat, with the work it hands over if there is any
// (`task`), or, with no id, for the menu's "打开 Claude". `ends`: those it may be.
let claudeAsk = null;
let claudeAskTimer = null;
/** Asks so far, for each to draw its own card even when one follows another with the same id. */
let claudeAsks = 0;
/** The menu's card goes by itself after this long. */
const CLAUDE_ASK_MS = 60 * 1000;

/** The card to show for it; none once the chat has gone on without an answer, or closed. */
const claudeCard = () => (claudeAsk && (claudeAsk.id === undefined || chat?.req === claudeAsk.id) ? claudeAsk : null);

function askClaude(ask) {
  claudeAsk = { ...ask, n: ++claudeAsks };
  clearTimeout(claudeAskTimer);
  if (ask.id === undefined) {
    playOnce(ANIMS.chatAsk[0], { force: true, minMs: 2500 });
    const asked = claudeAsk;
    claudeAskTimer = setTimeout(() => claudeAsk === asked && answerClaude(asked, null, false), CLAUDE_ASK_MS);
  }
  render();
}

/** `end`: where; null for not now. `remember`: there from now on, without asking. */
function answerClaude(ask, end, remember) {
  if (claudeAsk !== ask) return;
  claudeAsk = null;
  clearTimeout(claudeAskTimer);
  invoke("claude_answer", { id: ask.id ?? null, end, remember });
  render();
}

function drawClaude(ask) {
  const key = `claude-${ask.id ?? "menu"}-${ask.n}`;
  if (bubbleKey === key) return;
  bubbleKey = key;
  bubble.innerHTML = "";
  bubble.classList.remove("leaving");
  const both = ask.ends.length > 1;
  const card = el("div", "perm claude");
  if (ask.task) card.append(el("div", "who", "这件事要交给 Claude Code"));
  // `check`: the chat read a page or a file, which may have put the task in its mouth.
  const one = ask.ends[0] === "cli" ? "Claude 没开着，在终端里打开 Claude Code 吗？" : "Claude 没开着，打开它吗？";
  const what = ask.check ? "这次聊天读过网页、文件或屏幕，交过去之前先看一眼任务" : both ? "Claude 没开着，打开哪一个？" : one;
  card.append(el("div", "what", what));
  if (ask.task) card.append(el("pre", "", ask.task));
  const keep = el("label", "keep");
  const box = document.createElement("input");
  box.type = "checkbox";
  keep.append(box, "记住选的这个，下次只问要不要打开");
  const actions = el("div", "actions");
  actions.append(button("先不了", "deny", () => answerClaude(ask, null, false)));
  // The desktop app last, where the hand goes first.
  for (const end of [...ask.ends].reverse()) {
    actions.append(button(both ? END_NAMES[end] : "打开", end === ask.ends[0] ? "allow" : "", () => answerClaude(ask, end, both && box.checked)));
  }
  // Only which of them is there to remember: whether to open it is asked each time.
  if (both) card.append(keep);
  card.append(actions);
  bubble.append(card);
  bubble.hidden = false;
}

/** The weekly card: how many tasks, the latest finish, and a little bar for each day,
 *  Monday to Sunday. A day the pet wasn't running shows as a dotted stub, a day with
 *  nothing done as a flat one. */
function weeklyCardEl(card) {
  const box = el("div", "toast weekly");
  const head = el("div", "head");
  head.append(el("span", "tag", `${card.when}小结`), el("span", "range", card.range));
  const big = el("div", "big");
  big.append(`${card.when}一起搞定了 `, el("b", "", String(card.total)), " 个任务");
  const bars = el("div", "bars");
  const top = Math.max(...card.tasks, 1);
  card.tasks.forEach((n, i) => {
    const col = el("div", card.seen[i] ? (n ? "bar" : "bar zero") : "bar none");
    // In whole steps of a pixel grid.
    col.style.setProperty("--h", n ? Math.max(1, Math.round((n / top) * 6)) : 0);
    col.title = card.seen[i] ? `${n} 个` : "没开着";
    col.append(el("i"), el("span", "", "一二三四五六日"[i]));
    bars.append(col);
  });
  const foot = el("div", "foot");
  foot.append(el("span", "", card.sub), el("span", "more", "看看 ›"));
  box.append(head, big, bars, foot);
  return box;
}

function button(text, cls, onClick) {
  const b = el("button", cls, text);
  b.onclick = onClick;
  return b;
}

function removePerm(id) {
  const i = perms.findIndex((x) => x.id === id);
  if (i >= 0) perms.splice(i, 1);
}

async function decide(req, kind, suggestion) {
  let body = "";
  if (kind !== "pass") {
    const decision =
      kind === "deny"
        ? { behavior: "deny", message: "The user denied this from the Clawd desktop pet." }
        : { behavior: "allow", ...(kind === "always" && suggestion ? { updatedPermissions: [suggestion] } : {}) };
    body = JSON.stringify({ hookSpecificOutput: { hookEventName: "PermissionRequest", decision } });
  }
  removePerm(req.id);
  if (kind !== "pass") recap("approval");
  const s = sessions.get(req.payload.session_id);
  // A question handed back is still waiting for its answer, there.
  if (s && s.state === "waiting" && !(kind === "pass" && req.ask)) s.state = "working";
  await invoke("resolve_permission", { id: req.id, body });
  if (kind === "deny") playOnce(pick(ANIMS.denied), { force: true, minMs: 1800 });
  else if (kind !== "pass") playOnce(pick(ANIMS.allowed), { force: true, minMs: 1200 });
  render();
}

// ---------------------------------------------------------------- questions

// AskUserQuestion, answered in the bubble: one page per question. A choice question has
// its options plus a box to write one's own answer; with `kind` "text" or "number" there
// is only the box. The public AskUserQuestion docs have only question / header / options /
// multiSelect: `kind`, `title`, `unit`, `placeholder`, `min` / `max` / `step` and
// `defaultValue` are read in case a newer Claude Code sends such forms, and haven't been
// checked against one.

const ASK_KINDS = [undefined, "choice", "text", "number"];

/** What has been answered so far, for a request the bubble can show; null otherwise. */
function askState(p) {
  const qs = p.tool_input?.questions;
  const fits = (q) => q && typeof q.question === "string" && ASK_KINDS.includes(q.kind) && (Array.isArray(q.options) || isTyped(q));
  if (!Array.isArray(qs) || !qs.length || !qs.every(fits)) return null;
  return {
    page: 0,
    anim: pick(ANIMS.asking),
    picks: qs.map(() => new Set()), // indexes of the options picked
    // Only a default the question gives is filled in: the smallest number allowed would
    // count as answered without the user having looked.
    text: qs.map((q) => (q.kind === "number" ? String(q.defaultValue ?? "") : "")),
    // Whether one's own answer counts, for a choice question.
    own: qs.map(() => false),
  };
}

const isTyped = (q) => q.kind === "text" || q.kind === "number";

/** The answer to question `i` as Claude Code takes it (a label, the text written, or
 *  for multi-select the labels joined with commas, which every version reads), or null
 *  while there is none. */
function askAnswer(q, a, i) {
  const text = a.text[i].trim();
  if (q.kind === "number") {
    const n = Number(text);
    return text && Number.isFinite(n) && !(n < q.min) && !(n > q.max) ? text : null;
  }
  if (q.kind === "text") return text || null;
  const picked = q.options.filter((_, j) => a.picks[i].has(j)).map((o) => String(o.label));
  if (a.own[i] && text) picked.push(text);
  if (!picked.length) return null;
  return q.multiSelect ? picked.join(", ") : picked[0];
}

function drawAsk(req) {
  const a = req.ask;
  const p = req.payload;
  const qs = p.tool_input.questions;
  const key = `ask-${req.id}-${a.page}`;
  // Another request joining the queue only changes the count, in place: drawing the card
  // again would lose the caret and break off what an input method is composing.
  const queued = perms.length > 1 ? `还有 ${perms.length - 1} 个在排队` : "";
  if (bubbleKey === key) {
    const line = bubble.querySelector(".ask .queued");
    if (line && line.textContent !== queued) {
      line.textContent = queued;
      queueHitRects();
    }
    return;
  }
  // Drawn again while typing (another request joined the queue): the box keeps the focus.
  const typing = document.activeElement?.closest?.("#bubble input");
  bubbleKey = key;
  const s = sessions.get(p.session_id) || { entry: p._entry, cwd: p.cwd, title: p._title };
  const i = a.page;
  const q = qs[i];
  const last = i === qs.length - 1;

  bubble.innerHTML = "";
  const card = el("div", "perm ask");
  const top = el("div", "top");
  top.append(el("span", "chip", q.header || "提问"));
  const who = el("span", "who", sessionName(s));
  who.title = sessionName(s);
  top.append(who);
  const steps = el("span", "steps");
  if (qs.length > 1) {
    qs.forEach((_, j) => {
      const dotEl = el("button", j === i ? "now" : "");
      dotEl.title = `第 ${j + 1} 题`;
      dotEl.onclick = () => askGo(req, j);
      steps.append(dotEl);
    });
  }
  top.append(steps);
  card.append(top);
  if (p.tool_input.title) card.append(el("div", "hint", p.tool_input.title));
  card.append(el("div", "what", q.question));
  if (q.description) card.append(el("div", "hint", q.description));
  if (q.multiSelect && !isTyped(q)) card.append(el("div", "hint", "可多选"));

  const list = el("div", "opts");
  const rows = [];
  if (!isTyped(q)) {
    q.options.forEach((o, j) => {
      const b = el("button", "opt");
      b.append(el("span", q.multiSelect ? "mark multi" : "mark"));
      const txt = el("span", "txt");
      txt.append(el("span", "label", String(o.label)));
      if (o.description) {
        const d = el("span", "desc", String(o.description));
        d.title = String(o.description);
        txt.append(d);
      }
      b.append(txt);
      b.onclick = () => {
        if (q.multiSelect) {
          if (!a.picks[i].delete(j)) a.picks[i].add(j);
        } else {
          a.picks[i] = new Set([j]);
          a.own[i] = false;
        }
        sync();
        // One pick answers it: on to the next question, after a moment to see it ticked.
        if (!q.multiSelect && !last) setTimeout(() => perms[0] === req && a.page === i && askGo(req, i + 1), 260);
      };
      rows.push([b, () => a.picks[i].has(j)]);
      list.append(b);
    });
  }
  const own = el("label", isTyped(q) ? "opt own typed" : "opt own");
  const ownMark = el("span", q.multiSelect ? "mark multi" : "mark");
  if (!isTyped(q)) {
    own.append(ownMark);
    ownMark.onclick = (e) => {
      // Ticks or unticks one's own answer; the box itself is clicked to write in it.
      e.preventDefault();
      a.own[i] = !a.own[i];
      if (a.own[i] && !q.multiSelect) a.picks[i].clear();
      sync();
      if (a.own[i]) input.focus();
    };
    rows.push([own, () => a.own[i]]);
  }
  const input = el("input");
  input.type = q.kind === "number" ? "number" : "text";
  input.spellcheck = false;
  input.value = a.text[i];
  input.placeholder = q.kind === "text" ? q.placeholder || "写下你的回答…" : q.kind === "number" ? q.placeholder || "填一个数" : "其他：自己写…";
  if (q.kind === "number") {
    for (const k of ["min", "max", "step"]) if (q[k] !== undefined) input[k] = q[k];
  }
  // The pet's window has to take the keyboard to be typed into.
  own.addEventListener("pointerdown", () => invoke("chat_focus"));
  input.addEventListener("input", () => {
    a.text[i] = input.value;
    if (!isTyped(q)) {
      a.own[i] = input.value.trim() !== "";
      if (a.own[i] && !q.multiSelect) a.picks[i].clear();
    }
    sync();
  });
  input.addEventListener("keydown", (e) => {
    // Not for the chat's keys (Esc there closes the chat).
    e.stopPropagation();
    if (e.key === "Enter" && !e.isComposing && !next.disabled) next.click();
    else if (e.key === "Escape") input.blur();
  });
  own.append(input);
  if (q.kind === "number") {
    const range = [q.min, q.max].every((v) => v !== undefined) ? `${q.min}–${q.max}` : "";
    own.append(el("span", "unit", [q.unit, range && `（${range}）`].filter(Boolean).join(" ")));
  }
  // One's own answer stays under the options, however many of them scroll.
  if (!isTyped(q)) card.append(list);
  card.append(own);

  // Handing it back to Claude on the left, so the buttons stay where they are.
  const actions = el("div", "actions");
  const side = el("span", "side");
  const pass = button("回 Claude 里回答", "link", () => decide(req, "pass"));
  pass.title = "问题卡收起，在 Claude Code 里照常回答";
  side.append(pass);
  side.append(el("span", "queued", queued));
  actions.append(side);
  if (i > 0) actions.append(button("上一题", "back", () => askGo(req, i - 1)));
  const next = button(last ? "提交" : "下一题", "allow", () => (last ? askSubmit(req) : askGo(req, i + 1)));
  actions.append(next);
  card.append(actions);

  /** Shows what is picked, which questions have an answer, and whether to go on. */
  function sync() {
    for (const [row, on] of rows) row.classList.toggle("on", on());
    [...steps.children].forEach((d, j) => d.classList.toggle("done", askAnswer(qs[j], a, j) !== null));
    next.disabled = askAnswer(q, a, i) === null;
    // The option picked shows all of its description, which may make the bubble taller.
    queueHitRects();
  }
  sync();
  bubble.append(card);
  bubble.hidden = false;
  if (typing || (isTyped(q) && document.hasFocus())) input.focus({ preventScroll: true });
}

function askGo(req, page) {
  req.ask.page = page;
  renderBubble();
  queueHitRects();
}

/** Sends the answers: the call's input as it was asked, with `answers` keyed by each
 *  question's text. A question still without one is shown instead. */
async function askSubmit(req) {
  const a = req.ask;
  const qs = req.payload.tool_input.questions;
  const answers = {};
  for (let i = 0; i < qs.length; i++) {
    const answer = askAnswer(qs[i], a, i);
    if (answer === null) return askGo(req, i);
    answers[qs[i].question] = answer;
  }
  const decision = { behavior: "allow", updatedInput: { ...req.payload.tool_input, answers } };
  const body = JSON.stringify({ hookSpecificOutput: { hookEventName: "PermissionRequest", decision } });
  removePerm(req.id);
  const s = sessions.get(req.payload.session_id);
  if (s && s.state === "waiting") s.state = "working";
  await invoke("resolve_permission", { id: req.id, body });
  playOnce(pick(ANIMS.answered), { force: true, minMs: 1500 });
  render();
}

// ---------------------------------------------------------------- hit testing

let hitQueued = false;
let hitSent = "";
/** The last `set_hit_rects`, for `set_peek` to wait on. */
let hitDone = Promise.resolve();
function queueHitRects() {
  if (hitQueued) return;
  hitQueued = true;
  requestAnimationFrame(() => {
    hitQueued = false;
    const tellPeek = syncPeek();
    const rects = [petHit, bubble, label, dot, quotaEl, menuEl]
      .filter((e) => !e.hidden)
      .map((e) => e.getBoundingClientRect())
      .concat(chatRects())
      .filter((r) => r.width > 0)
      .map((r) => [r.x, r.y, r.width, r.height].map(Math.round));
    // Asked for on every render; told to the backend only when something moved. The
    // pet itself is told apart too: the backend keeps it on the screen.
    const r = petHit.getBoundingClientRect();
    const body = [r.x, r.y, r.width, r.height].map(Math.round);
    const key = `${rects.join()}|${body}`;
    if (key !== hitSent) {
      hitSent = key;
      hitDone = invoke("set_hit_rects", { rects, body }).catch(() => {});
    }
    // Where to cut the pet goes after where its body is: the backend can't tell if it
    // may tuck in there without knowing that (on the first report after a restart).
    // Always after the last report, so that the cuts go out in the order they were made.
    if (tellPeek) hitDone.then(tellPeek);
  });
}

// ---------------------------------------------------------------- screen edges

// The window is wider than the pet, and with the pet against a side of the screen part
// of it is off screen (edges.rs keeps the pet itself on). The bubbles and the status
// line stay in the part that shows, at their full width (the window is wide enough for
// that): over and under the pet where there is room, against the edge where not, while
// the pet itself can go on up to the edge.
let edges = { left: 0, top: 0, right: 0, bottom: 0 };

/** Room under the pet (px) the quota bars and a readable label need side by side. */
const QUOTA_ROOM = 220;
const statusEl = $("status");

function onEdges(e) {
  edges = e;
  const root = document.documentElement.style;
  for (const side of ["left", "top", "right", "bottom"]) root.setProperty(`--off-${side}`, `${e[side]}px`);
  // Tucked behind an edge, what shows of the window can be too narrow for both: the
  // label gets the room and the bars step aside.
  document.body.classList.toggle("tight", innerWidth - 16 - e.left - e.right < QUOTA_ROOM);
  // How much of the screen there is for a bubble may have changed.
  roomAsked = null;
  placeStatus();
  placeBubble();
  placeMenu();
  fitChat();
  queueHitRects();
}

/** The status line centred under the pet, or as near that as the screen allows. */
function placeStatus() {
  const w = statusEl.offsetWidth;
  statusEl.style.left = `${clamp(innerWidth / 2 - w / 2, 8 + edges.left, innerWidth - 8 - edges.right - w)}px`;
  placeQuotaCard();
}
new ResizeObserver(placeStatus).observe(statusEl);
// A new size changes the window's width (main.rs) but not the label's, and in the
// middle of the screen no new edges come.
window.addEventListener("resize", placeStatus);

// ---------------------------------------------------------------- above or below

// The window has as much room for bubbles under the pet's status line as above the pet
// (main.rs). Bubbles and the chat go above, as long as the part of the window on screen
// there holds them; up near the top of the screen, where it doesn't, they go below
// instead, if there is more room there, their tails pointing up at the pet.

/** The status line's room under the pet, and how far under that the room for bubbles
 *  starts (as style.css: --label-space, #bubble-area.below). */
const LABEL_SPACE = 44;
const BELOW_GAP = 8;
/** Back up only with this much room to spare, so that what changes in a bubble, or the
 *  animation under it, doesn't send it to and fro. */
const FLIP_SLACK = 40;
/** The pet's size and how far down its drawing the current animation starts, as
 *  style.css has them (--size, --content-top). */
let petSize = 200;
let contentTop = 0;

/** How high the chat gets with `room` px for bubbles, all of it on screen: above the drawing, or
 *  `below`. */
const chatHeight = (room, below) => (below ? room - BELOW_GAP - 6 : room + petSize * contentTop - 16 - 6);

/** How much of the room for bubbles is on screen: above the drawing, and below. */
function rooms() {
  const below = (innerHeight - petSize - LABEL_SPACE) / 2;
  return {
    above: innerHeight - below - LABEL_SPACE - petSize * (1 - contentTop) - 16 - 6 - edges.top,
    below: below - BELOW_GAP - 6 - edges.bottom,
  };
}

/** Puts `el` (#bubble-area, #chat) above or below for something `need` px tall: below
 *  if it doesn't fit above and there is more room below. Without sliding across the pet
 *  on the way. */
function pickSide(el, need) {
  const was = el.classList.contains("below");
  const room = rooms();
  const below = need > room.above - (was ? FLIP_SLACK : 0) && room.below > room.above;
  if (below === was) return;
  el.style.transition = "none";
  el.classList.toggle("below", below);
  void el.offsetWidth;
  el.style.transition = "";
}

// A bubble taller than the room for it (a long question, a long command) is shown whole:
// the room grows for it, above the pet and under its status line alike, and goes back
// once it's gone. The page says how much room there is to be; how much the room grows by, in
// what steps and up to where, is for main.rs (`set_bubble_need`), which knows the room and
// where the screen ends. The pet stays where it is.
//
// The chat's replies get bigger boxes as they go (chat.js), but the room for those is there
// from the start (`set_chat_room`): the pet and the chat jump for a moment as the window grows.

/** Above the pet the bubble's tail and margins take this much, and the drawing may start
 *  at the sprite's top. */
const BUBBLE_MARGIN = 22;
/** The room last asked for, so as not to ask again for the same; null after the window
 *  changed (a new size or config, a move near an edge), when the answer may be another. */
let roomAsked = null;
/** The room for the chat last told of. */
let chatRoomTold = "";

function growRoom() {
  // Not while it's dragged: the system's move loop goes by the window's rect as it was,
  // and the most room there is changes with where the pet is (`onDragEnd` asks again).
  if (dragging) return;
  // Another only on another screen.
  const { high, wide } = chatRoom();
  if (`${high}x${wide}` !== chatRoomTold) {
    chatRoomTold = `${high}x${wide}`;
    invoke("set_chat_room", { high: high + BUBBLE_MARGIN, wide });
  }
  const px = bubble.hidden ? 0 : Math.ceil(bubbleHeight() + BUBBLE_MARGIN);
  if (px === roomAsked) return;
  roomAsked = px;
  invoke("set_bubble_need", { px });
}

/** The bubble's height with all it has in it, however little room it has now. */
function bubbleHeight() {
  bubble.style.maxHeight = "none";
  const h = bubble.offsetHeight;
  bubble.style.maxHeight = "";
  return h;
}

/** Keeps the bubble over the pet as far as the room on screen allows, its tail where it
 *  would be on a bubble right over the pet, clear of the rounded corners. */
function placeBubble() {
  growRoom();
  if (bubble.hidden) return;
  const area = bubble.parentElement;
  pickSide(area, bubbleHeight());
  // Layout sizes, which the pop and shrink animations don't scale. Unshifted, the
  // bubble sits in the middle of its area.
  const w = bubble.offsetWidth;
  const over = innerWidth / 2 - area.offsetLeft - w / 2;
  const left = clamp(over, 0, area.clientWidth - w);
  bubble.style.setProperty("--shift", `${left - (area.clientWidth - w) / 2}px`);
  // From the padding box's left, as the tail is placed.
  bubble.style.setProperty("--tail-x", `${clamp(over + w - 42 - left, 24, w - 28)}px`);
}

// What is in the bubble changes its height (an option picked, a line queued), and the
// window catches up with the room asked for later.
new ResizeObserver(() => placeBubble()).observe(bubble);
window.addEventListener("resize", () => {
  roomAsked = null;
  placeBubble();
});

// ---------------------------------------------------------------- eye-follow

// Resting, once the cursor has stayed close by (gaze.rs) for a while, it follows the
// cursor with its eyes, and a moment after the cursor has gone it goes back to what it
// rested with. Only ever instead of resting: anything else it does comes first.
const GAZE_DELAY_MS = 3000;
const GAZE_LINGER_MS = 1500;
let gaze = { dir: 0, near: false };
let nearSince = 0;
let gazeUntil = 0;
let gazeTimer = null;

function onGaze(g) {
  if (!g.near && peekHover) {
    // The cursor is well away, so not on the pet, whether or not the page saw it leave.
    clearTimeout(peekLeaveTimer);
    peekHover = false;
  }
  if (g.near) {
    // Coming close starts the count, unless it is still looking (back within the
    // linger): then it keeps looking.
    if (!gaze.near && !gazing()) {
      nearSince = now();
      clearTimeout(gazeTimer);
      gazeTimer = setTimeout(render, GAZE_DELAY_MS);
    }
    gaze = g;
  } else if (gaze.near) {
    const was = gazing();
    gaze = { dir: gaze.dir, near: false };
    clearTimeout(gazeTimer);
    if (was) {
      gazeUntil = now() + GAZE_LINGER_MS;
      setTimeout(render, GAZE_LINGER_MS);
    }
  }
  render();
}

const gazing = () => (gaze.near && now() - nearSince >= GAZE_DELAY_MS) || now() < gazeUntil;

// ---------------------------------------------------------------- edge peek

// The pet can tuck itself behind the left or right side of the screen and peek out
// (edges.rs): from the menu, or dropped after being dragged hard against that side.
// The screen's edge then cuts it PEEK_CUT columns (of 40) in from the side facing in;
// with the cursor on it, it slides out a little and waves. For a bubble or the chat it
// comes all the way out, and tucks back in once they are gone. A click, the menu or
// dragging it away brings it out for good.
const PEEK_CUT = { tucked: 22, hover: 26 };
const PEEK_HOVER_LEAVE_MS = 600;
let peekSide = null; // "left" | "right"
let peekHover = false;
let peekPush = null; // the side it is being dragged hard against
let peekSent = "";
let peekDrawn = null;
let peekLeaveTimer = null;

/** All the way out for anything in a bubble, and while it's held. */
const peekOut = () => Boolean(perms.length || claudeCard() || toastText || (speech?.done && !folded) || chat || msgs.size || dragging || !menuEl.hidden);

/** "tucked" | "hover" | "out", or null when not peeking. */
function peekState() {
  if (!peekSide) return null;
  // The cursor must also be near by gaze.rs: a quick flick away can turn the window
  // click-through before the page sees the mouse leave. onGaze clears a stale hover
  // once the cursor is far; this only covers the moment before that.
  return peekOut() ? "out" : peekHover && gaze.near && !asleep ? "hover" : "tucked";
}

const tucked = () => Boolean(peekSide) && !peekOut();

function peekSlug() {
  const [rest, hi, sleep] = ANIMS.peek[peekSide];
  return asleep ? sleep : peekState() === "hover" ? hi : rest;
}

/** Where the screen's edge is to cut the window, in px from its left. */
function peekCut(state) {
  if (state === "out") {
    const body = petHit.getBoundingClientRect();
    return peekSide === "right" ? body.right : body.left;
  }
  const box = sprite.getBoundingClientRect();
  const show = (PEEK_CUT[state] / 40) * box.width;
  return peekSide === "right" ? box.left + show : box.right - show;
}

/** Lays the page out for peeking, and gives back what tells the backend where to cut
 *  the pet, when that changed (from queueHitRects, which sends it after the body). */
function syncPeek() {
  const state = peekState();
  if (!peekSide) return null;
  const side = peekSide;
  const cut = Math.round(peekCut(state));
  const key = `${side}|${cut}`;
  if (key === peekSent) return null;
  peekSent = key;
  return () => {
    // Out of peeking (a click, the menu, a drag) or cut elsewhere since: this is old news.
    if (peekSide !== side || peekSent !== key) return;
    invoke("set_peek", { side, cut }).then((ok) => {
      // Not there: the backend has put it back on the screen and forgotten the side.
      if (!ok && peekSide === side) {
        peekSide = null;
        peekHover = false;
        peekSent = "";
        render();
      }
    });
  };
}

function enterPeek(side) {
  if (!side) return leavePeek();
  peekSide = side;
  peekHover = petHit.matches(":hover");
  peekSent = "";
  render();
}

function leavePeek() {
  if (!peekSide) return;
  peekSide = null;
  peekHover = false;
  peekSent = "";
  invoke("set_peek", { side: null, cut: 0 });
  render();
}

// ---------------------------------------------------------------- interaction

let down = null;
/** A click counts toward a double click if the next one comes within this. */
const CLICK_SETTLE_MS = 300;
const CLICK_SPAM_MS = 2500;
let clicks = []; // recent click times, for spam detection
let burst = 0; // clicks in the sequence still being judged
let clickTimer = null;
let ignoreClicksUntil = 0;
const rub = { lastX: null, dir: 0, turns: 0, t: 0, restUntil: 0 };
let noticeTimer = null;
let noticeRestUntil = 0;

dot.addEventListener("click", unfold);

petHit.addEventListener("mousedown", (e) => {
  if (e.button !== 0) return;
  down = { x: e.screenX, y: e.screenY };
});

petHit.addEventListener("mousemove", (e) => {
  if (e.buttons & 1) {
    if (down && !dragging && Math.hypot(e.screenX - down.x, e.screenY - down.y) > 4) startDrag();
    return;
  }
  // Rubbing the mouse back and forth over the pet = petting it.
  if (rub.lastX === null) rub.lastX = e.screenX;
  const dx = e.screenX - rub.lastX;
  if (Math.abs(dx) < 3) return;
  rub.lastX = e.screenX;
  const t = now();
  if (Math.sign(dx) !== rub.dir) {
    if (t - rub.t > 1200) rub.turns = 0;
    rub.dir = Math.sign(dx);
    rub.turns++;
    rub.t = t;
  }
  if (rub.turns >= 4 && t > rub.restUntil) {
    rub.turns = 0;
    rub.restUntil = t + 4000;
    clearTimeout(noticeTimer);
    if (!asleep) {
      remember("petted");
      feel("loved", 0.5);
      playOnce(pick(ANIMS.petted), { force: true, minMs: 1800 });
    }
  }
});

petHit.addEventListener("mouseup", (e) => {
  if (e.button !== 0 || !down) return;
  down = null;
  onPetClick();
});

petHit.addEventListener("mouseenter", () => {
  rub.lastX = null;
  // Tucked behind an edge, it slides out a little to say hello.
  clearTimeout(peekLeaveTimer);
  if (peekSide && !peekHover) {
    peekHover = true;
    render();
  }
  renderLabel();
  queueHitRects();
  // Notice a cursor that lingers.
  clearTimeout(noticeTimer);
  noticeTimer = setTimeout(() => {
    if (!petHit.matches(":hover") || asleep || anyBusy() || (oneShot && !oneShot.life) || now() < noticeRestUntil) return;
    noticeRestUntil = now() + 30000;
    playOnce(pick(ANIMS.noticed), { minMs: 1500 });
  }, 2500);
});

petHit.addEventListener("mouseleave", () => {
  clearTimeout(noticeTimer);
  if (peekHover) {
    peekLeaveTimer = setTimeout(() => {
      peekHover = false;
      render();
    }, PEEK_HOVER_LEAVE_MS);
  }
  renderLabel();
  queueHitRects();
});

document.addEventListener("contextmenu", (e) => {
  // Opened from the keyboard (the menu key, Shift+F10), nothing was pressed: what has it now.
  const was = focusAtPress ?? document.activeElement;
  focusAtPress = null;
  if (e.target.closest("#chat textarea")) return; // paste and the like, the system's own
  e.preventDefault();
  if (e.target.closest("#menu")) return;
  if (!e.target.closest("#chat .msg")) return openMenu(e.clientX, e.clientY, was);
  // On a bubble of the chat: what to do with what it says.
  const items = chatMenu(e.target, pickedWords() || wordsAtPress, { x: e.clientX, y: e.clientY });
  if (!items.length) return;
  menuSeq++;
  showMenu(e.clientX, e.clientY, was, items);
  placePick();
});

// ---------------------------------------------------------------- menu

// The pet's own menu, drawn like its bubbles rather than the system's: the same items as
// the tray's (main.rs, `menu_items`), picked through `menu_pick`. One on a bubble of the chat
// looks the same, with what to do with its words (chat.js, chatMenu).
/** Counts the menus opened and closed, so that items coming back late open nothing. */
let menuSeq = 0;
/** Where it was opened, for placing it again when the window's part on screen changes. */
let menuAt = null;
/** What had the focus before the menu took it (the chat's box, say), given back when the
 *  menu closes with Esc or a pick. */
let menuReturn = null;
/** What had the focus as the right button went down: the press itself moves it off the
 *  chat's box (to the page, the pet not taking the focus), before the menu opens. */
let focusAtPress = null;
/** The words picked in the chat then, which the press may have let go of. */
let wordsAtPress = "";

/** The pet's own menu. `was`: what had the focus before the click that opens it. */
async function openMenu(x, y, was = document.activeElement) {
  const seq = ++menuSeq;
  const items = await invoke("menu_items");
  if (seq !== menuSeq || leaving) return;
  showMenu(x, y, was, items.map((item) => item && { text: item.text, act: () => invoke("menu_pick", { id: item.id }) }));
}

/** A menu of `items`, `{ text, act }` each, null for a line between them. */
function showMenu(x, y, was, items) {
  if (menuEl.hidden) menuReturn = was && was !== document.body && !menuEl.contains(was) ? was : null;
  menuEl.innerHTML = "";
  for (const item of items) {
    if (!item) {
      menuEl.append(el("div", "sep"));
      continue;
    }
    const b = el("button", "item", item.text);
    b.setAttribute("role", "menuitem");
    b.onclick = () => {
      closeMenu(true);
      item.act();
    };
    menuEl.append(b);
  }
  menuAt = { x, y };
  menuEl.hidden = false;
  placeMenu();
  // Taking the focus, as the system's menu does: a click anywhere else then closes it.
  invoke("chat_focus");
  // Out from behind an edge, where it would be cut off.
  if (peekSide) render();
  queueHitRects();
}

/** `giveBack`: the focus goes back where it was before the menu took it; not when it
 *  closes because the window lost the focus or something else was clicked. */
function closeMenu(giveBack = false) {
  menuSeq++;
  if (menuEl.hidden) return;
  const back = menuReturn;
  menuReturn = null;
  menuEl.hidden = true;
  menuEl.innerHTML = "";
  menuAt = null;
  if (peekSide) render();
  queueHitRects();
  if (giveBack && back?.isConnected) back.focus();
}

/** By the cursor, opening away from the sides it would run into, within the part of the
 *  window on screen. */
function placeMenu() {
  if (menuEl.hidden || !menuAt) return;
  const w = menuEl.offsetWidth;
  const h = menuEl.offsetHeight;
  const [left, right] = [6 + edges.left, innerWidth - 6 - edges.right];
  const [top, bottom] = [6 + edges.top, innerHeight - 6 - edges.bottom];
  const x = menuAt.x + w > right ? menuAt.x - w : menuAt.x;
  const y = menuAt.y + h > bottom ? menuAt.y - h : menuAt.y;
  menuEl.style.left = `${Math.max(left, Math.min(x, right - w))}px`;
  menuEl.style.top = `${Math.max(top, Math.min(y, bottom - h))}px`;
  menuEl.style.transformOrigin = `${x < menuAt.x ? "right" : "left"} ${y < menuAt.y ? "bottom" : "top"}`;
}

window.addEventListener("blur", () => closeMenu());
document.addEventListener(
  "pointerdown",
  (e) => {
    if (e.target.closest("#menu")) return;
    // Right-clicked again with the menu open, what it would have given back.
    if (e.button === 2) focusAtPress = menuEl.hidden ? document.activeElement : menuReturn;
    wordsAtPress = e.button === 2 ? pickedWords() : "";
    closeMenu();
  },
  true,
);
// Before the chat's keys: Esc closes only the menu.
document.addEventListener(
  "keydown",
  (e) => {
    if (menuEl.hidden) return;
    const items = [...menuEl.querySelectorAll(".item")];
    const at = items.indexOf(document.activeElement);
    if (e.key === "Escape") closeMenu(true);
    else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      const step = e.key === "ArrowDown" ? 1 : -1;
      items[(at + step + items.length + (at < 0 && step < 0 ? 1 : 0)) % items.length].focus();
    } else return;
    e.preventDefault();
    e.stopPropagation();
  },
  true,
);

/** How it is doing as it is picked up: a key of DRAG's tables. */
function dragFeel() {
  if (asleep) return "asleep";
  const m = mood();
  if (m === "sleepy") return "sleepy";
  if (anyBusy() || perms.length) return "busy";
  return { happy: "happy", proud: "happy", loved: "happy", grumpy: "grumpy", down: "down", lonely: "down" }[m] || "any";
}

/** One of `table`'s animations for `feel`: from its own list two times in three (always,
 *  asleep), else from "any". */
function dragPick(table, feel) {
  const own = table[feel];
  return pick(own && (feel === "asleep" || Math.random() < 2 / 3) ? own : table.any);
}

/** Held up longer than this, it lands as if it had been up there a while. */
const DRAG_LONG_MS = 8000;
/** Shaken about = the window turning back sideways this many times within SHAKE_MS, each
 *  leg at least SHAKE_PX long (physical pixels). */
const SHAKE_TURNS = 4;
const SHAKE_MS = 1200;
const SHAKE_PX = 12;

function startDrag() {
  down = null;
  dragging = true;
  const feel = dragFeel();
  drag = { feel, hold: dragPick(DRAG.hold, feel), since: now(), liftTimer: 0, shaken: false, last: null, turns: [] };
  // The lift plays once, then it hangs there.
  dragAnim = dragPick(DRAG.lift, feel);
  const d = drag;
  d.liftTimer = setTimeout(() => {
    if (drag !== d || d.shaken) return;
    dragAnim = d.hold;
    render();
  }, durationOf(dragAnim));
  clearTimeout(noticeTimer);
  invoke("drag_started"); // also out of peeking at an edge, in edges.rs
  peekSide = null;
  peekHover = false;
  peekPush = null;
  peekSent = "";
  getCurrentWindow().startDragging();
  render();
}

/** The window moved (main.rs moves it along while it is dragged): shaken about? */
function onDragMove({ x }) {
  if (!dragging || !drag || drag.shaken) return;
  const last = drag.last;
  if (!last) return void (drag.last = { x, dir: 0 });
  if (Math.abs(x - last.x) < SHAKE_PX) return;
  const dir = Math.sign(x - last.x);
  drag.last = { x, dir };
  if (!last.dir || dir === last.dir) return;
  const t = now();
  drag.turns = [...drag.turns.filter((at) => t - at < SHAKE_MS), t];
  if (drag.turns.length < SHAKE_TURNS) return;
  drag.shaken = true;
  dragAnim = pick(DRAG.shaken);
  render();
}

function onDragEnd() {
  const d = drag;
  dragging = false;
  drag = null;
  // Where it was dropped, the screen may show more or less of a tall bubble.
  roomAsked = null;
  placeBubble();
  if (!d) return;
  clearTimeout(d.liftTimer);
  // Carried about asleep, it sleeps on, unless it got shaken awake.
  if (!asleep || d.shaken) stir(AWAKE_AFTER_POKE_MS);
  // Dropped while pushed hard against a side of the screen: it tucks itself in there.
  const side = peekPush;
  peekPush = null;
  if (side) return enterPeek(side);
  // Shaken, it lands dizzy; a hold may land its own way; up there a long while, it
  // lands looking about; else as it felt.
  const hung = dragAnim === d.hold;
  const landing = d.shaken
    ? DRAG.drop.shaken
    : (hung && DRAG.after[d.hold]) || (d.feel !== "asleep" && now() - d.since > DRAG_LONG_MS && DRAG.drop.long);
  playOnce(landing ? pick(landing) : dragPick(DRAG.drop, d.feel), { force: true, minMs: 0 });
}

// Clicks are judged once they stop coming, so a double click never flashes the
// single-click reaction first, nor opens the chat on the way to five. Five clicks
// within CLICK_SPAM_MS annoy the pet at once, and it ignores further clicks until that
// tantrum has played out.
function onPetClick() {
  const t = now();
  squish();
  // A click on it peeking out from behind an edge brings it out.
  if (tucked()) return leavePeek();
  if (chat) return chatPoke();
  if (followSpeech()) return;
  if (t < ignoreClicksUntil) return;
  clearTimeout(noticeTimer);
  if (stir(AWAKE_AFTER_POKE_MS)) {
    ignoreClicksUntil = t + playOnce(pick(ANIMS.wakeGrumpy), { force: true, minMs: 2000 });
    toast("唔…再让我睡会儿嘛…");
    return;
  }
  clicks = clicks.filter((x) => t - x < CLICK_SPAM_MS);
  clicks.push(t);
  clearTimeout(clickTimer);
  if (clicks.length >= 5) {
    clicks = [];
    burst = 0;
    feel("grumpy", 0.5);
    remember("grumpy");
    ignoreClicksUntil = t + playOnce(pick(ANIMS.clickSpam), { force: true, minMs: 1500 });
    return;
  }
  burst++;
  clickTimer = setTimeout(() => {
    const n = burst;
    burst = 0;
    // With the AI chat on, two to four clicks open it (a third or fourth click used to
    // land in the chat just opened); without it, two are a random turn.
    if (n >= 2 && config.ai.enabled) {
      clicks = [];
      openChat();
    } else if (n === 2) playRandom();
    else playOnce(pick(ANIMS.click), { force: true, minMs: 1200 });
  }, CLICK_SETTLE_MS);
}

/** A little give under the click, at once: what the click does comes once it's clear
 *  that no second one follows. */
function squish() {
  sprite.classList.remove("squish");
  void sprite.offsetWidth; // restarts the animation
  sprite.classList.add("squish");
}

function playRandom() {
  stir(AWAKE_AFTER_POKE_MS);
  playOnce(pick(funSlugs), { force: true, minMs: 2500 });
}

// ---------------------------------------------------------------- sessions.js, chat.js

/** What they do things with here. */
const pet = {
  get config() {
    return config;
  },
  get speech() {
    return speech;
  },
  get edges() {
    return edges;
  },
  perms,
  quiet,
  sleepWindowAt,
  stir,
  playOnce,
  toast,
  say,
  hush,
  goTo,
  feel,
  remember,
  memOn,
  memDay,
  todayText,
  nick,
  recap,
  recapSession,
  render,
  renderBubble,
  queueHitRects,
  pickSide,
  chatHeight,
  askClaude,
  askingClaude: () => Boolean(claudeCard()),
  /** A chat opens: it is up, and leaves what it was doing. */
  attend() {
    stir(AWAKE_AFTER_POKE_MS);
    cancelLife();
    clearTimeout(noticeTimer);
  },
};
startChat(pet);

// ---------------------------------------------------------------- files dropped on it

/** Files held over it, at most: it doesn't look up forever if the drag is never heard of again. */
const FILE_HOVER_MS = 60 * 1000;

/** Files dragged over the pet ("enter", "over", "leave") and dropped on it: they go into the
 *  AI chat's box (chat.js), which takes them along with the next message. */
function onFileDrag({ type, paths }) {
  if (type === "enter") playOnce(pick(ANIMS.fileHover), { force: true, minMs: FILE_HOVER_MS });
  if (type === "leave" && ANIMS.fileHover.includes(oneShot?.slug)) endOnce();
  if (type !== "drop") return;
  if (config.ai.enabled) {
    if (paths.length) takeFiles(paths);
    return playOnce(pick(ANIMS.fileDrop), { force: true, minMs: 0 });
  }
  playOnce(pick(ANIMS.fileHug), { force: true, minMs: 2500 });
  toast("接住啦～想让我看看里面写了什么，点这里去设置里打开 AI 聊天", { ms: 6000, onClick: () => invoke("open_settings") });
}

// ---------------------------------------------------------------- boot

function applyConfig(c) {
  const livelinessChanged = !config || config.liveliness !== c.liveliness;
  config = c;
  if (chat && !c.ai.enabled) closeChat();
  petSize = c.size;
  document.documentElement.style.setProperty("--size", `${c.size}px`);
  if (livelinessChanged) rest();
  renderQuota();
  queueHitRects();
}

async function boot() {
  const list = await fetch("assets/clawd/manifest.json").then((r) => r.json());
  for (const m of list) manifest[m.slug] = m;
  allSlugs = list.map((m) => m.slug);
  preloadGaze();
  funSlugs = allSlugs.filter((s) => !NOT_FOR_FUN.includes(s));
  // A milestone reached last time and not yet celebrated.
  collectCheer = (await invoke("collection_known", { slugs: allSlugs }).catch(() => null)) || 0;
  applyConfig(await invoke("get_config"));

  await listen("hook-event", (e) => {
    heardClaude();
    onHook(e.payload, pet);
  });
  await listen("permission-request", (e) => {
    heardClaude();
    const req = { id: e.payload.id, payload: e.payload.payload };
    if (req.payload.tool_name === "AskUserQuestion") {
      req.ask = askState(req.payload);
      // Asked in a way the bubble can't show: answered in the native UI, as before.
      if (!req.ask) return invoke("resolve_permission", { id: req.id, body: "" });
    } else req.anim = pick(ANIMS.permission);
    stir(AWAKE_AFTER_WORK_MS);
    if (config.permSound && shown && !quiet()) invoke("chime");
    perms.push(req);
    const s = session(e.payload.payload);
    if (s.state !== "waiting") wait(s, null, Boolean(req.ask));
    render();
  });
  await listen("permission-closed", (e) => {
    const req = perms.find((x) => x.id === e.payload.id);
    removePerm(e.payload.id);
    // Answered in Claude Code itself: back to work, unless it is asking something else.
    // When the bubble only gave up waiting, Claude Code is still asking there.
    const s = req && sessions.get(req.payload.session_id);
    // A question answered in the terminal (outcome unknown) is left waiting: its PostToolUse
    // comes right after and plays "you answered" only while the session still waits.
    const unknownAsk = req?.ask && e.payload.outcome == null;
    if (e.payload.answered && !unknownAsk && s?.state === "waiting" && !perms.some((x) => x.payload.session_id === s.id)) s.state = "working";
    // A question isn't a permission: answered in the bubble it isn't counted either.
    if (req && !req.ask && e.payload.outcome) recap("approval");
    // Reacts as to an answer in the bubble, when it shows which answer it was. A question
    // answered elsewhere: its PostToolUse may have played that already.
    if (req?.ask && e.payload.outcome === "allow") {
      if (!ANIMS.answered.includes(oneShot?.slug)) playOnce(pick(ANIMS.answered), { force: true, minMs: 1500 });
    } else if (req && e.payload.outcome === "allow") playOnce(pick(ANIMS.allowed), { force: true, minMs: 1200 });
    else if (req && e.payload.outcome === "deny") playOnce(pick(ANIMS.denied), { force: true, minMs: 1800 });
    render();
  });
  await listen("perm-hotkey", (e) => onPermHotkey(e.payload));
  await listen("user-event", (e) => onUserEvent(e.payload));
  await listen("ai", (e) => onAi(e.payload));
  await listen("dream", (e) => onDream(e.payload));
  await listen("drag-end", onDragEnd);
  await getCurrentWindow().onMoved((e) => onDragMove(e.payload));
  await listen("farewell", farewell);
  await listen("edges", (e) => onEdges(e.payload));
  await listen("gaze", (e) => onGaze(e.payload));
  await listen("cursor-out", cursorOut);
  await listen("peek", (e) => enterPeek(e.payload));
  await listen("peek-none", () => toast("这块屏幕两边都挨着别的屏幕或任务栏，没地方躲呀", { ms: 4000 }));
  await listen("peek-push", (e) => {
    peekPush = e.payload;
    renderLabel();
  });
  if (config.peek) enterPeek(config.peek);
  onEdges(await invoke("get_edges"));
  await listen("config", (e) => applyConfig(e.payload));
  await listen("play-random", () => playRandom());
  await listen("quiet", (e) => setQuiet(e.payload));
  await listen("update", (e) => (updateReady = e.payload.phase === "ready" ? e.payload.version : null));
  await listen("open-chat", () => config.ai.enabled && openChat());
  await listen("shown", (e) => setShown(e.payload));
  await listen("play", (e) => {
    stir(AWAKE_AFTER_POKE_MS);
    playOnce(e.payload, { force: true, minMs: 3000, preview: true });
  });

  await listen("claude-pick", (e) => askClaude({ ends: e.payload }));
  await listen("claude-none", () => toast("没在这台电脑上找到 Claude，桌面版和命令行版都没有", { ms: 5000 }));
  await getCurrentWebview().onDragDropEvent((e) => onFileDrag(e.payload));

  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", (e) => {
    if (config.sys.theme) onUserEvent({ kind: e.matches ? "dark" : "light" });
  });
  window.addEventListener("resize", queueHitRects);
  // The bubble slides when the animation under it changes height.
  $("bubble-area").addEventListener("transitionend", queueHitRects);

  greet();
  // After the greeting, so that a window close to its limit is what it reacts to last.
  quota = await invoke("quota_get");
  // `claude-open` / `claude-quit` may come while this is on its way; they are newer.
  const news = claudeAppNews;
  const running = await invoke("claude_running");
  if (news === claudeAppNews) claudeApp = running;
  refreshQuota();
  await listen("quota", (e) => {
    quota = e.payload;
    refreshQuota();
  });
  ticker = setInterval(tick, 1000);
  // Runs while the pet is hidden too: Claude goes on working then.
  recap("time", { busy: 0 });
  setInterval(recapSample, RECAP_SAMPLE_MS);
  // It may have stepped aside before the listener above was there.
  setShown(await getCurrentWindow().isVisible());
  if (!(await invoke("hooks_installed"))) {
    setTimeout(() => {
      if (!heardFromClaude) toast(HOOKS_HINT, { ms: 15000, onClick: () => invoke("open_settings") });
    }, 6000);
  }
}

boot();
