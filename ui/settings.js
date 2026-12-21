// The settings page (settings.html): starts each part of it once the config is in. The parts
// are settings-*.js, one for each tab or what several share: the config and its saving
// (settings-config.js), the page's own controls (settings-controls.js), its pages
// (settings-nav.js). This file keeps only the window's own buttons and the way back.

import { $ } from "./settings-kit.js";
import { config, loadConfig, saveNow } from "./settings-config.js";
import { askFirst, dropdown } from "./settings-controls.js";
import { showTab } from "./settings-nav.js";
import { bindFields, refreshOutputs, showNeeds, onConfig } from "./settings-fields.js";
import { bindBirthday, renderSleepWindows } from "./settings-character.js";
import { pathList, initFullscreenExclude, initGitWatch, initStatusline, showHooks, initAutostart } from "./settings-system.js";
import { initHotkeys } from "./settings-hotkeys.js";
import { initAi } from "./settings-ai.js";
import { initPersona } from "./settings-persona.js";
import { initMemory, unsaved } from "./settings-memory.js";
import { initAbout } from "./settings-about.js";
import { initRecap } from "./settings-recap.js";
import { initGallery } from "./settings-gallery.js";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const { getCurrentWindow } = window.__TAURI__.window;

// ---------------------------------------------------------------- window

$("win-min").onclick = () => getCurrentWindow().minimize();
// Closed with words still being typed, they're saved first; a note not yet put away is
// asked about, as it would be lost.
$("win-close").onclick = async () => {
  if (unsaved() && !(await askFirst({ title: "还有没保存的笔记", text: "正在写的笔记还没保存，关掉窗口它就没了。", ok: "不要了，关掉" }))) return;
  try {
    await saveNow();
  } catch {
    return; // "没保存上" stays up, with 重试
  }
  getCurrentWindow().close();
};

// The mouse's own back button and Alt+Left go back from a page within another, as its back
// button does (settings-nav.js). Not with words written that aren't saved yet: the button is for
// that, a press of the mouse's side button by mistake isn't.
const goBack = (e) => {
  const back = document.querySelector("section.active .back");
  if (!back || $("confirm").open || unsaved()) return;
  e.preventDefault();
  back.click();
};
addEventListener("mouseup", (e) => e.button === 3 && goBack(e));
addEventListener("keydown", (e) => e.altKey && e.key === "ArrowLeft" && goBack(e));

// ---------------------------------------------------------------- boot

async function boot() {
  document.querySelectorAll("select").forEach(dropdown);
  await loadConfig();
  bindFields();
  refreshOutputs();
  showNeeds();
  bindBirthday();
  listen("config", (e) => onConfig(e.payload));
  renderSleepWindows();
  pathList("folders", "add-folder", () => config.sys.folders);
  initFullscreenExclude();
  initGitWatch();
  showHooks(await invoke("hooks_installed"));
  initStatusline();
  initHotkeys();
  initAutostart();
  initAbout();
  initAi();
  initPersona();
  initMemory();
  initGallery();
  initRecap(showTab);
}

boot();
