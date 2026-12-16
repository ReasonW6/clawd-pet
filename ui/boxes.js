// How big a reply's box gets (chat.js): small to start with, and as what is in it no longer fits,
// medium, then large, which is at most a quarter of the screen. No page state in here.

/** The room over the pet the small box has, its question and all (px, as the window has it
 *  without growing: BUBBLE_SPACE and CHAT_SPACE in main.rs). */
export const SMALL_ROOM = 320;
/** How wide the words of a small box get (style.css `--box`). */
const SMALL = 240;
/** The large box: this much of the screen's width, within reason for lines to be read, and of
 *  its height. */
const WIDE = 0.34;
const WIDEST = [420, 800];
const HIGH = 0.64;
/** What goes round the words of a box across the chat's column: its border, a scrollbar and the
 *  buttons beside it. */
const AROUND = 83;

/** The three sizes on a screen with `width` by `height` to work with: how wide the words get
 *  (`words`), and how high the chat does, as much of it as a size brings with it (`high`; the
 *  small one's is for the page to say, from the room there is). */
export function sizesOn(width, height) {
  const words = Math.round(Math.min(WIDEST[1], Math.max(WIDEST[0], width * WIDE)));
  const high = Math.round(Math.min(height * HIGH, (width * height) / 4 / words));
  // In between, as many times bigger than the small one as the large one is than it.
  const between = (a, b) => Math.round(Math.sqrt(a * b));
  return [
    { words: SMALL, high: 0 },
    { words: between(SMALL, words), high: Math.max(SMALL_ROOM, between(SMALL_ROOM, high)) },
    { words, high: Math.max(SMALL_ROOM, high) },
  ];
}

/** A box keeps a size at least this long (ms) before it gets the next one, so that each is seen
 *  and the eye finds its line again; and it is to have been too full for a little while, rather
 *  than growing with the very word that doesn't fit. Its words scroll by in it meanwhile. */
const STAY_MS = 2000;
const FULL_MS = 600;

/** How long (ms) from `now` on until a box that has had its size since `since`, and been too full
 *  for it since `full`, gets the next one. */
export const growsIn = (now, since, full) => Math.max(0, since + STAY_MS - now, full + FULL_MS - now);

/** How wide the chat's column is for `size`, one of sizesOn. */
export const columnOf = (size) => size.words + AROUND;

/** The smallest of `sizes` what is in a box fits in, up to the last. `tall(i)`: how high it is
 *  with the words as wide as size `i` has them; `room(i)`: how high it may get there. */
export function fitting(sizes, tall, room) {
  for (let i = 0; i < sizes.length - 1; i++) if (tall(i) <= room(i)) return i;
  return sizes.length - 1;
}
