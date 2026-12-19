// What every part of the settings page (settings.js and its settings-*.js) draws with: its
// elements by id, and the little icons drawn on a pixel grid like the pet. No page state in here.

export const $ = (id) => document.getElementById(id);

// Little icons, drawn on a pixel grid like the pet.
const ICONS = {
  // The pages', in the sidebar (and, for a chat, sessions below).
  general: ["..X....", "XXXXXXX", "..X....", ".......", "....X..", "XXXXXXX", "....X.."],
  character: [".XX.XX.", "X..X..X", "X.....X", "X.....X", ".X...X.", "..X.X..", "...X..."],
  claude: ["...X...", ".X.X.X.", "..XXX..", "XXXXXXX", "..XXX..", ".X.X.X.", "...X..."],
  recap: [".X...X.", "XXXXXXX", "X.....X", "X.X.X.X", "X.....X", "X.X.X.X", "XXXXXXX"],
  system: ["XXXXXXX", "X.....X", "X.....X", "X.....X", "XXXXXXX", "...X...", ".XXXXX."],
  gallery: ["XXX.XXX", "X.X.X.X", "XXX.XXX", ".......", "XXX.XXX", "X.X.X.X", "XXX.XXX"],
  // The way back to the page before.
  back: ["...X...", "..X....", ".X.....", "XXXXXXX", ".X.....", "..X....", "...X..."],
  // The recap's numbers.
  done: ["......X", ".....XX", "X...XX.", "XX.XX..", ".XXX...", "..X....", "......."],
  busy: ["XXXXXXX", ".X...X.", "..X.X..", "...X...", "..XXX..", ".XXXXX.", "XXXXXXX"],
  last: ["..XXX..", ".X...X.", "X..X..X", "X..XX.X", "X.....X", ".X...X.", "..XXX.."],
  late: ["..XXX..", ".XX....", "XX.....", "XX...X.", "XX.....", ".XX....", "..XXX.."],
  sessions: ["XXXXXXX", "X.....X", "X.X.X.X", "X.....X", "XXXXXXX", ".XX....", ".X....."],
  approvals: ["XXXXXXX", "X.....X", "X....XX", "XX..X.X", "X.XX..X", ".X...X.", "..XXX.."],
  errors: ["....XX.", "...XXXX", "..XX.XX", ".XX.XX.", "XX.XX..", "XXXX...", ".XX...."],
  peak: ["...XXX.", "..XXX..", ".XXX...", "XXXXXX.", "...XXX.", "..XX...", ".XX...."],
  tokens: ["..XXX..", ".X...X.", "X.XXX.X", "X..X..X", "X..X..X", ".X...X.", "..XXX.."],
  // The memory pages': to edit a note, to delete it, to write in an empty one; and in the bar
  // over the box for what to change, done (above), not done, undone.
  pencil: ["....XX.", "...X..X", "..X..X.", ".X..X..", "X..X...", "X.X....", "XX....."],
  trash: ["..XXX..", "XXXXXXX", ".......", ".XXXXX.", ".X.X.X.", ".X.X.X.", ".XXXXX."],
  plus: ["...X...", "...X...", "...X...", "XXXXXXX", "...X...", "...X...", "...X..."],
  info: ["..XXX..", ".X...X.", "X..X..X", "X.....X", "X..X..X", ".X.X.X.", "..XXX.."],
  undo: ["..X....", ".XX....", "XXXXXX.", ".XX...X", "..X...X", "......X", "..XXXX."],
};

/** One of ICONS as an inline SVG in the text's colour (`.pix` in settings.css). */
export function icon(name) {
  const rows = ICONS[name];
  const rects = rows.flatMap((row, y) => [...row].map((c, x) => (c === "X" ? `<rect x="${x}" y="${y}" width="1" height="1"/>` : "")));
  return `<svg class="pix" viewBox="0 0 ${rows[0].length} ${rows.length}" aria-hidden="true">${rects.join("")}</svg>`;
}
