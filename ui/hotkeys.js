// The permission bubble's hotkeys as hotkeys.rs takes them, for the pet (pet.js) and the
// settings page. No page state in here.

/** The modifiers a combo may have, in the order a combo is written with them. */
const MODS = ["ctrl", "alt", "shift", "win"];

/** A combo written the one way (`ctrl+shift+Y`) as hotkeys.rs `parse` takes it, or null for
 *  one it can't hold: no Ctrl, Alt or Win, a modifier it doesn't know or twice, or a key
 *  that isn't a letter, a digit or F1–F24. */
export function comboOf(text) {
  const parts = text.split("+").map((x) => x.trim().toLowerCase());
  const key = parts.pop().toUpperCase();
  if (parts.some((m, i) => !MODS.includes(m) || parts.indexOf(m) !== i)) return null;
  if (!["ctrl", "alt", "win"].some((m) => parts.includes(m))) return null;
  if (!/^(?:[A-Z0-9]|F(?:[1-9]|1\d|2[0-4]))$/.test(key)) return null;
  return [...MODS.filter((m) => parts.includes(m)), key].join("+");
}

/** The hotkey for `action` of `keys` (config.hotkeys), as the backend holds it: none while
 *  they are off, for a combo it can't hold, nor for one an action before it already has
 *  (hotkeys.rs, `combos`). */
export function hotkeyFor(keys, action) {
  if (!keys?.enabled || !keys[action]) return "";
  const combo = comboOf(keys[action]);
  if (!combo) return "";
  const order = ["allow", "deny", "always"];
  const twin = order.slice(0, order.indexOf(action)).some((a) => keys[a] && comboOf(keys[a]) === combo);
  return twin ? "" : keys[action];
}

/** Whether two combos are the same written either way, so that "shift+Ctrl+y" and
 *  "Ctrl+Shift+Y" compare the same; an empty one is the same as none. */
export function sameCombo(a, b) {
  const norm = (c) => {
    const parts = c.split("+").map((x) => x.trim().toLowerCase());
    const key = parts.pop();
    return [...MODS.filter((m) => parts.includes(m)), key].join("+");
  };
  return Boolean(a && b) && norm(a) === norm(b);
}

/** The modifiers held in a key event, as a combo is written with them. */
export const heldMods = (e) => [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Win"].filter(Boolean);

/** The key of a key event a combo can end with: a letter, a digit or F1–F24, by where it is on
 *  the keyboard (`code`), so that any layout gives the same combo; null for any other. */
export function comboKey(e) {
  const m = /^(?:Key([A-Z])|Digit([0-9])|(F(?:[1-9]|1[0-9]|2[0-4])))$/.exec(e.code);
  return m && (m[1] || m[2] || m[3]);
}
