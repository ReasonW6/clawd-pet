// The permission bubble's hotkeys, for the pet (pet.js) and the settings page: which are shown,
// and how one is read from the keys pressed, as hotkeys.rs `parse` takes it. No page state in here.

/** The modifiers a combo may have, in the order a combo is written with them. */
const MODS = ["ctrl", "alt", "shift", "win"];

/** The hotkey for `action` to show on its button: its combo in `keys` (config.hotkeys), if the
 *  backend holds it now. `held`: the actions it does (the `hotkeys` event of hotkeys.rs), which
 *  leaves out what is switched off, what it can't take, and what another program has. */
export const hotkeyFor = (keys, held, action) => (held.includes(action) && keys?.[action]) || "";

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
