// The files the user gives the chat (chat.js), as little chips with their names: in the box
// for the next message, where each can be taken out again, and on the message they went
// with. What is in them stays in the backend (ai/files.rs). No page state in here.

import { el } from "./util.js";
import { art } from "./steps.js";

/** Whether `text` may have the path of a file or a folder in it, for the backend to look. */
export const mayNameFile = (text) => /(?:^|[^a-z0-9])(?:[a-z]:|~)[\\/]/i.test(text);

/** The name of the file at `path`. */
export const nameOf = (path) => path.split(/[\\/]/).filter(Boolean).pop() || path;

/** "800 B", "12 KB", "3.4 MB". */
export function sizeText(bytes) {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}

/** `name` in two, so that a long one can be cut in the middle and still say what kind of
 *  file it is. */
export function nameParts(name) {
  const tail = Math.min(name.length >> 1, 4 + (/\.[^.]{1,8}$/.exec(name)?.[0].length ?? 0));
  return [name.slice(0, name.length - tail), name.slice(name.length - tail)];
}

/** What a file's chip says beside its name. */
function about(f) {
  if (f.pending) return "在读…";
  if (f.error) return "读不了";
  return f.kind === "folder" ? "文件夹" : sizeText(f.size);
}

/** The files whose chips have been drawn. */
const SHOWN = new WeakSet();

const DRAWN = { text: "doc", picture: "picture", pdf: "pdf", folder: "folder" };

/** The chips for `files`; null when there are none. `drop`, if they can be taken out: called
 *  with the one that was. */
export function chips(files, drop = null) {
  if (!files.length) return null;
  const box = el("div", "files");
  for (const f of files) {
    const chip = el("span", "chip");
    // Pops in once, not each time the row is drawn again.
    chip.classList.toggle("fresh", !SHOWN.has(f));
    SHOWN.add(f);
    chip.classList.toggle("bad", Boolean(f.error));
    chip.classList.toggle("pending", Boolean(f.pending));
    chip.innerHTML = `<span class="ico">${art(f.error ? "broken" : (DRAWN[f.kind] ?? "doc"))}</span>`;
    const name = el("span", "name");
    name.append(...nameParts(f.name).map((part) => el("span", "", part)));
    // A picture has a card that shows it (chat.js), also by the keyboard; others say where they are.
    const picture = f.kind === "picture" && Boolean(f.id);
    chip.classList.toggle("pic", picture);
    if (picture) {
      chip.file = f;
      name.role = "button";
      name.tabIndex = 0;
      name.ariaLabel = `看图：${f.name}`;
    } else chip.title = [f.path, f.error].filter(Boolean).join("\n");
    chip.append(name, el("small", "", about(f)));
    if (drop) {
      const x = el("button", "drop", "×");
      x.title = "不给它看了";
      // As on the copy button: the focus stays in the box.
      x.addEventListener("mousedown", (e) => e.preventDefault());
      x.onclick = (e) => {
        e.stopPropagation();
        drop(f);
      };
      chip.append(x);
    }
    box.append(chip);
  }
  return box;
}
