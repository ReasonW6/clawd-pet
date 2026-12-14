// The icons of the sites a reply points at (peek.js), by the site: the backend gets each from
// the site itself (ai/icons.rs), and here it is made small once and kept while the pet runs.
// Nothing of the page is touched before one is asked for.

import { hostOf } from "./cites.js";
import { MIN } from "./util.js";

/** Drawn this big (px), for a tile of 16 on a fine screen. */
const SIDE = 32;
/** Sites kept, at most, those asked for longest ago going first (each ask puts its site last). */
const KEPT = 200;
/** A site that gave none is asked again after this long. */
const AGAIN_MS = 10 * MIN;

/** By site: its icon as a small data URL, null for none, or the promise of either. */
const icons = new Map();
let fetchIcon = async () => null;

/** `get(url)`: the icon of the site page `url` is on as a data URL; null for none, undefined when
 *  it can't be asked for now. */
export function startIcons(get) {
  fetchIcon = get;
}

/** The icon of the site page `url` is on, if it is here already; null when the site has none,
 *  undefined while that isn't known. */
export function iconHere(url) {
  const host = hostOf(url);
  const icon = icons.get(host);
  if (icon === undefined || icon instanceof Promise) return undefined;
  // Used again: it goes last, as with iconOf.
  icons.delete(host);
  icons.set(host, icon);
  return icon;
}

/** The same once it is known, asked for only once for all the pages of a site. */
export function iconOf(url) {
  const host = hostOf(url);
  if (icons.has(host)) {
    // Asked for again: it goes last, to be let go of after the others.
    const icon = icons.get(host);
    icons.delete(host);
    icons.set(host, icon);
    return Promise.resolve(icon);
  }
  const coming = fetchIcon(url)
    .then((src) => (src ? small(src) : src))
    .catch(() => null)
    .then((icon) => {
      // Let go of meanwhile, to keep to KEPT, it isn't put back.
      if (icons.get(host) !== coming) return icon;
      if (icon === undefined) icons.delete(host);
      else icons.set(host, icon);
      // The network may have been down.
      if (icon === null) setTimeout(() => icons.get(host) === null && icons.delete(host), AGAIN_MS);
      return icon;
    });
  icons.set(host, coming);
  if (icons.size > KEPT) icons.delete(icons.keys().next().value);
  return coming;
}

/** Picture `src` in a square of SIDE, as a PNG. */
async function small(src) {
  const img = new Image();
  img.src = src;
  await img.decode();
  const { naturalWidth: w, naturalHeight: h } = img;
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = SIDE;
  const k = w && h ? SIDE / Math.max(w, h) : 0;
  const pen = canvas.getContext("2d");
  pen.imageSmoothingQuality = "high";
  // A drawing (SVG) may not say how big it is: it fills the square.
  if (k) pen.drawImage(img, (SIDE - w * k) / 2, (SIDE - h * k) / 2, w * k, h * k);
  else pen.drawImage(img, 0, 0, SIDE, SIDE);
  return canvas.toDataURL("image/png");
}
