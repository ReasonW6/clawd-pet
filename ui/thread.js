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

// Blocks as markdown.js reads them: a fence has up to 3 spaces before it, or inside a list
// item that many past the indent of the item's text; a "`" fence's info string has no "`"
// in it ("```npm i```" is code within a line).
const FENCE = /^ {0,3}(`{3,}(?=[^`]*$)|~{3,})/;
const ITEM = /^(\s*)([-*+]|\d{1,9}[.)])(\s+)(.*)$/;
const RULE = /^ {0,3}([-*_])(?:\s*\1){2,}\s*$/;
const width = (s) => s.replace(/\t/g, "    ").length;

/** `line` without up to `n` columns of its indent (markdown.js `dedent`). */
function dedent(line, n) {
  let i = 0;
  for (let col = 0; i < line.length && col < n && /[ \t]/.test(line[i]); i++) col += line[i] === "\t" ? 4 : 1;
  return line.slice(i);
}

/** Whether the last of `lines` is in a code block, or is a fence of one. */
function inCode(lines) {
  let close = null; // the closing fence of the block open
  let col = -1; // where the text of the list item it is in starts, -1 outside a list
  let fence = false;
  let gap = false; // the line before was blank
  for (const line of lines) {
    fence = !!close;
    if (close) {
      if (close.test(dedent(line, Math.max(col, 0)))) close = null;
      continue;
    }
    // Outside a list, "* * *" is a rule, not an item; two blank lines in a row end a list.
    const item = col < 0 && RULE.test(line) ? null : ITEM.exec(line);
    if (item) col = width(item[1]) + item[2].length + width(item[3]);
    else if (!line.trim() ? gap : !/^\s/.test(line)) col = -1;
    gap = !line.trim();
    const m = FENCE.exec(item ? item[4] : col < 0 ? line : dedent(line, col));
    if (m) {
      fence = true;
      close = new RegExp(`^ {0,3}\\${m[1][0]}{${m[1].length},}\\s*$`);
    }
  }
  return fence;
}

/**
 * What of a reply still coming in to draw, so that its Markdown doesn't show as it is
 * meanwhile: on its last line, a link or image whose label or address hasn't closed yet
 * ("[中国天气网" or "[中国天气网](http://ww") is left out until it has, and a "**" or "`"
 * not yet closed is left out of the text after it. Inside a code block still open,
 * everything shows as it comes.
 */
export function settledText(text) {
  const start = text.lastIndexOf("\n") + 1;
  if (inCode(text.split("\n"))) return text;
  const line = text.slice(start);
  return text.slice(0, start) + settle(line, eyesOut(line));
}

/** `line` with each "`" that is a face's eye, not code, as a space: the rule of markdown.js's
 *  `inline`, after a mark that isn't Latin or Chinese, before the closing bracket, and with
 *  no code open before it, as in "(´・ω・`)" but not "（`ログ`）". */
function eyesOut(line) {
  let ticks = 0;
  let seen = 0;
  return line.replace(/(?<=[^\x00-\x7f\u3400-\u9fff]|-)`(?=\*?[)）])/g, (eye, at, all) => {
    ticks += all.slice(seen, at).split("`").length - 1;
    seen = at + 1;
    if (ticks % 2) {
      ticks++; // it closes that code
      return eye;
    }
    return " ";
  });
}

/** `line` settled, read by `bare`, the same line with what counts for nothing as spaces. */
function settle(line, bare) {
  // Code not closed yet: only its "`" waits, and what comes after it is code to come, which
  // no other mark counts in.
  if ((bare.split("`").length - 1) % 2) {
    const i = bare.lastIndexOf("`");
    return settle(line.slice(0, i), bare.slice(0, i)) + line.slice(i + 1);
  }
  // Nor in code that has closed: "`**kwargs`" or "`a[0]`" is as it is.
  bare = bare.replace(/`[^`]*`/g, (c) => " ".repeat(c.length));
  // A title in quotes may come after the address: "[链接](http://a.cn "标题"".
  const link = /!?\[[^[\]\n]{0,300}(?:\]\([^)\n]{0,300}|\])?$/.exec(bare);
  if (link) {
    line = line.slice(0, link.index);
    bare = bare.slice(0, link.index);
  }
  if ((bare.split("**").length - 1) % 2) {
    // With any "*" next to it: "***注意" is bold and italic to come.
    let i = bare.lastIndexOf("**");
    let j = i + 2;
    while (i > 0 && bare[i - 1] === "*") i--;
    while (bare[j] === "*") j++;
    line = line.slice(0, i) + line.slice(j);
  }
  return line;
}

/** An error worth going to the settings for: the key, the address, the model or a level
 *  of reasoning (ai/target.rs and ai/fail.rs say so in these words). Network trouble, a
 *  busy provider, the balance or a chat too long are not. Only the pet's own words count:
 *  what the provider said comes after "。服务商说：" (fail.rs `THEY_SAID`), in its words. */
export const fixInSettings = (error) => /设置|密钥|API 地址|找不到这个模型/.test((error || "").split("。服务商说：")[0]);

/** What of a reply to draw: all of it once it has ended and is typed out, and until then
 *  what is typed out so far, with its last line settled (`settledText`). `text`: only the
 *  end of it, from its last step on. */
export const replyText = (r, text = r.shown) => (r.buffer || !r.ended ? settledText(text) : text);

/**
 * The first `text.length` characters of a reply, in order, as what it said (`{ text, key }`)
 * and the steps it took in between (`{ step }`). Each of `steps` has how far into the reply
 * it came (`at`); one further on than `text` goes isn't there yet. A "round" has nothing to
 * show: it only parts what was said before tools ran from what was said after. `key` tells
 * a piece of text from the others, staying the same as more comes in.
 */
export function partsOf(text, steps) {
  const parts = [];
  let from = 0;
  let key = 0;
  const say = (to) => {
    const said = text.slice(from, to);
    if (said.trim()) parts.push({ text: said.replace(/^\s*\n/, ""), key });
    from = to;
  };
  for (const step of steps) {
    if (step.at > text.length) break;
    say(Math.max(from, step.at));
    key++;
    if (step.how !== "round") parts.push({ step });
  }
  say(text.length);
  return parts;
}

/** Which of `parts` is the answer, -1 when none is: the last thing said, all else being
 *  how it got there. Until the reply has `ended`, only with no step after it yet. */
export function answerIn(parts, ended) {
  const i = parts.findLastIndex((p) => p.text);
  return ended || i === parts.length - 1 ? i : -1;
}
