// Which animation the pet shows, from what is going on: the order of priority, kept
// apart from the state it reads so that it can be tested (tests/pick-slug.test.mjs runs
// this file with node:vm, as gen-triggers does anims.js). A plain script, like the
// others: index.html loads it before pet.js, which calls it from desiredSlug.

/**
 * @param s what pet.js knows just now. The parts that take work, or do something, to
 *   find out are functions, called only when their branch is the one that wins:
 *   `peekSlug()`, `chatSlug()`, `dreamSlug()` and `patient()` (whether the waiting
 *   leader may still show its own waiting animation, which starts a timer).
 */
function pickSlug(s) {
  if (s.dragging) return s.dragAnim;
  if (s.perms.length) return s.perms[0].ask?.anim || s.anims.permission[0];
  if (s.tucked) return s.peekSlug();
  const lead = s.lead;
  if (s.oneShot?.force) return s.oneShot.slug;
  // Chatting, it stays at its desk with the user; the label still tells how Claude is doing.
  if (s.chat) return s.chatSlug();
  if (s.oneShot && !lead) return s.oneShot.slug;
  if (lead) {
    if (lead.state === "waiting") return s.patient() ? lead.waitAnim : s.anims.waiting[0];
    if (lead.state === "compacting") return s.anims.compacting[0];
    if (lead.subagents > 0) return s.anims.subagents[0];
    return lead.anim || s.anims.thinking[0];
  }
  if (s.asleep) return s.dreamSlug() || s.sleepAnim;
  return s.gazing ? s.anims.gaze[s.gazeDir] : s.idleBase;
}
