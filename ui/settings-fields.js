// The settings page's plain fields: every input marked data-key, saved as it is under that key of
// the config, what greys out until another switch is on (data-needs), and a setting the chat
// changed shown on the page.

import { el } from "./util.js";
import { $ } from "./settings-kit.js";
import { config, get, set, save, fromChat } from "./settings-config.js";

/** What the pages show anew after the switches change (showNeeds) and after the chat changed a
 *  setting (onConfig), each put here by its page: this file knows none of them. */
const needsShown = [];
const chatShown = [];
export const afterNeeds = (show) => needsShown.push(show);
export const afterChat = (show) => chatShown.push(show);

export function bindFields() {
  for (const input of document.querySelectorAll("[data-key]")) {
    const key = input.dataset.key;
    const isCheck = input.type === "checkbox";
    const isNumber = input.type === "number" || input.type === "range";
    if (isCheck) input.checked = get(key);
    else input.value = get(key);

    input.addEventListener("input", () => {
      let value = isCheck ? input.checked : input.value.trim();
      if (isNumber) {
        value = Math.round(Number(input.value));
        if (input.value === "" || Number.isNaN(value)) return;
        value = Math.min(input.max === "" ? Infinity : Number(input.max), Math.max(input.min === "" ? -Infinity : Number(input.min), value));
      }
      set(key, value);
      refreshOutputs();
      if (isCheck) showNeeds();
      save();
    });
    // Left emptied, or past its limits, a number box shows what was really kept.
    if (input.type === "number") input.addEventListener("change", () => (input.value = get(key)));
  }

  showClaudeEnd();
  for (const radio of document.querySelectorAll("input[name=claude-end]")) {
    radio.onchange = () => {
      config.claudeEnd = radio.value;
      save();
    };
  }
  for (const radio of document.querySelectorAll("input[name=liveliness]")) {
    radio.checked = Number(radio.value) === config.liveliness;
    radio.onchange = () => {
      config.liveliness = Number(radio.value);
      refreshOutputs();
      save();
    };
  }
}

function showClaudeEnd() {
  for (const radio of document.querySelectorAll("input[name=claude-end]")) radio.checked = radio.value === config.claudeEnd;
}

/** What each liveliness does, as pet.js has it (REST_SECONDS: the rest between scenes). */
const LIVELINESS_NOTES = [
  "很少自己动，两到四分钟才换个花样",
  "隔半分钟到一分钟换个花样",
  "十几二十秒就换个花样",
  "几秒就换个花样，停不下来",
];

export function refreshOutputs() {
  $("size-out").textContent = config.size;
  // How far along the slider is, for the part of it that is filled in.
  const size = document.querySelector('[data-key="size"]');
  size.style.setProperty("--at", (config.size - size.min) / (size.max - size.min));
  $("liveliness-note").textContent = LIVELINESS_NOTES[config.liveliness] ?? "";
}

/** The switch each data-needs names, by its name on the page. */
const NEEDS_NAMES = {
  "ai.enabled": "和它聊天",
  "memory.enabled": "记住我们的事",
  quota: "显示 Claude 额度",
  sleepEnabled: "按时睡觉",
  "sys.files": "文件动静",
  hideInFullscreen: "全屏时让开",
};

/** Greys out what is of no use until another switch is on (data-needs: its keys), out of
 *  reach and saying which switch. The status line relay, once in, can still be taken out. */
export function showNeeds() {
  for (const e of document.querySelectorAll("[data-needs]")) {
    const off = e.dataset.needs.split(" ").filter((key) => !get(key));
    e.classList.toggle("off", off.length > 0);
    e.inert = off.length > 0 && !(e.contains($("statusline")) && $("statusline").checked);
    const at = e.querySelector(".text") || (e.matches(".row") ? e : null);
    if (!at) continue;
    let note = at.querySelector(":scope > .needs");
    if (!off.length) {
      note?.remove();
      continue;
    }
    note ??= at.appendChild(el("small", "needs"));
    note.textContent = `要先打开「${NEEDS_NAMES[off[0]]}」`;
  }
  for (const show of needsShown) show();
}

/** What the chat may change (`change_setting` in main.rs), and what the pet's own card does
 *  (`claude_answer`). */
const CHAT_KEYS = ["nickname", "birthday", "chatty", "liveliness", "sleepEnabled", "size", "claudeEnd"];

/** The chat changed a setting (the `config` event comes only for that): the page shows
 *  it, and saves on top of it. */
export function onConfig(c) {
  for (const key of fromChat(c, CHAT_KEYS)) {
    const input = document.querySelector(`[data-key="${key}"]`);
    if (input?.type === "checkbox") input.checked = c[key];
    else if (input) input.value = c[key];
  }
  for (const radio of document.querySelectorAll("input[name=liveliness]")) radio.checked = Number(radio.value) === config.liveliness;
  showClaudeEnd();
  for (const show of chatShown) show();
  refreshOutputs();
  showNeeds();
}
