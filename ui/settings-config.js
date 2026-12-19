// The settings page's config (settings.js and its settings-*.js): the copy the page edits, read and
// set by key ("ai.enabled"), and how it is saved: a moment after a change, one write after the
// other, with a change the chat made meanwhile kept in it (fromChat).

import { $ } from "./settings-kit.js";

const { invoke } = window.__TAURI__.core;

/** The config the page shows and edits; set once by loadConfig. */
export let config;

/** The config as the backend has it, for the page to start from. */
export async function loadConfig() {
  config = await invoke("get_config");
  config.sys.folders ??= [];
  known = structuredClone(config);
}

export const get = (path) => path.split(".").reduce((o, k) => o[k], config);
export const set = (path, value) => {
  const keys = path.split(".");
  const last = keys.pop();
  keys.reduce((o, k) => o[k], config)[last] = value;
};

// ---------------------------------------------------------------- saving

let saveTimer;
let savedTimer;
/** The config as the backend last had it, by this page's saves and the chat's changes:
 *  a chat change shows only in the keys it changed, not over an edit still unsaved. */
let known;

/** The save in flight, if any. */
let saving = null;

/** Saves a moment after the last change; `ms` later for words being typed (TYPING_MS). */
export function save(ms = 150) {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => {
    saveTimer = 0;
    saving = after(saving);
  }, ms);
}

/** A long text box (a persona, the instructions, a prompt) saves once typing pauses this
 *  long, or as soon as it is left: not to disk, and to the pet, at every pause between words. */
export const TYPING_MS = 600;
document.addEventListener("focusout", (e) => {
  if (saveTimer && e.target.matches?.("textarea, input[type=text]")) saveNow().catch(() => {});
});

/** A write once the one before it is through: the backend takes them on threads of its
 *  own, where a later one could otherwise land first and be overwritten. */
function after(previous) {
  const next = Promise.resolve(previous)
    .catch(() => {})
    .then(write);
  // Said on the page (showSaved); one that waits for it (saveNow) still hears of it.
  next.catch(() => {});
  return next;
}

/** How many changes the chat has made (fromChat), so that a save knows if one came meanwhile. */
let chatChanges = 0;

async function write() {
  const sent = structuredClone(config);
  const changes = chatChanges;
  try {
    await invoke("set_config", { config });
  } catch (e) {
    // Not saved: the backend still has what it had, so a change from the chat meanwhile
    // shows only in the keys it changed, and "重试" saves the edits that didn't go.
    showSaved(String(e));
    throw e;
  }
  if (changes === chatChanges) known = sent;
  // The chat changed a setting while this was on its way, which this may have written over:
  // again, with the chat's change in it (fromChat put it in `config`).
  else save();
  showSaved();
}

/** "已保存" for a moment; a save that failed stays, with why and a way to try again. */
function showSaved(error = "") {
  const box = $("saved");
  clearTimeout(savedTimer);
  box.classList.toggle("bad", !!error);
  box.firstElementChild.textContent = error ? `没保存上：${error}` : "已保存";
  $("saved-retry").hidden = !error;
  box.classList.add("show");
  if (!error) savedTimer = setTimeout(() => box.classList.remove("show"), 1500);
}

$("saved-retry").onclick = () => save();

/** Saves what is waiting to be saved now, for a command that goes by the saved config. */
export async function saveNow() {
  // A save may ask for another as it ends (write, when the chat changed something meanwhile):
  // that one too.
  do {
    if (saveTimer) {
      clearTimeout(saveTimer);
      saveTimer = 0;
      saving = after(saving);
    }
    await saving;
  } while (saveTimer);
}

/** The chat changed a setting (`c`: the config as the backend has it now): of `keys`, those it
 *  changed go into the page's config, over an edit still unsaved in any other; returned, for
 *  the page to show them. A save under way then goes again, with them in it. */
export function fromChat(c, keys) {
  const changed = keys.filter((key) => c[key] !== known[key]);
  for (const key of changed) config[key] = c[key];
  known = structuredClone(c);
  chatChanges++;
  return changed;
}
