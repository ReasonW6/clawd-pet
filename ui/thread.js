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
 * Whether a turn of the wheel that comes while it rests after a step keeps it resting.
 * One that went on from scrolling a long reply to its end does (`latched`); so does a
 * small one, which a touchpad's coast after a flick is made of, so that one flick is one
 * step. A mouse wheel's notches go well past `step` and don't, so it can step on.
 */
export const wheelHolds = (dy, latched, step) => latched || Math.abs(dy) < step;
