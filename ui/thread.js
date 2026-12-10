// How the chat's bubbles (chat.js) group into turns, and what looking back through them
// and editing an earlier message do to them. No page state in here.

/** The bubbles of a chat, oldest first, as turns: a question with its reply, or a bubble
 *  on its own (what the pet opened with). `asks`: whether a bubble is the user's. */
export function turnsOf(items, asks) {
  const turns = [];
  for (const m of items) {
    const last = turns.at(-1);
    if (!asks(m) && last?.length === 1 && asks(last[0])) last.push(m);
    else turns.push([m]);
  }
  return turns;
}

/**
 * The turn on show after one step back (`dir` -1) or on (1) from `at`, the turn on show,
 * or null while following the chat as it goes. `count`: how many turns there are;
 * `whole`: following the chat already shows all of the last one, so stepping back from
 * there skips it, and stepping on onto it goes back to following. Undefined: no further
 * that way.
 */
export function stepTurn(at, dir, count, whole) {
  if (at === null) {
    if (dir > 0) return undefined;
    const k = count - (whole ? 2 : 1);
    return k >= 0 ? k : undefined;
  }
  const k = at + dir;
  if (k < 0) return undefined;
  if (k >= count || (whole && k === count - 1)) return null;
  return k;
}

/**
 * `list` (the chat as sent along, or its log) with the entry for `items[i]` and all after
 * it gone. Each bubble keeps its own entry under `key`; one with none in `list` (a
 * question that went unanswered, or entries cut off the front) is passed over for the
 * next that has one. `folded`: the bubbles up to this one went into a summary.
 */
export function cutAt(list, items, i, key, folded = -1) {
  if (i <= folded) return [];
  for (const m of items.slice(i)) {
    const at = list.indexOf(m[key]);
    if (at >= 0) return list.slice(0, at);
  }
  return list.slice();
}

/** How many of the oldest bubbles go so that at most `max` are kept, whole turns at a
 *  time (the turn at the front is never split). */
export function trimCount(items, asks, max) {
  let n = 0;
  for (const t of turnsOf(items, asks)) {
    if (items.length - n <= max) break;
    n += t.length;
  }
  return n;
}

/** Whether a reply that has ended goes on as said: not one that went wrong, said
 *  nothing, was declined, or was stopped (cut off, it may be the model still thinking,
 *  unmarked, rather than its answer). */
export const replyKept = (r) => !r.error && Boolean(r.full?.trim()) && !r.refused && !r.stopped;

/** Whether an open box keeps the chat from closing itself: something typed in it (for a
 *  message being edited, something other than what it said), or the pet has the focus. */
export function boxHolds(box, editing, focused) {
  if (!box) return false;
  const typed = box.input?.value.trim() ?? "";
  return focused || (box === editing ? typed !== box.words : Boolean(typed));
}

/**
 * Whether a turn of the wheel `dy`, coming while the wheel rests after a step, is still
 * the coast of the flick that stepped, `last` being the turn before it. A touchpad's coast
 * dies away: each turn the same way as the last and smaller, down to a few px at the end.
 * A mouse wheel's notches are all the same size, and a finger sliding on slowly comes in
 * turns now bigger, now smaller, so neither is held up past the first turn that isn't.
 */
export function wheelHolds(dy, last) {
  if (!dy || Math.sign(dy) !== Math.sign(last)) return false;
  return Math.abs(dy) < Math.abs(last) || Math.abs(dy) <= 2;
}

const FENCE = /^ {0,3}(```|~~~)/;

/**
 * What of a reply still coming in to draw, so that its Markdown doesn't show as it is
 * meanwhile: on its last line, a link or image whose label or address hasn't closed yet
 * ("[中国天气网" or "[中国天气网](http://ww") is left out until it has, and a "**" or "`"
 * not yet closed is left out of the text after it. Inside a code block still open,
 * everything shows as it comes.
 */
export function settledText(text) {
  const start = text.lastIndexOf("\n") + 1;
  const fences = text.slice(0, start).split("\n").filter((l) => FENCE.test(l)).length;
  let line = text.slice(start);
  if (fences % 2 || FENCE.test(line)) return text;
  const link = /!?\[[^[\]\n]{0,300}(?:\]\([^)\s]*|\])?$/.exec(line);
  if (link) line = line.slice(0, link.index);
  for (const mark of ["**", "`"]) {
    if (line.split(mark).length % 2) continue;
    const i = line.lastIndexOf(mark);
    line = line.slice(0, i) + line.slice(i + mark.length);
  }
  return text.slice(0, start) + line;
}

/** An error worth going to the settings for: the key, the address, the model or a level
 *  of reasoning (ai/target.rs and ai/fail.rs say so in these words). Network trouble, a
 *  busy provider or a chat too long are tried again instead. */
export const fixInSettings = (error) => /设置|密钥|API 地址|找不到这个模型|余额/.test(error || "");
