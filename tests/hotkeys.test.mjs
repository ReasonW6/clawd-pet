// The permission bubble's hotkeys as the pet and the settings page read them (ui/hotkeys.js),
// which has to agree with src-tauri/src/hotkeys.rs. Run with `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";

const { comboOf, hotkeyFor, sameCombo, heldMods, comboKey } = await import("../ui/hotkeys.js");

test("a combo is read as hotkeys.rs `parse` reads it", () => {
  // The cases of hotkeys.rs `parses_combos`, written the one way.
  assert.equal(comboOf("Ctrl+Shift+Y"), "ctrl+shift+Y");
  assert.equal(comboOf("alt + 7"), "alt+7");
  assert.equal(comboOf("Win+Ctrl+F1"), "ctrl+win+F1");
  assert.equal(comboOf("ctrl+f24"), "ctrl+F24");
});

test("one hotkeys.rs can't hold is none", () => {
  // The cases of hotkeys.rs `refuses_what_it_cannot_hold`.
  for (const s of ["", "Y", "Shift+Y", "Ctrl+Ctrl+Y", "Ctrl+Meta+Y", "Ctrl+", "Ctrl+F0", "Ctrl+F25", "Ctrl+F01", "Ctrl+Space", "Ctrl+YY"]) {
    assert.equal(comboOf(s), null, s);
  }
});

test("an action has its hotkey only while they are on, and only the first of two the same", () => {
  const keys = { enabled: true, allow: "Ctrl+Shift+Y", deny: "shift + ctrl + y", always: "Ctrl+Alt+A" };
  assert.equal(hotkeyFor(keys, "allow"), "Ctrl+Shift+Y");
  // As hotkeys.rs `a_combo_twice_counts_once`: the later one holds nothing.
  assert.equal(hotkeyFor(keys, "deny"), "");
  assert.equal(hotkeyFor(keys, "always"), "Ctrl+Alt+A");
  assert.equal(hotkeyFor({ ...keys, enabled: false }, "allow"), "");
  assert.equal(hotkeyFor({ ...keys, allow: "Y" }, "allow"), "");
  // One it can't hold takes nothing from the one after it, though both read the same once
  // tidied up ("Ctrl+Ctrl+Y" has Ctrl twice, so hotkeys.rs holds none for it).
  assert.equal(hotkeyFor({ ...keys, allow: "Ctrl+Ctrl+Y", deny: "Ctrl+Y" }, "deny"), "Ctrl+Y");
  assert.equal(hotkeyFor({ ...keys, allow: "" }, "deny"), "shift + ctrl + y");
  assert.equal(hotkeyFor(undefined, "allow"), "");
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
  assert.equal(comboOf([...heldMods({ ctrlKey: true, shiftKey: true }), comboKey({ code: "KeyY" })].join("+")), "ctrl+shift+Y");
});
