// The parts of the chat's prompt the settings page lets the user rewrite (`ai_prompts`), and
// how it tells when a part's default changed under a rewrite. No page state in here.

/** A short hash of a default text (FNV-1a, 32 bits), to tell when it changed. */
export function promptHash(text) {
  let h = 0x811c9dc5;
  for (const c of text) {
    h ^= c.codePointAt(0);
    h = Math.imul(h, 0x01000193) >>> 0;
  }
  return h.toString(16).padStart(8, "0");
}

/** A part that goes out either way, so that emptied is its default again. */
export const keptPart = (p) => p.group === "工具说明" || p.key === "instructions";

/** Whether part `p`'s rewrite (in `prompts`) was made against a default that has changed
 *  since (its hash in `bases`). */
export const stalePart = (prompts, bases, p) => p.key in prompts && bases[p.key] !== promptHash(p.text);

/** Brings `bases` (the hash of the default each rewrite in `prompts` was made against) up to
 *  date with `parts`, as sent now: a rewrite from before bases were kept was made against the
 *  default of the time, as far as anyone knows; the base of a rewrite gone goes too. Rewrites
 *  of parts no longer sent stay, until the user has seen them. Whether anything changed. */
export function syncBases(prompts, bases, parts) {
  let dirty = false;
  for (const key of Object.keys(bases)) {
    if (!(key in prompts)) {
      delete bases[key];
      dirty = true;
    }
  }
  for (const p of parts) {
    if (p.key in prompts && !(p.key in bases)) {
      bases[p.key] = promptHash(p.text);
      dirty = true;
    }
  }
  return dirty;
}
