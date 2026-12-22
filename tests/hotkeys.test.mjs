// The permission bubble's hotkeys as the pet and the settings page read them (ui/hotkeys.js),
// which has to agree with src-tauri/src/hotkeys.rs. Run with `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";

const { hotkeyFor, sameCombo, heldMods, comboKey } = await import("../ui/hotkeys.js");

test("an action shows its hotkey only while the backend holds it", () => {
  const keys = { enabled: true, allow: "Ctrl+Shift+Y", deny: "Ctrl+Shift+N", always: "" };
  assert.equal(hotkeyFor(keys, ["allow", "deny"], "allow"), "Ctrl+Shift+Y");
  // Another program has it, so hotkeys.rs couldn't.
  assert.equal(hotkeyFor(keys, ["allow"], "deny"), "");
  // Nothing held: not told yet, or all let go while the settings take a new one.
  assert.equal(hotkeyFor(keys, [], "allow"), "");
  // Just cleared, and the backend's word on it still to come.
  assert.equal(hotkeyFor(keys, ["allow", "deny", "always"], "always"), "");
  assert.equal(hotkeyFor(undefined, ["allow"], "allow"), "");
});

test("combos compare the same however they are written", () => {
  assert.ok(sameCombo("shift+Ctrl+y", "Ctrl+Shift+Y"));
  assert.ok(sameCombo("Win + Alt + F2", "alt+win+f2"));
  assert.ok(!sameCombo("Ctrl+Y", "Ctrl+Shift+Y"));
  assert.ok(!sameCombo("", ""));
  assert.ok(!sameCombo("Ctrl+Y", undefined));
});

test("a key pressed is read by where it is, and the modifiers held in a combo's order", () => {
  assert.deepEqual(heldMods({}), []);
  assert.deepEqual(heldMods({ metaKey: true, shiftKey: true, ctrlKey: true, altKey: true }), ["Ctrl", "Alt", "Shift", "Win"]);
  assert.equal(comboKey({ code: "KeyY" }), "Y");
  assert.equal(comboKey({ code: "Digit7" }), "7");
  assert.equal(comboKey({ code: "F1" }), "F1");
  assert.equal(comboKey({ code: "F24" }), "F24");
  for (const code of ["F25", "F0", "Numpad1", "Space", "ShiftLeft", "Enter", "KeyYY"]) assert.equal(comboKey({ code }), null, code);
  // What comes of them is what hotkeys.rs takes.
  assert.equal([...heldMods({ ctrlKey: true, shiftKey: true }), comboKey({ code: "KeyY" })].join("+"), "Ctrl+Shift+Y");
});
