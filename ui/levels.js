// The reasoning levels of a model on the settings page (settings-ai.js, settings-effort.js): which ones it takes, by the
// provider's rules (`Levels` in ai/providers.rs) or as the user set them up (`AiProfile::levels`),
// what the next one to add is, and how the slider moves. No page state in here.

/** Every level there is, from least to most. */
export const ORDER = ["off", "minimal", "low", "medium", "high", "xhigh", "max"];

/** The ones a new level is taken from, going up. */
const LADDER = ["low", "medium", "high", "xhigh", "max"];

/** How many tokens a level is, for the models that take no levels but a thinking budget. The
 *  providers' own are low, medium and high (`name_of` in ai/providers.rs); the others are what
 *  one the user adds starts with. */
const BUDGETS = { minimal: "500", low: "1k", medium: "4k", high: "16k", xhigh: "32k", max: "64k" };

/** What a level the provider lists, or one picked before levels went by name, is called. */
export const nameOf = (level) => ["low", "medium", "high"].find((name) => BUDGETS[name] === level) ?? level;

/** What level `name` is sent as where nothing else is written: by its name (empty), or a budget. */
export const valueOf = (name, budget) => (budget && BUDGETS[name]) || "";

// A model id as rules are matched against it, as `rule_for` in ai/providers.rs does.
const plain = (id) => id.trim().toLowerCase().replaceAll(".", "-");

/** Whether `id` comes under `prefix` (`under` in ai/providers.rs): it starts with it, and a number
 *  the prefix ends in ends there too, so that "qwen3.8" doesn't take "qwen3-8b". */
const under = (id, prefix) => id.startsWith(prefix) && !(/\d$/.test(prefix) && /^[a-z0-9]/.test(id.slice(prefix.length)));

/** The rule for `model`: the first it comes under, as it is or without the vendor that gateways
 *  put before it. */
export function ruleFor(rules, model) {
  const id = plain(model);
  const bare = id.slice(id.lastIndexOf("/") + 1);
  return rules.find((r) => under(id, plain(r.prefix)) || under(bare, plain(r.prefix)));
}

/** How many tokens a thinking budget is: "4k", "4.5K", "8 000" or "8,000"; null for what is no
 *  number of tokens, a word or anything else (`tokens` in ai/wire.rs). 0 thinks not at all. */
export function tokensOf(value) {
  const n = value.replace(/[\s,]/g, "").toLowerCase();
  const k = n.endsWith("k");
  const digits = k ? n.slice(0, -1) : n;
  if (!(k ? /^(?:\d+\.?\d*|\.\d+)$/ : /^\d+$/).test(digits)) return null;
  const tokens = k ? Math.round(Number(digits) * 1000) : Number(digits);
  return tokens <= 0xffffffff ? tokens : null;
}

/** `list` with level `i` renamed `to`. Where a thinking budget is sent (`budget`), one that had none
 *  of its own, its name going in its place, now gets one: that word would be sent instead. */
export function renamed(list, i, to, budget) {
  return list.map((l, j) => {
    if (j !== i) return l;
    const bare = !l.value.trim() || l.name === "off";
    return { ...l, name: to, value: budget && bare ? valueOf(to, budget) : l.value };
  });
}

/** What the user's own levels for `model` are kept under. */
export const keyOf = (model) => model.trim().toLowerCase();

/**
 * The levels `model` may be set to, each as `{ name, value }`: the user's own (`mine`), or the
 * provider's. `value` is empty where the provider calls it by its name. `guess`: the provider
 * says nothing about this model. `budget`: it takes a number of tokens, not a level.
 */
export function levelsOf(rules, profile, model) {
  const rule = ruleFor(rules, model);
  const given = (rule?.levels ?? []).map((l) => ({ name: nameOf(l), value: nameOf(l) === l ? "" : l }));
  const own = profile.levels?.[keyOf(model)];
  return { list: own ? inOrder(own) : given, given, mine: !!own, guess: !own && !!rule?.guess, budget: given.some((l) => l.value) };
}

/** The level picked for `model`, by name; "" for the model's own default: nothing picked, or what
 *  is picked isn't for it (`level_for` in ai/target.rs sends nothing then). */
export function pickedOf({ list, guess }, profile, model) {
  const name = nameOf(profile.reasoning || "");
  const here = !guess || keyOf(profile.reasoningModel || "") === keyOf(model);
  return here && list.some((l) => l.name === name) ? name : "";
}

export const inOrder = (list) => [...list].sort((a, b) => ORDER.indexOf(a.name) - ORDER.indexOf(b.name));

/** The level to add to `list`: the one above its highest, then what is missing further down;
 *  undefined with all of them in. */
export function nextLevel(list) {
  const has = (name) => list.some((l) => l.name === name);
  const top = Math.max(...LADDER.map((name, i) => (has(name) ? i : -1)));
  return LADDER[top + 1] ?? LADDER.find((name) => !has(name)) ?? ["off", "minimal"].find((name) => !has(name));
}

/** Whether two lists of levels send the same. */
export const sameLevels = (a, b) =>
  a.length === b.length && a.every((l, i) => l.name === b[i].name && (l.name === "off" || (l.value.trim() || l.name) === (b[i].value.trim() || b[i].name)));

/** Where the `n` stops of a slider `width` wide are, in px from its left: spread evenly, in by half
 *  the knob at either end, so that it stays on the track. */
export const stopsOf = (width, n, knob) => Array.from({ length: n }, (_, i) => knob / 2 + (Math.max(0, width - knob) * i) / Math.max(1, n - 1));

/** Which of `stops` is closest to `x`. */
export const nearest = (stops, x) => stops.reduce((best, at, i) => (Math.abs(at - x) < Math.abs(stops[best] - x) ? i : best), 0);

/** How far towards the next stop the mouse has to go before the knob gives way, in parts of the gap
 *  between them; into max it takes more. */
const GIVE = 0.6;
const GIVE_MAX = 0.85;
/** How far the knob itself gets on the way there, in the same. */
const SLACK = 0.26;
/** How far past the last stop the mouse pulls at the end of the track, in px, and what that comes to. */
const PAST = 110;

/**
 * The knob under a mouse at `x`, held in the notch of stop `at`: it gives a little, less and less,
 * and then snaps over into the next. `heavy`: the stop that is the hardest to get into, if any.
 * `at`: the notch it is in now; `to`: where in it the knob is; `strain`: how close it is to giving
 * way, from -1 to 1, or how hard it is pulled against the end, which `end` tells.
 */
export function notch(stops, at, x, heavy = -1) {
  const gap = stops[1] - stops[0];
  const give = (i) => (i === heavy ? GIVE_MAX : GIVE) * gap;
  while (at < stops.length - 1 && x - stops[at] > give(at + 1)) at++;
  while (at > 0 && stops[at] - x > give(at - 1)) at--;
  const over = x - stops[at];
  const next = at + Math.sign(over);
  const end = next < 0 || next >= stops.length;
  const strain = Math.max(-1, Math.min(1, over / (end ? PAST : give(next))));
  return { at, strain, end, to: stops[at] + (end ? 0 : Math.sign(over) * SLACK * gap * (1 - (1 - Math.abs(strain)) ** 2)) };
}

/** The springs the knob goes by (`springStep`): snapping into the next notch; let go; and on its way
 *  to a level further off. */
export const SNAP = { pull: 3000, drag: 84 };
export const LET_GO = { pull: 1700, drag: 34 };
export const SENT = { pull: 1300, drag: 60 };

/** One step of `ms` of a spring `s` (`{ x, v }`, in px and px/s) pulled to 0; true once it has
 *  come to rest there. In small steps, so that a late frame doesn't throw it. */
export function springStep(s, ms, { pull, drag }) {
  for (let left = Math.min(ms, 64); left > 0; left -= 4) {
    const dt = Math.min(left, 4) / 1000;
    s.v -= (pull * s.x + drag * s.v) * dt;
    s.x += s.v * dt;
  }
  if (Math.abs(s.x) > 0.1 || Math.abs(s.v) > 4) return false;
  [s.x, s.v] = [0, 0];
  return true;
}

/** A level by its name, with what goes out for it where that says more: as the slider's tip
 *  says it, and a screen reader reads it. */
export function levelTip({ name, value }) {
  const sent = value.trim();
  const tokens = name === "off" ? null : tokensOf(sent);
  if (tokens === 0) return `${name} · 不思考`;
  if (tokens) return `${name} · 最多约 ${tokens >= 1000 ? `${+(tokens / 1000).toFixed(1)}k` : tokens} Token`;
  return sent && sent !== name ? `${name} · ${sent}` : name;
}
