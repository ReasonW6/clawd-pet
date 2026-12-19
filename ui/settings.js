const { invoke } = window.__TAURI__.core;
const { emitTo, listen } = window.__TAURI__.event;
const { getCurrentWindow } = window.__TAURI__.window;

const $ = (id) => document.getElementById(id);
let config;

const get = (path) => path.split(".").reduce((o, k) => o[k], config);
const set = (path, value) => {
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

function save() {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => {
    saveTimer = 0;
    saving = after(saving);
  }, 150);
}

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

/** How many changes the chat has made (onConfig), so that a save knows if one came meanwhile. */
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

$("saved-retry").onclick = save;

/** Saves what is waiting to be saved now, for a command that goes by the saved config. */
async function saveNow() {
  if (saveTimer) {
    clearTimeout(saveTimer);
    saveTimer = 0;
    saving = after(saving);
  }
  await saving;
}

// ---------------------------------------------------------------- helpers

function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

// Little icons, drawn on a pixel grid like the pet.
const ICONS = {
  // The pages', in the sidebar (and, for a chat, sessions below).
  general: ["..X....", "XXXXXXX", "..X....", ".......", "....X..", "XXXXXXX", "....X.."],
  character: [".XX.XX.", "X..X..X", "X.....X", "X.....X", ".X...X.", "..X.X..", "...X..."],
  claude: ["...X...", ".X.X.X.", "..XXX..", "XXXXXXX", "..XXX..", ".X.X.X.", "...X..."],
  recap: [".X...X.", "XXXXXXX", "X.....X", "X.X.X.X", "X.....X", "X.X.X.X", "XXXXXXX"],
  system: ["XXXXXXX", "X.....X", "X.....X", "X.....X", "XXXXXXX", "...X...", ".XXXXX."],
  gallery: ["XXX.XXX", "X.X.X.X", "XXX.XXX", ".......", "XXX.XXX", "X.X.X.X", "XXX.XXX"],
  // The way back to the page before.
  back: ["...X...", "..X....", ".X.....", "XXXXXXX", ".X.....", "..X....", "...X..."],
  // The recap's numbers.
  done: ["......X", ".....XX", "X...XX.", "XX.XX..", ".XXX...", "..X....", "......."],
  busy: ["XXXXXXX", ".X...X.", "..X.X..", "...X...", "..XXX..", ".XXXXX.", "XXXXXXX"],
  last: ["..XXX..", ".X...X.", "X..X..X", "X..XX.X", "X.....X", ".X...X.", "..XXX.."],
  late: ["..XXX..", ".XX....", "XX.....", "XX...X.", "XX.....", ".XX....", "..XXX.."],
  sessions: ["XXXXXXX", "X.....X", "X.X.X.X", "X.....X", "XXXXXXX", ".XX....", ".X....."],
  approvals: ["XXXXXXX", "X.....X", "X....XX", "XX..X.X", "X.XX..X", ".X...X.", "..XXX.."],
  errors: ["....XX.", "...XXXX", "..XX.XX", ".XX.XX.", "XX.XX..", "XXXX...", ".XX...."],
  peak: ["...XXX.", "..XXX..", ".XXX...", "XXXXXX.", "...XXX.", "..XX...", ".XX...."],
  tokens: ["..XXX..", ".X...X.", "X.XXX.X", "X..X..X", "X..X..X", ".X...X.", "..XXX.."],
  // The memory pages': to edit a note, to delete it, to write in an empty one; and in the bar
  // over the box for what to change, done (above), not done, undone.
  pencil: ["....XX.", "...X..X", "..X..X.", ".X..X..", "X..X...", "X.X....", "XX....."],
  trash: ["..XXX..", "XXXXXXX", ".......", ".XXXXX.", ".X.X.X.", ".X.X.X.", ".XXXXX."],
  plus: ["...X...", "...X...", "...X...", "XXXXXXX", "...X...", "...X...", "...X..."],
  info: ["..XXX..", ".X...X.", "X..X..X", "X.....X", "X..X..X", ".X.X.X.", "..XXX.."],
  undo: ["..X....", ".XX....", "XXXXXX.", ".XX...X", "..X...X", "......X", "..XXXX."],
};

/** On the button that sends: the chat's (`SEND_ICON` in chat.js), the one drawn in lines. */
const SEND_ICON = '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M14.5 2v7.25H1.25M5.75 5.25l-4.5 4 4.5 4"/></svg>';

function icon(name) {
  const rows = ICONS[name];
  const rects = rows.flatMap((row, y) => [...row].map((c, x) => (c === "X" ? `<rect x="${x}" y="${y}" width="1" height="1"/>` : "")));
  return `<svg class="pix" viewBox="0 0 ${rows[0].length} ${rows.length}" aria-hidden="true">${rects.join("")}</svg>`;
}

/** Asks before something that can't be brought back: true once the user says go ahead. */
function askFirst({ title, text, ok }) {
  const dialog = $("confirm");
  $("confirm-title").textContent = title;
  $("confirm-text").textContent = text;
  $("confirm-ok").textContent = ok;
  // Esc leaves it as it was.
  dialog.returnValue = "";
  dialog.showModal();
  return new Promise((resolve) =>
    dialog.addEventListener(
      "close",
      () => {
        // A right-click menu in it goes with it.
        if (menu && dialog.contains(menu.pop)) closeMenu();
        resolve(dialog.returnValue === "ok");
      },
      { once: true },
    ),
  );
}

function removeButton(onClick) {
  const b = el("button", "icon");
  b.title = "移除";
  b.append(el("i", "glyph-x"));
  b.onclick = onClick;
  return b;
}

// ---------------------------------------------------------------- drop-downs

// A <select> pops up a square list no CSS reaches, so each gets a button and a list of
// our own. The select stays underneath with the value: setting it from code shows, and
// picking from the list fires its change event.

const selectValue = Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value");
/** The list that is open: { select, button, pop }. */
let dropped = null;

function dropdown(select) {
  const button = el("button", "dropdown");
  const label = el("span");
  button.append(label, el("i", "chevron"));
  select.classList.add("native");
  select.after(button);
  const show = () => {
    const option = select.selectedOptions[0];
    label.textContent = option?.textContent ?? "";
    button.classList.toggle("placeholder", !option || option.hidden);
    button.hidden = select.hidden;
  };
  Object.defineProperty(select, "value", {
    get: () => selectValue.get.call(select),
    set: (v) => {
      selectValue.set.call(select, v);
      show();
    },
  });
  // An open list was made from the options as they were: it goes once they change.
  new MutationObserver(() => {
    if (dropped?.select === select) closeDropdown();
    show();
  }).observe(select, { childList: true, subtree: true, attributes: true, attributeFilter: ["hidden"] });
  button.onclick = () => (dropped?.select === select ? closeDropdown() : openDropdown(select, button));
  // The arrows open it, as they would a select.
  button.onkeydown = (e) => {
    if ((e.key === "ArrowDown" || e.key === "ArrowUp") && dropped?.select !== select) {
      e.preventDefault();
      openDropdown(select, button);
    }
  };
  show();
}

function openDropdown(select, button) {
  closeDropdown();
  const pop = el("div", "dropdown-pop");
  const list = el("div", "dropdown-list");
  /** Each group's heading and items, to hide the heading of one filtered empty. */
  const groups = [];
  const items = [];
  // The focus goes back to the button (unless what the change opens takes it).
  const pick = (value) => {
    closeDropdown(true);
    if (value === select.value) return;
    select.value = value;
    select.dispatchEvent(new Event("change"));
  };
  const add = (option, group) => {
    if (option.hidden || option.disabled) return;
    const item = el("div", "dropdown-item", option.textContent);
    item.classList.toggle("selected", option.selected);
    item.onclick = () => pick(option.value);
    // Without scrolling: an item scrolled under a still mouse would mark the next one.
    item.onmousemove = () => mark(items.indexOf(item), false);
    item.value = option.value;
    // An option marked data-keep ("自己填…") stays through any search.
    item.keep = "keep" in option.dataset;
    items.push(item);
    group?.items.push(item);
    list.append(item);
  };
  for (const child of select.children) {
    if (child.tagName !== "OPTGROUP") {
      add(child);
      continue;
    }
    const group = { head: el("div", "dropdown-group", child.label), items: [] };
    groups.push(group);
    list.append(group.head);
    for (const option of child.children) add(option, group);
  }
  // Keyboard: the arrows move a mark, Enter picks it.
  // Unshown at first, but the arrows move on from the selected one.
  let marked = items.findIndex((item) => item.classList.contains("selected"));
  const mark = (i, scroll = true) => {
    items[marked]?.classList.remove("marked");
    marked = i;
    const item = items[i];
    if (!item) return;
    item.classList.add("marked");
    if (!scroll) return;
    if (item.offsetTop < list.scrollTop) list.scrollTop = item.offsetTop;
    else if (item.offsetTop + item.offsetHeight > list.scrollTop + list.clientHeight) list.scrollTop = item.offsetTop + item.offsetHeight - list.clientHeight;
  };
  const step = (by) => {
    const shown = items.filter((item) => !item.hidden);
    if (!shown.length) return;
    const at = shown.indexOf(items[marked]);
    mark(items.indexOf(shown[at < 0 ? (by > 0 ? 0 : shown.length - 1) : (at + by + shown.length) % shown.length]));
  };
  pop.onkeydown = (e) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") step(e.key === "ArrowDown" ? 1 : -1);
    else if (e.key === "Enter" && items[marked] && !items[marked].hidden) pick(items[marked].value);
    else if (e.key === "Escape") closeDropdown(true);
    // From the button, so that Tab goes on to the control after it.
    else if (e.key === "Tab") return closeDropdown(true);
    else return;
    e.preventDefault();
  };
  // A select marked data-search (the models) can be searched once its list is long.
  let search;
  if ("search" in select.dataset && items.length > 12) {
    search = el("input");
    search.type = "search";
    search.placeholder = "搜索…";
    search.oninput = () => {
      const q = search.value.trim().toLowerCase();
      for (const item of items) item.hidden = !!q && !item.keep && !item.textContent.toLowerCase().includes(q);
      for (const g of groups) g.head.hidden = g.items.every((item) => item.hidden);
      mark(-1);
      step(1);
    };
    pop.append(search);
  }
  pop.append(list);
  pop.tabIndex = -1;
  // Tabbing away closes it; the button's own click does that itself.
  pop.addEventListener("focusout", (e) => {
    if (!pop.contains(e.relatedTarget) && e.relatedTarget !== button) closeDropdown();
  });
  document.body.append(pop);

  // Below the button, or above it where there is more room there.
  const r = button.getBoundingClientRect();
  const extra = pop.offsetHeight - list.offsetHeight; // borders, padding, search box
  const below = innerHeight - r.bottom - 10;
  const above = r.top - 46; // under the title bar
  const up = below < 220 && above > below;
  list.style.maxHeight = `${Math.min(320, (up ? above : below) - extra)}px`;
  pop.style.minWidth = `${r.width}px`;
  pop.style.left = `${Math.max(8, Math.min(r.left, innerWidth - pop.offsetWidth - 8))}px`;
  if (up) pop.style.bottom = `${innerHeight - r.top + 4}px`;
  else pop.style.top = `${r.bottom + 4}px`;
  const selected = list.querySelector(".selected");
  if (selected) list.scrollTop = selected.offsetTop - (list.clientHeight - selected.offsetHeight) / 2;
  (search || pop).focus();
  button.classList.add("open");
  dropped = { select, button, pop };
}

/** `refocus`: give the focus back to the button, as after Escape. */
function closeDropdown(refocus = false) {
  if (!dropped) return;
  // Cleared first: removing the list may lose it the focus, which closes it again.
  const { pop, button } = dropped;
  dropped = null;
  pop.remove();
  button.classList.remove("open");
  if (refocus) button.focus();
}

// Clicking elsewhere, scrolling the page or leaving the window closes the list.
document.addEventListener("mousedown", (e) => {
  if (dropped && !dropped.pop.contains(e.target) && !dropped.button.contains(e.target)) closeDropdown();
});
document.querySelector("main").addEventListener("scroll", () => closeDropdown());
addEventListener("resize", () => closeDropdown());
addEventListener("blur", () => closeDropdown());

// ---------------------------------------------------------------- right click

// The browser's own menu never comes up: what is written in has one of the page's, looking like
// its lists, and so do words that can be copied. Anywhere else there is nothing to bring up.

/** The menu on show: `{ pop, items, mark, at, focus }`, `at` being the one marked and `focus` where
 *  the focus stayed. */
let menu = null;

function closeMenu() {
  menu?.pop.remove();
  menu?.focus?.removeAttribute("aria-activedescendant");
  menu?.focus?.removeAttribute("aria-controls");
  menu = null;
}

/** What can be done with what was clicked on, `{ text, act }` each. */
function menuItems(target) {
  const box = target.closest('textarea, input:is([type="text"], [type="password"], [type="number"], [type="search"])');
  if (!box) {
    // What went wrong can be copied whole, to look it up or pass it on.
    const words = getSelection().toString() || target.closest(".error, small.bad")?.innerText;
    // Not written, nothing is lost: there is nothing to say.
    return words ? [{ text: "复制", act: () => navigator.clipboard.writeText(words).catch(() => {}) }] : [];
  }
  if (box.disabled) return [];
  const picked = box.type !== "password" && getSelection().toString();
  return [
    picked && !box.readOnly && { text: "剪切", act: () => document.execCommand("cut") },
    picked && { text: "复制", act: () => document.execCommand("copy") },
    !box.readOnly && { text: "粘贴", act: () => pasteInto(box) },
    box.value && { text: "全选", act: () => box.select() },
  ].filter(Boolean);
}

async function pasteInto(box) {
  // The window lets the page read it without asking (main.rs, show_settings).
  const text = await navigator.clipboard.readText().catch(() => "");
  if (!text) return;
  box.focus();
  // As if typed: it can be undone, and the page hears of it.
  document.execCommand("insertText", false, box.tagName === "INPUT" ? text.trim().replace(/\s*[\r\n]+\s*/g, " ") : text);
}

function openMenu(x, y, choices) {
  const pop = el("div", "dropdown-pop menu");
  pop.role = "menu";
  pop.id = "context-menu";
  const items = choices.map(({ text, act }, i) => {
    const item = el("div", "dropdown-item", text);
    item.role = "menuitem";
    item.id = `context-menu-${i}`;
    item.onmousemove = () => mark(i);
    item.onclick = () => {
      closeMenu();
      act();
    };
    return item;
  });
  // The focus stays in the box, so that is what tells a screen reader which one is marked. Only a box:
  // other things, like the tabs, have an aria-controls of their own.
  const focus = document.activeElement?.matches("textarea, input") ? document.activeElement : null;
  focus?.setAttribute("aria-controls", pop.id);
  const mark = (at) => {
    menu.at = at;
    items.forEach((item, i) => item.classList.toggle("marked", i === at));
    focus?.setAttribute("aria-activedescendant", items[at].id);
  };
  menu = { pop, items, mark, at: -1, focus };
  pop.append(...items);
  // The focus, and what is picked, stay where they are; nor does a list under it close.
  pop.onmousedown = (e) => {
    e.preventDefault();
    e.stopPropagation();
  };
  // Over a confirmation, in it: with it open, nothing outside it is seen (askFirst).
  (document.querySelector("dialog[open]") ?? document.body).append(pop);
  // By the mouse, opening away from the sides it would run into.
  const at = (from, size, room) => Math.max(8, from + size > room - 8 ? from - size : from);
  pop.style.left = `${at(x, pop.offsetWidth, innerWidth)}px`;
  pop.style.top = `${at(y, pop.offsetHeight, innerHeight)}px`;
}

document.addEventListener("contextmenu", (e) => {
  e.preventDefault();
  if (menu?.pop.contains(e.target)) return;
  closeMenu();
  const items = menuItems(e.target);
  if (items.length) openMenu(e.clientX, e.clientY, items);
});
// A press elsewhere, scrolling or leaving the window closes it.
document.addEventListener("pointerdown", (e) => menu && !menu.pop.contains(e.target) && closeMenu(), true);
document.addEventListener("scroll", closeMenu, true);
addEventListener("resize", closeMenu);
addEventListener("blur", closeMenu);
// The keys are the menu's while it is open: the focus is still in the box.
document.addEventListener(
  "keydown",
  (e) => {
    // Gone with the confirmation it was in, the keys are the page's again.
    if (menu && !menu.pop.checkVisibility()) closeMenu();
    if (!menu) return;
    const { items, at, mark } = menu;
    if (e.key === "ArrowDown") mark((at + 1) % items.length);
    else if (e.key === "ArrowUp") mark((Math.max(at, 0) + items.length - 1) % items.length);
    else if (e.key === "Enter" && items[at]) items[at].click();
    else if (e.key === "Escape") closeMenu();
    else return closeMenu();
    e.preventDefault();
    e.stopPropagation();
  },
  true,
);

// ---------------------------------------------------------------- window

$("win-min").onclick = () => getCurrentWindow().minimize();
$("win-close").onclick = () => getCurrentWindow().close();

// ---------------------------------------------------------------- tabs

const navTabs = [...document.querySelectorAll("nav button")];
/** The icons of those pages that have one under another name. */
const TAB_ICONS = { ai: "sessions", about: "info" };
for (const tab of navTabs) {
  tab.insertAdjacentHTML("afterbegin", icon(TAB_ICONS[tab.dataset.tab] ?? tab.dataset.tab));
  tab.role = "tab";
  tab.id = `nav-${tab.dataset.tab}`;
  tab.setAttribute("aria-controls", `tab-${tab.dataset.tab}`);
  tab.ariaSelected = String(tab.classList.contains("active"));
  tab.tabIndex = tab.classList.contains("active") ? 0 : -1;
  tab.onclick = () => showTab(tab.dataset.tab);
  // Tab comes to the one shown; up and down go through them, as in a list of tabs.
  // Home and End go to the first and the last.
  tab.onkeydown = (e) => {
    const i = navTabs.indexOf(tab);
    const to = { ArrowDown: i + 1, ArrowUp: i - 1, Home: 0, End: navTabs.length - 1 }[e.key];
    if (to === undefined) return;
    e.preventDefault();
    const next = navTabs[(to + navTabs.length) % navTabs.length];
    next.focus();
    next.click();
  };
}
// A page with its own tab is that tab's panel. One gone to from inside another (the AI
// chat's provider, persona and memory pages) has no tab: it is a region named by its
// heading, without the link back.
for (const section of document.querySelectorAll("main section")) {
  const tab = $(`nav-${section.id.replace(/^tab-/, "")}`);
  if (tab) {
    section.role = "tabpanel";
    section.setAttribute("aria-labelledby", tab.id);
    continue;
  }
  section.role = "region";
  const h2 = section.querySelector("h2");
  const named = h2?.querySelector("[id]");
  if (named) section.setAttribute("aria-labelledby", named.id);
  else if (h2) section.ariaLabel = h2.textContent;
}

// The way back from a page within another: the button, the words beside it that say where to, the
// mouse's own back button, and Alt+Left.
for (const back of document.querySelectorAll("button.back")) {
  const from = back.nextElementSibling;
  back.innerHTML = icon("back");
  back.title = `返回「${from.textContent}」`;
  back.ariaLabel = back.title;
  back.onclick = from.onclick = () => backTo(back.dataset.back, back.dataset.under);
}
// Not with words written that aren't saved yet: the button is for that, a press of the mouse's
// side button by mistake isn't.
const goBack = (e) => {
  const back = document.querySelector("section.active .back");
  if (!back || $("confirm").open || unsaved()) return;
  e.preventDefault();
  back.click();
};
addEventListener("mouseup", (e) => e.button === 3 && goBack(e));
addEventListener("keydown", (e) => e.altKey && e.key === "ArrowLeft" && goBack(e));

// The links between pages have no href, so Tab and Enter reach them this way.
for (const link of document.querySelectorAll("a.row.more")) {
  link.tabIndex = 0;
  link.addEventListener("keydown", (e) => {
    if (e.key !== "Enter" && e.key !== " ") return;
    e.preventDefault();
    link.click();
  });
}

/** How far down each page was when it was left. */
const scrolled = {};

/** Shows a tab; a page within one (`memory` in `ai`) keeps its tab lit in the sidebar. */
function showTab(id, under = id) {
  const main = document.querySelector("main");
  scrolled[main.querySelector("section.active").id.slice("tab-".length)] = main.scrollTop;
  document.querySelectorAll("nav button, main section").forEach((e) => e.classList.remove("active"));
  for (const tab of navTabs) {
    tab.ariaSelected = String(tab.dataset.tab === under);
    tab.tabIndex = tab.dataset.tab === under ? 0 : -1;
  }
  document.querySelector(`nav button[data-tab="${under}"]`).classList.add("active");
  $(`tab-${id}`).classList.add("active");
  main.scrollTop = 0;
}

/** Back to the page this one was opened from, as far down as it was then. */
function backTo(id, under) {
  showTab(id, under);
  document.querySelector("main").scrollTop = scrolled[id] ?? 0;
}

// ---------------------------------------------------------------- simple fields

function bindFields() {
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
        value = Math.min(Number(input.max), Math.max(Number(input.min), value));
      }
      set(key, value);
      refreshOutputs();
      if (isCheck) showNeeds();
      save();
    });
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

function refreshOutputs() {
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
function showNeeds() {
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
  // Said only while the times are in use.
  showOverlap();
}

/** The days a month can have; February's 29th for those born on it. */
const MONTH_DAYS = [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

function bindBirthday() {
  const [month, day] = [$("birth-month"), $("birth-day")];
  month.append(new Option("不设置", ""));
  for (let m = 1; m <= 12; m++) month.append(new Option(`${m} 月`, String(m).padStart(2, "0")));
  for (let d = 1; d <= 31; d++) day.append(new Option(`${d} 日`, String(d).padStart(2, "0")));
  showBirthday();
  month.onchange = day.onchange = () => {
    fitDays();
    config.birthday = month.value ? `${month.value}-${day.value}` : "";
    save();
  };
}

function showBirthday() {
  const [month, day] = [$("birth-month"), $("birth-day")];
  const [m, d] = config.birthday ? config.birthday.split("-") : ["", "01"];
  month.value = m;
  day.value = d;
  fitDays();
}

/** Only the days the month has: one past them (31 for April) goes back to its last. */
function fitDays() {
  const [month, day] = [$("birth-month"), $("birth-day")];
  day.hidden = !month.value;
  const last = MONTH_DAYS[Number(month.value) - 1] ?? 31;
  for (const option of day.options) option.hidden = Number(option.value) > last;
  if (Number(day.value) > last) day.value = String(last);
}

/** What the chat may change (`change_setting` in main.rs), and what the pet's own card does
 *  (`claude_answer`). */
const CHAT_KEYS = ["nickname", "birthday", "chatty", "liveliness", "sleepEnabled", "size", "claudeEnd"];

/** The chat changed a setting (the `config` event comes only for that): the page shows
 *  it, and saves on top of it. */
function onConfig(c) {
  for (const key of CHAT_KEYS) {
    if (c[key] === known[key]) continue;
    config[key] = c[key];
    const input = document.querySelector(`[data-key="${key}"]`);
    if (input?.type === "checkbox") input.checked = c[key];
    else if (input) input.value = c[key];
  }
  for (const radio of document.querySelectorAll("input[name=liveliness]")) radio.checked = Number(radio.value) === config.liveliness;
  showClaudeEnd();
  showBirthday();
  refreshOutputs();
  showNeeds();
  known = structuredClone(c);
  chatChanges++;
}

// ---------------------------------------------------------------- sleep windows

/** "23:30" as minutes into the day. */
const minutesOf = (hm) => {
  const [h, m] = hm.split(":").map(Number);
  return h * 60 + m;
};

/** As pet.js takes a window: up to three hours is a nap (NAP_MAX_MINUTES), longer the night. */
const windowName = (w) => ((minutesOf(w.end) - minutesOf(w.start) + 1440) % 1440 <= 180 ? "午睡" : "夜里");

/** Whether two windows share a minute; each runs from its start up to its end, past midnight
 *  if the end comes first (inRange in util.js). */
function overlap(a, b) {
  const minutes = (w) => {
    const [from, to] = [minutesOf(w.start), minutesOf(w.end)];
    const set = new Set();
    for (let t = from; t !== to; t = (t + 1) % 1440) set.add(t);
    return set;
  };
  const inA = minutes(a);
  return [...minutes(b)].some((t) => inA.has(t));
}

/** Two windows that overlap: the pet goes by the first one listed meanwhile (sleepWindowAt). */
function showOverlap() {
  const list = config.sleepEnabled ? config.sleepWindows : [];
  let said = "";
  for (let i = 0; i < list.length && !said; i++) {
    for (let j = i + 1; j < list.length && !said; j++) {
      if (overlap(list[i], list[j])) said = `第 ${i + 1} 段和第 ${j + 1} 段时间重叠了，重叠的那会儿按第 ${i + 1} 段算`;
    }
  }
  $("sleep-overlap").textContent = said;
  $("sleep-overlap").hidden = !said;
}

function renderSleepWindows() {
  const box = $("sleep-windows");
  box.innerHTML = "";
  config.sleepWindows.forEach((w, i) => {
    const row = el("div", "item");
    const name = el("span", "name", windowName(w));
    name.title = "三小时以内的算午睡，只眯一会儿；更长的算夜里";
    const time = (field) => {
      const input = el("input");
      input.type = "time";
      input.value = w[field];
      input.onchange = () => {
        if (!input.value) return;
        w[field] = input.value;
        name.textContent = windowName(w);
        showOverlap();
        save();
      };
      return input;
    };
    row.append(
      name,
      time("start"),
      el("span", "", "到"),
      time("end"),
      el("span", "grow"),
      removeButton(() => {
        config.sleepWindows.splice(i, 1);
        renderSleepWindows();
        save();
      }),
    );
    box.append(row);
  });
  showOverlap();
}

$("add-sleep").onclick = () => {
  config.sleepWindows.push({ start: "12:30", end: "13:30" });
  renderSleepWindows();
  save();
};

// ---------------------------------------------------------------- folder lists

function pathList(boxId, addId, list) {
  const render = () => {
    const box = $(boxId);
    box.innerHTML = "";
    list().forEach((path, i) => {
      const row = el("div", "item");
      const text = el("span", "path", path);
      text.title = path;
      row.append(
        text,
        removeButton(() => {
          list().splice(i, 1);
          render();
          save();
        }),
      );
      box.append(row);
    });
  };
  $(addId).onclick = async () => {
    const path = await invoke("pick_folder");
    if (!path || list().includes(path)) return;
    list().push(path);
    render();
    save();
  };
  render();
}

// ---------------------------------------------------------------- full-screen exceptions

function initFullscreenExclude() {
  const list = config.fullscreenExclude;
  // Folded down to the first line of capsules until the user opens it.
  const fold = () => {
    const [box, toggle] = [$("fs-exclude"), $("fs-fold-toggle")];
    const open = $("fs-fold").classList.contains("open");
    toggle.hidden = false; // it takes room from the capsules, so measure with it shown
    const first = box.firstElementChild?.offsetTop;
    const below = [...box.children].filter((c) => c.offsetTop > first).length;
    // Out of reach of Tab while folded away.
    for (const c of box.children) c.inert = !open && c.offsetTop > first;
    toggle.hidden = below === 0;
    toggle.firstElementChild.textContent = open ? "收起" : `还有 ${below} 个`;
  };
  $("fs-fold-toggle").onclick = () => {
    $("fs-fold").classList.toggle("open");
    fold();
  };
  // Also measures once the tab is shown and whenever the window is resized.
  new ResizeObserver(fold).observe($("fs-exclude"));
  const render = () => {
    $("fs-exclude").innerHTML = "";
    list.forEach((name, i) => {
      const capsule = el("span", "capsule", name);
      capsule.append(
        removeButton(() => {
          list.splice(i, 1);
          render();
          save();
        }),
      );
      $("fs-exclude").append(capsule);
    });
    fold();
  };
  const add = (name) => {
    name = (name || "").trim().toLowerCase();
    if (!name) return;
    // "Chrome" and "chrome.exe" both mean the process chrome.exe.
    if (!name.includes(".")) name += ".exe";
    if (!list.includes(name)) list.push(name);
    $("fs-exclude-name").value = "";
    render();
    save();
  };
  $("fs-exclude-add").onclick = () => add($("fs-exclude-name").value);
  $("fs-exclude-name").onkeydown = (e) => e.key === "Enter" && add($("fs-exclude-name").value);
  $("fs-exclude-pick").onclick = async () => add(await invoke("pick_program"));
  render();
}

// ---------------------------------------------------------------- git

/** Says what went wrong under a row, in words first and then as it was told (`e`). */
function showError(id, words, e) {
  $(id).textContent = e === undefined ? "" : `${words}：${e}`;
  $(id).hidden = e === undefined;
}

async function initGitWatch() {
  const box = $("git-watch");
  box.checked = await invoke("git_watch_get");
  box.onchange = async () => {
    const on = box.checked;
    box.disabled = true;
    try {
      box.checked = await invoke("git_watch_set", { on });
      showError("git-error");
    } catch (e) {
      box.checked = !on;
      showError("git-error", on ? "没能改全局 git 配置" : "没能从全局 git 配置里拿掉", e);
    }
    box.disabled = false;
  };
}

// ---------------------------------------------------------------- status line relay

async function initStatusline() {
  const box = $("statusline");
  box.checked = await invoke("statusline_get");
  showNeeds();
  box.onchange = async () => {
    const install = box.checked;
    box.disabled = true;
    try {
      box.checked = await invoke("statusline_set", { install });
      showError("statusline-error");
    } catch (e) {
      box.checked = !install;
      showError("statusline-error", install ? "没能换上状态栏中继" : "没能把原来的状态栏换回来", e);
    }
    box.disabled = false;
    showNeeds();
  };
}

// ---------------------------------------------------------------- Claude Code hooks

function showHooks(installed) {
  $("hook-status").textContent = installed ? "已安装" : "未安装";
  $("hook-status").classList.toggle("on", installed);
  $("hook-toggle").textContent = installed ? "卸载" : "安装联动";
  $("hook-toggle").classList.toggle("primary", !installed);
  $("hook-toggle").onclick = async () => {
    const sure =
      !installed ||
      (await askFirst({
        title: "卸载 Claude Code 联动？",
        text: "会从 ~/.claude/settings.json 里拿掉桌宠的 hook（先备份）。之后它看不到 Claude 在忙什么，也不再弹权限气泡；回顾里不再有新的记录。",
        ok: "卸载",
      }));
    if (!sure) return;
    showError("hook-error");
    try {
      showHooks(await invoke("hooks_set", { install: !installed }));
    } catch (e) {
      showError("hook-error", installed ? "没能卸载联动" : "没能装上联动", e);
    }
  };
}

// ---------------------------------------------------------------- permission hotkeys

/** [action, button it stands for, note]; in config.hotkeys by action. */
const HOTKEYS = [
  ["allow", "允许"],
  ["deny", "拒绝"],
  ["always", "总是允许", "气泡上有这个按钮时才有用"],
];
const MODIFIERS = ["Control", "Alt", "Shift", "Meta"];
/** Each action's row: { keys, small, err }. */
const hotkeyRows = {};
/** The key capture going on: { action, mods }. */
let capturing = null;

/** A combo written the one way, so that "shift+Ctrl+y" and "Ctrl+Shift+Y" compare the same. */
function sameCombo(a, b) {
  const norm = (c) => {
    const parts = c.split("+").map((x) => x.trim().toLowerCase());
    const key = parts.pop();
    return [...["ctrl", "alt", "shift", "win"].filter((m) => parts.includes(m)), key].join("+");
  };
  return Boolean(a && b) && norm(a) === norm(b);
}

/** The action before `action` with the same combo: the pet holds it for that one only. */
const twinOf = (action, combo) => HOTKEYS.slice(0, HOTKEYS.findIndex(([a]) => a === action)).find(([other]) => sameCombo(config.hotkeys[other], combo));

const heldMods = (e) => [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Win"].filter(Boolean);

/** A key a hotkey can end with: a letter, a digit or F1–F24, by where it is on the
 *  keyboard, so that any layout gives the same combo. */
function comboKey(e) {
  const m = /^(?:Key([A-Z])|Digit([0-9])|(F(?:[1-9]|1[0-9]|2[0-4])))$/.exec(e.code);
  return m && (m[1] || m[2] || m[3]);
}

function initHotkeys() {
  for (const [action, name, note = ""] of HOTKEYS) {
    const text = el("span", "text");
    const small = el("small", "", note);
    text.append(el("b", "", name), small);
    const keys = el("button", "keys");
    keys.onclick = () => (capturing?.action === action ? endCapture() : startCapture(action));
    const row = el("div", "row");
    row.append(text, keys);
    const err = el("div", "error");
    err.hidden = true;
    $("hotkey-list").append(row, err);
    hotkeyRows[action] = { keys, small, note, err };
    drawKeys(action);
  }
  for (const key of ["bubbles", "hotkeys.enabled"]) document.querySelector(`[data-key="${key}"]`).addEventListener("input", showHotkeys);
  // While capturing, every key is for the capture (Tab and Enter too), not for the page.
  document.addEventListener("keydown", captureKey, true);
  document.addEventListener("keyup", (e) => {
    if (!capturing) return;
    capturing.mods = heldMods(e);
    drawKeys(capturing.action);
  }, true);
  window.addEventListener("blur", endCapture);
  showHotkeys();
}

/** The combos only matter with the bubbles on, and are set only with the hotkeys on. */
function showHotkeys() {
  $("hotkeys-card").hidden = !config.bubbles;
  $("hotkey-list").hidden = !config.hotkeys.enabled;
  if (!config.hotkeys.enabled) endCapture();
  for (const [action] of HOTKEYS) checkHotkey(action);
}

/** Says so under the combo when another program holds it. */
async function checkHotkey(action) {
  const combo = config.hotkeys[action];
  const twin = config.hotkeys.enabled && twinOf(action, combo);
  const problem = twin
    ? `和「${twin[1]}」的快捷键重复了，按下去算「${twin[1]}」，换一个吧`
    : config.hotkeys.enabled && combo
      ? await invoke("hotkey_check", { combo }).then(() => "", String)
      : "";
  // A newer combo may have been set meanwhile.
  if (combo === config.hotkeys[action]) showHotkeyError(action, problem);
}

function showHotkeyError(action, text) {
  const { keys, err } = hotkeyRows[action];
  err.textContent = text;
  err.hidden = !text;
  keys.classList.toggle("taken", Boolean(text));
}

/** The combo as key caps; while capturing, the modifiers held so far. */
function drawKeys(action) {
  const { keys } = hotkeyRows[action];
  const live = capturing?.action === action;
  keys.classList.toggle("capturing", live);
  keys.innerHTML = "";
  const parts = live ? capturing.mods : config.hotkeys[action].split("+").filter(Boolean);
  parts.forEach((part, i) => {
    if (i) keys.append(el("span", "plus", "+"));
    keys.append(el("kbd", "", part));
  });
  if (live) {
    if (parts.length) keys.append(el("span", "plus", "+"));
    else keys.append(el("span", "waiting", "按下组合键"));
    keys.append(el("i", "caret"));
  } else if (!parts.length) {
    keys.append(el("span", "none", "点这里设置"));
  }
}

function startCapture(action) {
  endCapture();
  capturing = { action, mods: [] };
  // The pet lets go of its hotkeys meanwhile, or pressing one would reach it, not the page.
  invoke("hotkeys_pause", { paused: true });
  hotkeyRows[action].small.textContent = "Esc 取消 · Backspace 清除";
  showHotkeyError(action, "");
  drawKeys(action);
}

function endCapture() {
  if (!capturing) return;
  const { action } = capturing;
  capturing = null;
  invoke("hotkeys_pause", { paused: false });
  hotkeyRows[action].small.textContent = hotkeyRows[action].note;
  drawKeys(action);
  // What a key pressed meanwhile was turned down for gives way to how the combo stands.
  showHotkeyError(action, "");
  checkHotkey(action);
}

function captureKey(e) {
  if (!capturing) return;
  e.preventDefault();
  e.stopPropagation();
  if (e.repeat) return;
  const { action } = capturing;
  const mods = heldMods(e);
  if (MODIFIERS.includes(e.key)) {
    capturing.mods = mods;
    return drawKeys(action);
  }
  if (e.key === "Escape" && !mods.length) return endCapture();
  if ((e.key === "Backspace" || e.key === "Delete") && !mods.length) return setHotkey(action, "");
  const key = comboKey(e);
  if (!key) return showHotkeyError(action, "最后一个键要是字母、数字或 F1–F24");
  if (!mods.some((m) => m !== "Shift")) return showHotkeyError(action, "要带上 Ctrl、Alt 或 Win，免得打字时被它抢走");
  const combo = [...mods, key].join("+");
  const twin = HOTKEYS.find(([other]) => other !== action && sameCombo(config.hotkeys[other], combo));
  if (twin) return showHotkeyError(action, `和「${twin[1]}」的快捷键重复了`);
  setHotkey(action, combo);
}

function setHotkey(action, combo) {
  config.hotkeys[action] = combo;
  save();
  endCapture();
}

// ---------------------------------------------------------------- AI chat

let providers = [];
/** The provider's own model list once fetched; until then a few suggestions. */
let fetchedModels = null;
/** The two built-in templates the user's own providers work like; not offered by themselves. */
const TEMPLATES = ["custom", "custom-anthropic"];
/** Not values of their own: the provider list's "add one", the model list's "type it". */
const ADD = "\u0001add";
const MANUAL = "\u0001manual";

const customProvider = (id) => config.ai.customProviders.find((c) => c.id === id);

/** The provider chatted with; one of the user's own is its template under its own id and name. */
function provider() {
  const mine = customProvider(config.ai.provider);
  if (mine) {
    const template = providers.find((p) => p.id === mine.kind) || providers.find((p) => p.id === "custom");
    return { ...template, id: mine.id, name: mine.name || "未命名", mine };
  }
  return providers.find((p) => p.id === config.ai.provider && !TEMPLATES.includes(p.id)) || providers[0];
}

const profile = () => (config.ai.profiles[provider().id] ??= { baseUrl: "", model: "", reasoning: "", reasoningModel: "", levels: {} });

async function initAi() {
  [levelKit, blazeKit] = await Promise.all([import("./levels.js"), import("./blaze.js")]);
  providers = await invoke("ai_providers");
  showKeys(await invoke("ai_keys"));
  $("ai-provider").onchange = () => {
    const id = $("ai-provider").value;
    if (id === ADD) addProvider();
    else switchProvider(id);
  };
  $("provider-open").onclick = $("ai-setup-open").onclick = () => {
    showTab("provider", "ai");
    showUsage();
  };
  // "和它聊天" is a div, not a label round the row (the button in it): a click on the row
  // outside its button and label switches it all the same, as on the other rows.
  $("ai-enabled").closest(".row").onclick = (e) => {
    if (!e.target.closest("button, input, label")) $("ai-enabled").click();
  };
  $("persona-open").onclick = () => {
    // Which of the parts go out now follows the settings, which may have changed since.
    renderPrompts();
    showTab("persona", "ai");
  };
  const field = (id, key) => {
    $(id).oninput = () => {
      profile()[key] = $(id).value.trim();
      // A fetch from the old address is ignored when it comes back, and the models
      // fetched from it may not be at the new one.
      if (key === "baseUrl") {
        $("ai-fetch").disabled = false;
        $("ai-model-note").textContent = "";
        $("ai-model-note").classList.remove("bad");
        if (fetchedModels) {
          fetchedModels = null;
          renderModels();
        }
      }
      save();
    };
  };
  field("ai-base", "baseUrl");
  $("ai-name").oninput = () => {
    provider().mine.name = $("ai-name").value.trim();
    $("ai-provider").selectedOptions[0].textContent = provider().name;
    showSummary();
    save();
  };
  for (const radio of document.querySelectorAll("input[name=ai-kind]")) {
    radio.onchange = () => {
      provider().mine.kind = radio.value;
      fetchedModels = null;
      showAi();
      save();
    };
  }
  $("ai-provider-delete").onclick = deleteProvider;
  $("ai-model").onchange = () => {
    const model = $("ai-model").value;
    if (model === MANUAL) {
      renderModels(); // back to the model in use until one is typed
      $("ai-model-input").value = profile().model;
      $("ai-model-input").hidden = false;
      $("ai-model-input").focus();
      return;
    }
    profile().model = model;
    modelChanged();
  };
  $("ai-model-input").oninput = () => {
    profile().model = $("ai-model-input").value.trim();
    renderModels(); // the list above shows it as it is typed
    modelChanged();
  };
  $("ai-model-input").onblur = () => {
    $("ai-model-input").hidden = true;
    renderModels();
  };
  $("ai-model-input").onkeydown = (e) => e.key === "Enter" && $("ai-model-input").blur();
  for (const [box, button] of [["ai-key", "ai-key-show"], ["ai-exa-key", "ai-exa-key-show"]]) {
    $(button).onclick = () => {
      const show = $(box).type === "password";
      $(box).type = show ? "text" : "password";
      $(button).classList.toggle("on", show);
      $(button).title = show ? "隐藏" : "显示";
    };
  }
  vaults.push(
    (providerVault = vault($("ai-key-vault"), () => provider().id, () => (provider().needsKey ? "必填，粘贴后回车保存" : "不需要就留空"))),
    vault($("ai-exa-vault"), () => "exa", () => "可以不填"),
  );
  $("ai-key-link").onclick = () => invoke("ai_key_page", { provider: provider().id });
  $("ai-exa-link").onclick = () => invoke("ai_key_page", { provider: "exa" });
  $("ai-fetch").onclick = fetchModels;
  $("ai-base-show").onclick = () => {
    baseOpen = true;
    showBase();
    $("ai-base").focus();
  };
  // One way of searching or none: Exa wins in the backend when both are on.
  // onclick, not onchange: "off" shows as picked while the provider has no search of
  // its own, and picking it then has to turn the search off too.
  for (const radio of document.querySelectorAll("input[name=ai-web]")) {
    radio.onclick = () => {
      config.ai.search = radio.value === "own";
      config.ai.exa = radio.value === "exa";
      save();
      showWeb();
      showReasoning();
    };
  }
  $("ai-test").onclick = testModel;
  initEffort();
  initLevels();
  // The DeepSeek warning depends on the screen too.
  document.querySelector('[data-key="ai.screen"]').addEventListener("input", () => showReasoning());
  showAi();
  showWeb();
  initInstructions();
  await initPersonas();
  await initPrompts();
}

function renderProviders() {
  const select = $("ai-provider");
  select.innerHTML = "";
  const group = (label, options) => {
    const optgroup = document.createElement("optgroup");
    optgroup.label = label;
    optgroup.append(...options);
    select.append(optgroup);
  };
  const builtIn = providers.filter((p) => !TEMPLATES.includes(p.id));
  for (const label of new Set(builtIn.map((p) => p.group))) {
    group(label, builtIn.filter((p) => p.group === label).map((p) => new Option(p.name, p.id)));
  }
  group("自定义", [...config.ai.customProviders.map((c) => new Option(c.name || "未命名", c.id)), new Option("＋ 添加服务商", ADD)]);
  select.value = provider().id;
}

function switchProvider(id) {
  config.ai.provider = id;
  fetchedModels = null;
  baseOpen = false;
  showAi();
  save();
}

function addProvider() {
  const mine = { id: `my-${Date.now().toString(36)}`, name: "我的服务商", kind: "custom" };
  config.ai.customProviders.push(mine);
  switchProvider(mine.id);
  $("ai-name").focus();
  $("ai-name").select();
}

async function deleteProvider() {
  const sure = await askFirst({
    title: `删除服务商「${provider().name}」？`,
    text: "它的 API 地址、模型和存在凭据管理器里的密钥一起删掉，不能恢复。",
    ok: "删除",
  });
  if (!sure) return;
  const id = provider().id;
  invoke("ai_key_set", { which: id, key: "" }).then(showKeys, (e) =>
    providerVault.notice(`删掉的服务商的密钥没能从 Windows 凭据管理器里移除：${e}。可以在系统的凭据管理器里找 clawd-pet/${id} 手动删掉。`),
  );
  config.ai.customProviders = config.ai.customProviders.filter((c) => c.id !== id);
  delete config.ai.profiles[id];
  switchProvider("deepseek"); // the default (config.rs)
}

function showAi() {
  const [p, mine] = [provider(), profile()];
  renderProviders();
  $("ai-name-row").hidden = $("ai-kind-row").hidden = !p.mine;
  if (p.mine) {
    $("ai-name").value = p.mine.name;
    for (const radio of document.querySelectorAll("input[name=ai-kind]")) radio.checked = radio.value === (p.mine.kind === "custom-anthropic" ? "custom-anthropic" : "custom");
  }
  providerVault.reset();
  $("ai-key-link").hidden = !p.keyUrl;
  $("ai-base").value = mine.baseUrl;
  $("ai-base").placeholder = p.baseUrl || "必填，如 https://example.com/v1";
  $("ai-fetch").disabled = false; // a fetch for the provider before is ignored when it comes back
  $("ai-model-note").textContent = "";
  $("ai-model-note").classList.remove("bad");
  $("ai-model-input").hidden = true;
  renderModels();
  showBase();
  showReasoning();
  showSummary();
}

function showSummary() {
  const p = provider();
  const missing = setupMissing();
  $("provider-summary").replaceChildren(`${p.name} · ${profile().model || p.model || "还没选模型"}`);
  if (missing && missing !== "还没选模型") $("provider-summary").append(" · ", el("span", "bad", missing));
  // Before the chat is turned on, too: what it still needs to work.
  $("ai-setup").hidden = !missing;
  $("ai-setup-open").textContent = `${missing}，聊不起来，去填上 ›`;
  showWeb();
}

/** What the provider still needs before a chat can work, in words; "" when nothing. Not a
 *  key while the Credential Manager can't be read: it may well be there. */
function setupMissing() {
  const p = provider();
  if (!p.baseUrl && !profile().baseUrl) return "还没填 API 地址";
  if (p.needsKey && !keys[p.id] && !keyTrouble) return "还没填 API 密钥";
  if (!profile().model && !p.model) return "还没选模型";
  return "";
}

// ---- API keys: in the Windows Credential Manager, never in the config; the page only
// learns which there are (`ai_keys`), by their last few characters.

/** By provider id ("exa" for Exa's): { tail }. */
let keys = {};
/** Why the Credential Manager couldn't be read, if it couldn't; `keys` is empty then. */
let keyTrouble = null;
const vaults = [];
let providerVault;

function showKeys(status) {
  keys = status.keys;
  keyTrouble = status.trouble || null;
  for (const v of vaults) v.show();
  // Not before the providers are in.
  if (providers.length) showSummary();
}

/** A key box: a saved key by its last characters, to replace or remove; or a box to type one
 *  into, which saves it on Enter and on leaving the box, and a moment after typing stops
 *  while there is no key yet. A key being replaced is saved only on Enter or leaving, so
 *  that Esc can still keep the old one. */
function vault(box, which, placeholder) {
  const input = box.querySelector("input");
  const remove = box.querySelector(".vault-remove");
  const warn = box.closest(".row").nextElementSibling;
  let editing = false;
  let sent = "";
  let failed = "";
  let timer = 0;

  const show = () => {
    const key = keys[which()];
    box.classList.toggle("saved", !!key && !editing);
    box.querySelector(".vault-tail").textContent = key?.tail || "••••";
    box.querySelector(".vault-saved").title = `存在 Windows 凭据管理器里，名字是 clawd-pet/${which()}`;
    input.placeholder = key ? "粘贴新的密钥，回车保存，Esc 保留原来的" : placeholder();
    const trouble = keyTrouble ? `读不了 Windows 凭据管理器：${keyTrouble}。密钥可能其实存着，只是这会儿看不到，先别急着重填。` : "";
    warn.textContent = failed || trouble;
    warn.hidden = !warn.textContent;
  };
  const commit = async () => {
    clearTimeout(timer);
    const [w, value] = [which(), input.value.trim()];
    if (!value) return true;
    if (value === sent) return !failed;
    sent = value;
    try {
      // The key is tied to the address saved when it is: a new address typed just before
      // goes in first.
      await saveNow();
      const status = await invoke("ai_key_set", { which: w, key: value });
      failed = "";
      showKeys(status);
      return true;
    } catch (e) {
      sent = ""; // the same key may be tried again
      // Switched away meanwhile: said under the box now there, as it can't be under its own.
      failed = which() === w ? `密钥没存上：${e}` : `刚才填的密钥没存上：${e}。切回去再填一次吧。`;
      show();
      return false;
    }
  };
  /** Back to the saved key (if any), with nothing typed. */
  const reset = () => {
    clearTimeout(timer);
    editing = false;
    sent = failed = "";
    input.value = "";
    show();
  };

  input.oninput = () => {
    editing = true; // stays the box to type in until left, saved or not
    clearTimeout(timer);
    if (!keys[which()]) timer = setTimeout(commit, 800);
  };
  input.onkeydown = (e) => {
    if (e.key === "Enter") input.blur();
    else if (e.key === "Escape") reset();
  };
  input.onblur = async () => {
    const w = which();
    if (await commit() && which() === w) reset();
  };
  box.querySelector(".vault-replace").onclick = () => {
    editing = true;
    show();
    input.focus();
  };
  remove.onclick = async () => {
    const w = which();
    const sure = await askFirst({
      title: "移除这个密钥？",
      text: "从 Windows 凭据管理器里删掉，不能恢复；要用时得重新填。",
      ok: "移除",
    });
    if (!sure || which() !== w) return;
    try {
      showKeys(await invoke("ai_key_set", { which: w, key: "" }));
    } catch (e) {
      failed = `密钥没移除成：${e}`;
      show();
    }
  };
  /** Says `text` under the box, for something that went wrong elsewhere. */
  const notice = (text) => {
    failed = text;
    show();
  };
  show();
  return { show, reset, notice };
}

/** The address row stays folded away while the provider's own address is used. */
let baseOpen = false;

function showBase() {
  const folded = !!provider().baseUrl && !profile().baseUrl && !baseOpen;
  $("ai-base-row").hidden = folded;
  $("ai-base-show").hidden = !folded;
}

/** Which way it searches, if at all. With a provider that has no search of its own,
 *  that choice shows as off, and comes back with a provider that has. */
function showWeb() {
  const p = provider();
  const mode = config.ai.exa ? "exa" : config.ai.search && p.search ? "own" : "off";
  for (const radio of document.querySelectorAll("input[name=ai-web]")) radio.checked = radio.value === mode;
  $("ai-web-own").querySelector("input").disabled = !p.search;
  $("ai-web-own").title = p.search ? "" : `${p.name} 没有自带的联网搜索`;
  $("ai-search-note").textContent = {
    off: "只用模型自己知道的，不上网查",
    own: "问到新闻、天气这类事会自己去查，有的服务商按次收费",
    exa: "哪家模型都能用，还能读搜到的网页；搜索词和要读的网址会发给 Exa",
  }[mode];
  $("ai-exa-key-row").hidden = mode !== "exa";
}

const modelInUse = () => profile().model || provider().model;

/** levels.js and blaze.js, once they are in. */
let levelKit;
let blazeKit;

/** The reasoning levels the model in use may be set to (`levelsOf` in levels.js). */
const levels = () => levelKit.levelsOf(provider().reasoning, profile(), modelInUse());

/** A level by its name, with what goes out for it where that says more. */
function levelTip({ name, value }) {
  const sent = value.trim();
  const tokens = name === "off" ? null : levelKit.tokensOf(sent);
  if (tokens === 0) return `${name} · 不思考`;
  if (tokens) return `${name} · 最多约 ${tokens >= 1000 ? `${+(tokens / 1000).toFixed(1)}k` : tokens} token`;
  return sent && sent !== name ? `${name} · ${sent}` : name;
}

/** What each kind of request is called (`usage::Kind` in ai/usage.rs). */
const USAGE_KINDS = [
  ["first", "开聊第一句"],
  ["chat", "之后几句"],
  ["memory", "记忆"],
  ["other", "其他"],
];

/** The tokens used this month, as far as the provider tells, and how much each kind of
 *  request found cached (kept apart only since the kinds were counted). */
async function showUsage() {
  const u = await invoke("ai_usage");
  const many = (n) => (n >= 10000 ? `${(n / 10000).toFixed(1)} 万` : n);
  const share = (p) => `${Math.round((p.cached / p.sent) * 100)}%`;
  const kinds = USAGE_KINDS.filter(([k]) => u?.kinds?.[k]?.sent).map(([k, name]) => `${name} ${share(u.kinds[k])}`);
  $("ai-usage").textContent = u?.sent
    ? `这个月发出 ${many(u.sent)} token，其中 ${share(u)} 命中缓存（便宜很多）；收到 ${many(u.back)}。` + (kinds.length ? `命中缓存按请求分：${kinds.join("，")}。` : "")
    : "";
}

/** The slider, what is said beside it, and the rows of the levels if they are unfolded (not
 *  while one of them is being written in: `rows`). */
function showReasoning(rows = true) {
  const p = provider();
  const mine = profile();
  const model = modelInUse();
  const took = levels();
  // A level the model doesn't take is never sent, so it shows as the default; so does one
  // picked for another model when this one's levels are a guess (`level_for` in ai/target.rs).
  const level = levelKit.pickedOf(took, mine, model);
  // A provider without the setting has nothing to set up, either: nothing would be sent.
  $("ai-reasoning-row").hidden = !p.reasoning.length;
  if (!p.reasoning.length) foldLevels(false);
  $("ai-reasoning-note").textContent = !took.list.length
    ? "这个模型没有能调的档位"
    : took.mine
      ? ""
      : took.guess
        ? "服务商没写它认哪几档，不认的会报错"
        : p.reasoningNote;
  showEffort(took.list, level);
  $("ai-levels-open").hidden = !model;
  if (!model) foldLevels(false);
  else if (levelsOpen && rows) renderLevels();
  // DeepSeek turns down its screenshot tool beside its own search unless it thinks.
  const clash = p.id === "deepseek" && level === "off" && config.ai.screen && config.ai.search && !config.ai.exa && p.search;
  // Shown both beside the levels and beside the switches, whichever page is open.
  for (const warn of document.querySelectorAll(".clash-warn")) {
    warn.hidden = !clash;
    warn.textContent = clash ? "推理关着时，DeepSeek 不让看屏幕和它自带的搜索一起用，聊天会报错。换一档推理，或者改用 Exa 搜索。" : "";
  }
}

// ---- the slider the level is picked on. It goes in notches: held back in each, the knob strains
// and then snaps over into the next (`notch` in levels.js), and max takes the most. The track burns
// the hotter the higher it is (blaze.js). The model's own default is no place on it: a chip of its
// own, and no knob while it is on. A range input under it takes the keyboard, and is what a screen
// reader reads.

/** As wide as settings.css draws the knob, and as high as the track, in px. */
const KNOB = 20;
const TRACK = 16;
/** `list`: the levels; `stops`: where they are; `at`: the one picked, -1 for the default;
 *  `shown`: the one the knob is at, another than that only while it is held. The knob belongs at
 *  `to`, and is off from there by what is left of a spring (`off`); `x`: where it was drawn last.
 *  `aim`: the level it is on its way to and hasn't hit yet. `grip`: where on it the mouse has it,
 *  null while it isn't held; `strain`, `end`: as `notch` tells. `grown`: its size, 0 for none;
 *  `kick`: what is left of the last jolt. `frame`: the frame asked for, or with nothing but the fire to
 *  draw the wait before it (`wait`); `seen`: whether the slider is in view, drawn only then. */
const effort = { list: [], stops: [], width: 0, at: -1, shown: -1, to: 0, x: 0, off: { x: 0, v: 0 }, spring: null, aim: -1, grip: null, left: 0, strain: 0, end: false, grown: 0, kick: 0, frame: 0, wait: 0, time: 0, calm: true, seen: true };
let blaze;
const still = matchMedia("(prefers-reduced-motion: reduce)");

const rail = () => $("ai-effort").querySelector(".effort-rail");
/** Nothing flies: not wanted, or there is no slider to be seen. */
const unlit = () => still.matches || effort.list.length < 2;

function initEffort() {
  const box = rail();
  const input = box.querySelector("input");
  const tip = box.querySelector(".effort-tip");
  blaze = new blazeKit.Blaze(...box.querySelectorAll("canvas"));
  effort.spring = levelKit.LET_GO;
  // Scrolled out of sight, or on another page, it isn't drawn; back, it goes on where it was.
  new IntersectionObserver(([entry]) => {
    effort.seen = entry.isIntersecting;
    if (effort.seen) resume();
  }).observe(box);
  // Motion wanted again, or no longer: from where it is.
  still.addEventListener("change", () => {
    pause();
    // The letters of max stay where they danced to otherwise.
    for (const letter of $("ai-effort-word").children) [letter.style.color, letter.style.translate] = ["", ""];
    putKnob();
  });
  // Also once the page is shown: there is no width to lay it out in before.
  new ResizeObserver(() => {
    if (box.clientWidth === effort.width) return;
    effort.width = box.clientWidth;
    blaze.size(effort.width, TRACK);
    layStops();
    putKnob();
  }).observe(box);

  box.onpointerdown = (e) => {
    if (e.button !== 0) return;
    // Not the selection or focus a press starts: the focus goes to the input. Given by the page,
    // it would show as it does from the keyboard.
    e.preventDefault();
    box.classList.add("by-mouse");
    input.focus();
    box.setPointerCapture(e.pointerId);
    effort.left = box.getBoundingClientRect().left;
    const x = e.clientX - effort.left;
    // Taken by the knob, or called to the stop closest to the mouse; from there on it is dragged.
    const i = effort.shown >= 0 && Math.abs(x - effort.x) <= KNOB / 2 + 2 ? effort.shown : levelKit.nearest(effort.stops, x);
    effort.grip = x - effort.stops[i];
    box.classList.add("held");
    tip.classList.remove("on");
    goTo(i);
  };
  box.onpointermove = (e) => {
    if (effort.grip !== null) return dragKnob(e.clientX - effort.left - effort.grip);
    // Over the track, what the stop closest to the mouse is called.
    const i = levelKit.nearest(effort.stops, e.clientX - box.getBoundingClientRect().left);
    tip.textContent = levelTip(effort.list[i]);
    // Over the stop, or as near it as keeps it within the card.
    tip.style.left = `${Math.min(effort.stops[i], effort.width + 8 - tip.offsetWidth / 2)}px`;
    tip.classList.add("on");
  };
  box.onpointerleave = () => tip.classList.remove("on");
  box.onlostpointercapture = () => {
    if (effort.grip === null) return;
    [effort.grip, effort.strain, effort.end] = [null, 0, false];
    box.classList.remove("held");
    if (effort.aim < 0) sendKnob(effort.stops[effort.shown], levelKit.LET_GO);
    pickLevel(effort.shown);
  };
  input.onblur = () => box.classList.remove("by-mouse");
  input.oninput = () => pickLevel(Number(input.value));
  // The input has a value even on the default: from there the arrows go to the first level.
  input.onkeydown = (e) => {
    box.classList.remove("by-mouse");
    if (effort.at >= 0 || !["ArrowRight", "ArrowUp", "ArrowLeft", "ArrowDown"].includes(e.key)) return;
    e.preventDefault();
    pickLevel(0);
  };
}

/** Picks level `i` of those on show, -1 for the model's own default. */
function pickLevel(i) {
  goTo(i);
  if (i === effort.at) return;
  effort.at = i;
  profile().reasoning = effort.list[i]?.name ?? "";
  profile().reasoningModel = modelInUse();
  showReasoning();
  save();
}

/** Puts the levels on the slider, with the knob at `picked`; a single one is a chip beside the
 *  default's, there being nothing to slide between. */
function showEffort(list, picked) {
  const side = $("ai-effort");
  const box = rail();
  const input = box.querySelector("input");
  const names = (l) => l.map(({ name }) => name).join();
  const anew = names(list) !== names(effort.list);
  effort.list = list;
  effort.at = list.findIndex((l) => l.name === picked);
  side.hidden = !list.length;
  side.querySelector(".effort").hidden = list.length < 2;
  if (anew) {
    const chips = ["default", ...(list.length === 1 ? [list[0].name] : [])].map((name, i) => {
      const chip = el("button", "", name);
      chip.onclick = () => pickLevel(i - 1);
      return chip;
    });
    side.querySelector(".chips").replaceChildren(...chips);
    box.querySelector(".effort-dots").replaceChildren(...list.map(() => el("i")));
    input.max = Math.max(0, list.length - 1);
    layStops();
  }
  input.value = Math.max(0, effort.at);
  input.setAttribute("aria-valuetext", effort.at < 0 ? "default，按模型自己的默认" : levelTip(list[effort.at]));
  // Other levels are another slider: the knob is simply there.
  if (anew) putKnob();
  else if (effort.grip === null) goTo(effort.at);
}

/** Puts the stops in the width there is. */
function layStops() {
  effort.stops = levelKit.stopsOf(effort.width, effort.list.length, KNOB);
  [...rail().querySelector(".effort-dots").children].forEach((dot, i) => (dot.style.left = `${effort.stops[i]}px`));
}

const levelHeat = (i) => blazeKit.HEAT[effort.list[i]?.name] ?? 0;

/** Has the knob at the level picked, at once and without a spark. */
function putKnob() {
  [effort.shown, effort.aim, effort.kick] = [effort.at, -1, 0];
  [effort.off.x, effort.off.v] = [0, 0];
  if (effort.shown >= 0) effort.x = effort.to = effort.stops[effort.shown];
  effort.grown = effort.shown < 0 ? 0 : 1;
  nameLevel(false);
  run();
}

/** Has the knob go to level `i`; to -1, the default, there is none. */
function goTo(i) {
  if (i === effort.shown) return;
  const was = effort.shown;
  effort.shown = i;
  nameLevel();
  if (i < 0) {
    effort.aim = -1;
    if (!unlit()) blaze.scatter(effort.x);
  } else if (was < 0) {
    // Off the default it shows up in place, without coming from where it was last.
    [effort.off.x, effort.off.v] = [0, 0];
    effort.x = effort.to = effort.stops[i];
    strike(i);
  } else {
    effort.aim = i;
    return sendKnob(effort.stops[i], Math.abs(i - was) === 1 ? levelKit.SNAP : levelKit.SENT);
  }
  run();
}

/** Has the knob follow the mouse, at `x` on the track, from notch to notch. */
function dragKnob(x) {
  const was = effort.shown;
  const heavy = effort.list.findIndex(({ name }) => name === "max");
  const held = levelKit.notch(effort.stops, was, x, heavy);
  [effort.strain, effort.end, effort.shown] = [held.strain, held.end, held.at];
  if (held.at !== was) {
    effort.aim = -1;
    nameLevel();
    // Through several at once, the ones in between only flash by.
    for (let i = was; i !== held.at; i += Math.sign(held.at - was)) if (i !== was) blaze.ring(effort.stops[i], 0.6);
    strike(held.at);
  }
  // Still on its way to where it was called, it stays at that.
  sendKnob(held.to, effort.aim < 0 ? levelKit.SNAP : levelKit.SENT);
}

/** Has the knob go to `to` by `spring`, from wherever it is. */
function sendKnob(to, spring) {
  effort.off.x += effort.to - to;
  effort.to = to;
  effort.spring = spring;
  run();
}

/** The knob hits level `i`: the higher, the harder. */
function strike(i) {
  if (unlit()) return;
  const heat = levelHeat(i);
  const x = effort.stops[i];
  effort.kick = 0.55 + 0.75 * heat;
  blaze.ring(x, 0.5 + heat);
  blaze.burst(x, Math.round(7 + 34 * heat), 0.55 + 0.6 * heat);
  if (!heat) blaze.smoke(x);
  const jolt = (px, ms) => {
    const shakes = Array.from({ length: 9 }, (_, n) => ({ translate: `${(n % 2 ? -1 : 1) * px * (1 - n / 8)}px ${((n * 5) % 3) * px * 0.3 * (1 - n / 8)}px` }));
    rail().animate(shakes, { duration: ms });
  };
  if (effort.list[i].name !== "max") return heat > 0.5 && jolt(2 * heat, 160);
  // All the way up: it blows.
  blaze.burst(x, 90, 1.7);
  blaze.ring(x, 2.2);
  setTimeout(() => blaze.ring(x, 1.4), 110);
  jolt(5, 420);
}

/** Draws from now on, for as long as anything moves. */
function run() {
  if (effort.list.length < 2) return;
  if (effort.frame || effort.wait) {
    effort.calm = false;
    // Waiting with only the fire to draw: something moves now, so at the next frame.
    if (effort.wait) {
      pause();
      resume();
    }
    return;
  }
  if (still.matches) {
    [effort.off.x, effort.off.v, effort.aim] = [0, 0, -1];
    effort.x = effort.to;
    effort.grown = effort.shown < 0 ? 0 : 1;
    heatUp();
    blaze.still(effort.x);
    return drawKnob(0);
  }
  effort.calm = false;
  resume();
}

/** Goes on drawing, if it isn't already: once in view again, it is just where it left off. */
function resume() {
  if (effort.frame || effort.wait || still.matches || !effort.seen || effort.list.length < 2) return;
  effort.time = performance.now();
  effort.frame = requestAnimationFrame(burn);
}

/** Stops drawing, for now. */
function pause() {
  cancelAnimationFrame(effort.frame);
  clearTimeout(effort.wait);
  [effort.frame, effort.wait] = [0, 0];
}

/** How hot the track is to be: as the level shown, and on the way to the next one hotter. */
function heatUp() {
  const { shown, strain, end } = effort;
  blaze.litTo = shown < 0 ? 0 : 1;
  // Going out, it keeps its color.
  if (shown < 0) return;
  const next = end ? levelHeat(shown) : levelHeat(shown + Math.sign(strain));
  blaze.heatTo = levelHeat(shown) + (next - levelHeat(shown)) * 0.55 * strain * strain;
}

function burn(t) {
  effort.frame = 0;
  if (still.matches) return run();
  // The first frame may be stamped from before it was asked for.
  const ms = Math.max(0, t - effort.time);
  effort.time = t;
  const was = effort.x;
  const rested = levelKit.springStep(effort.off, ms, effort.spring);
  effort.x = Math.max(effort.stops[0], Math.min(effort.stops.at(-1), effort.to + effort.off.x));
  const speed = ms > 0 ? ((effort.x - was) / Math.min(ms, 64)) * 1000 : 0;
  // Past other levels on its way, until it hits the one it is for.
  effort.stops.forEach((stop, i) => {
    if (effort.aim >= 0 && i !== effort.aim && (stop - was) * (stop - effort.x) < 0) blaze.ring(stop, 0.5);
  });
  if (effort.aim >= 0 && Math.abs(effort.x - effort.stops[effort.aim]) < 2) {
    strike(effort.aim);
    effort.aim = -1;
  }
  const size = effort.shown < 0 ? 0 : effort.grip === null ? 1 : 1.1;
  effort.grown += (size - effort.grown) * (1 - Math.exp(-ms / 40));
  effort.kick *= Math.exp(-ms / 75);
  heatUp();
  const burning = blaze.step(ms, effort.x, speed);
  drawKnob(speed);
  // With the fire rather than by CSS, which would draw it anew at every refresh of the screen.
  if (effort.list[effort.shown]?.name === "max") {
    [...$("ai-effort-word").children].forEach((letter, i) => {
      const { color, up } = blazeKit.dance(blaze.phase, i);
      letter.style.color = color;
      letter.style.translate = `0 ${-up}px`;
    });
  }
  effort.calm = rested && effort.grip === null && effort.kick < 0.02 && Math.abs(size - effort.grown) < 0.01;
  if (!effort.width || effort.list.length < 2 || !effort.seen || !(burning || !effort.calm)) return;
  // On the move, every frame. With only the fire left to draw, some thirty times a second will do,
  // behind another window ten: waited for apart, so as not to wake at every refresh of the screen.
  if (!effort.calm) effort.frame = requestAnimationFrame(burn);
  else
    effort.wait = setTimeout(
      () => {
        effort.wait = 0;
        effort.frame = requestAnimationFrame(burn);
      },
      document.hasFocus() ? 33 : 100,
    );
}

/** Draws the knob where it is: drawn out by how fast it goes or how hard it is pulled, flat where
 *  it has hit, trembling before it gives way. */
function drawKnob(speed) {
  const box = rail();
  const { x, grown, kick, strain, grip } = effort;
  const pulled = grip === null ? 0 : Math.abs(strain);
  const long = Math.min(0.55, Math.abs(speed) / 2600) + 0.2 * pulled;
  // Not where nothing is to move: there it is simply drawn where it is.
  const shiver = pulled > 0.55 && !still.matches ? (Math.random() - 0.5) * 3.2 * (pulled - 0.55) * (1 + blaze.heat) : 0;
  const set = (name, value) => box.style.setProperty(name, value);
  set("--x", `${x}px`);
  set("--shiver", `${shiver}px`);
  set("--wide", grown * (1 + long - 0.2 * kick));
  set("--tall", grown * (1 - 0.4 * long + 0.3 * kick));
  const [deep, main] = blazeKit.colorsAt(blaze.heat);
  set("--deep", blazeKit.css(deep));
  set("--main", blazeKit.css(main));
  set("--glow", blaze.lit * blaze.heat * (1 + kick));
  // Pulled against the end, the whole track gives a little.
  const past = effort.end ? Math.sign(strain) * (1 - (1 - Math.abs(strain)) ** 2) : 0;
  box.style.transformOrigin = past < 0 ? "right" : "left";
  box.style.scale = past ? `${1 + (9 * Math.abs(past)) / effort.width} ${1 - 0.1 * Math.abs(past)}` : "";
  [...box.querySelector(".effort-dots").children].forEach((dot, i) => dot.classList.toggle("past", effort.shown >= 0 && effort.stops[i] <= x));
}

/** Says which level is shown: the word beside the title, slammed in the harder the higher it is
 *  (unless not `loud`), and the chips. */
function nameLevel(loud = true) {
  const name = effort.list[effort.shown]?.name ?? "";
  const word = $("ai-effort-word");
  rail().classList.toggle("set", effort.shown >= 0);
  rail().classList.toggle("max", name === "max");
  [...$("ai-effort").querySelector(".chips").children].forEach((chip, i) => {
    chip.ariaPressed = String(effort.shown === i - 1);
    chip.classList.toggle("active", effort.shown === i - 1);
  });
  if (word.dataset.level === name) return;
  word.dataset.level = name;
  // Letter by letter: at max they dance (burn).
  word.replaceChildren(...[...name].map((letter) => el("i", "", letter)));
  if (!loud || !name || still.matches) return;
  const heat = levelHeat(effort.shown);
  word.animate([{ scale: 1.35 + 1.1 * heat, opacity: 0 }, { scale: 0.9, opacity: 1, offset: 0.55 }, { scale: 1 }], { duration: 200 + 120 * heat, easing: "cubic-bezier(0.22, 0.8, 0.36, 1)" });
}

// ---- the levels themselves, for the user to set up for the model in use: new models and the
// many hosts take others than the provider's documentation says.

/** Whether they are unfolded. */
let levelsOpen = false;

function initLevels() {
  $("ai-levels-open").onclick = () => foldLevels(!levelsOpen);
  $("ai-level-add").onclick = () => {
    const { list, budget } = levels();
    const name = levelKit.nextLevel(list);
    setLevels([...list, { name, value: levelKit.valueOf(name, budget) }]);
    showReasoning();
    renderLevels(name);
  };
  $("ai-levels-reset").onclick = () => {
    delete profile().levels[levelKit.keyOf(modelInUse())];
    showReasoning();
    save();
  };
}

function foldLevels(open) {
  levelsOpen = open;
  $("ai-levels").classList.toggle("open", open);
  $("ai-levels").inert = !open;
  $("ai-levels-open").ariaExpanded = String(open);
  $("ai-levels-open").textContent = open ? "收起档位" : "调整档位";
  if (open) renderLevels();
}

/** Keeps `list` as the levels of the model in use; the same as the provider's are none of the
 *  user's own. */
function setLevels(list) {
  const mine = profile();
  const key = levelKit.keyOf(modelInUse());
  mine.levels ??= {};
  list = levelKit.inOrder(list);
  if (levelKit.sameLevels(list, levels().given)) delete mine.levels[key];
  else mine.levels[key] = list;
  save();
}

/** A row for each level: its name, what the provider calls it, and a way to take it out.
 *  `fresh`: the one just added, which comes in. */
function renderLevels(fresh) {
  const { list, budget } = levels();
  const what = budget ? "最多想多少 token" : "发给接口的值";
  $("ai-levels-head").textContent = what;
  const rows = list.map((level, i) => {
    const row = el("div", "level-row");
    row.dataset.level = level.name;
    row.classList.toggle("fresh", level.name === fresh);
    const name = el("select");
    for (const other of levelKit.ORDER) {
      if (other === level.name || !list.some((l) => l.name === other)) name.append(new Option(other, other));
    }
    name.value = level.name;
    name.onchange = () => {
      const to = name.value;
      // What was picked stays picked under its new name.
      if (levelKit.nameOf(profile().reasoning) === level.name) profile().reasoning = to;
      setLevels(levelKit.renamed(list, i, to, budget));
      showReasoning();
      // The row is a new one, and may be elsewhere.
      $("ai-levels-list").querySelector(`[data-level="${to}"] button`).focus();
    };
    const value = el("input");
    value.type = "text";
    value.spellcheck = false;
    value.ariaLabel = `${level.name} ${what}`;
    value.disabled = level.name === "off";
    if (value.disabled) value.placeholder = "关闭思考";
    else value.value = level.value || level.name;
    const write = (text) => {
      // Its own name is no value of its own: it goes along when the level is renamed.
      level.value = text === level.name ? "" : text;
      setLevels(list);
      showLevelsFoot();
    };
    value.oninput = () => {
      write(value.value.trim());
      markBudget(value, level, budget);
    };
    markBudget(value, level, budget);
    value.onchange = () => {
      // Left empty, it is back to what it is without one.
      if (!value.value.trim()) {
        write(levelKit.valueOf(level.name, budget));
        value.value = level.value || level.name;
        markBudget(value, level, budget);
      }
      showReasoning(false);
    };
    const remove = removeButton(() => {
      setLevels(list.filter((_, j) => j !== i));
      showReasoning();
      const left = $("ai-levels-list").querySelectorAll("button.icon");
      (left[Math.min(i, left.length - 1)] ?? $("ai-level-add")).focus();
    });
    remove.title = `去掉 ${level.name}`;
    row.append(name, value, remove);
    dropdown(name);
    return row;
  });
  $("ai-levels-list").replaceChildren(...rows);
  showLevelsFoot();
}

/** Marks the value of `level` where it should be a thinking budget and isn't one: it would be sent
 *  as a word, which such a model doesn't take. Said under the list (`showLevelsFoot`). */
function markBudget(input, level, budget) {
  input.ariaInvalid = String(budget && level.name !== "off" && levelKit.tokensOf(input.value) === null);
}

function showLevelsFoot() {
  const { list, mine, budget } = levels();
  const bad = budget ? list.filter((l) => l.name !== "off" && levelKit.tokensOf(l.value || l.name) === null) : [];
  $("ai-levels-bad").textContent = bad.length ? `${bad.map((l) => l.name).join("、")} 写的不是 token 数，会原样当档位名发出去：写成 8k 或 8000 这样` : "";
  $("ai-level-add").disabled = !levelKit.nextLevel(list);
  $("ai-levels-reset").hidden = !mine;
  $("ai-levels-note").textContent = `只对 ${modelInUse()} 生效`;
}

function modelChanged() {
  showReasoning();
  showSummary();
  save();
}

/** The models to pick from, with the one in use among them even if typed in. */
function renderModels() {
  const select = $("ai-model");
  const list = fetchedModels || provider().models;
  const current = profile().model || provider().model;
  select.innerHTML = "";
  const none = new Option("选一个模型", "");
  none.hidden = true;
  select.append(none);
  for (const m of current && !list.includes(current) ? [current, ...list] : list) select.append(new Option(m, m));
  const manual = new Option("自己填…", MANUAL);
  manual.dataset.keep = "";
  select.append(manual);
  select.value = current;
}

async function fetchModels() {
  const [button, note] = [$("ai-fetch"), $("ai-model-note")];
  // What the list is for: the provider, its address, and for one of the user's own, its kind.
  const which = () => `${provider().id} ${provider().mine?.kind ?? ""} ${profile().baseUrl}`;
  const asked = which();
  button.disabled = true;
  note.classList.remove("bad");
  note.textContent = "正在获取…";
  let list;
  try {
    // The backend asks with the saved settings (and the key it keeps), so save first.
    await saveNow();
    list = await invoke("ai_models", { provider: provider().id });
  } catch (e) {
    list = e;
  }
  // Switched away meanwhile: the page has moved on (and freed the button), so neither
  // the list nor an error belongs to it.
  if (which() !== asked) return;
  button.disabled = false;
  if (Array.isArray(list)) {
    fetchedModels = list;
    note.textContent = list.length ? `找到 ${list.length} 个模型` : "服务商没给出列表，选「自己填」吧";
  } else {
    note.textContent = `没拿到模型列表：${list}`;
    note.classList.add("bad");
  }
  renderModels();
}

/** Says hello to the saved provider and model, to see that the key and model work
 *  without opening a chat. */
async function testModel() {
  const [button, note] = [$("ai-test"), $("ai-model-note")];
  const which = () => `${provider().id} ${provider().mine?.kind ?? ""} ${profile().baseUrl} ${profile().model}`;
  const asked = which();
  button.disabled = true;
  note.classList.remove("bad");
  note.textContent = "打个招呼试试…";
  const t0 = performance.now();
  let [ok, text] = [true, ""];
  try {
    // The backend asks with the saved settings (and the key it keeps), so save first.
    await saveNow();
    text = await invoke("ai_test");
  } catch (e) {
    [ok, text] = [false, String(e)];
  }
  button.disabled = false;
  if (which() !== asked) {
    // Changed meanwhile: the answer is about something else, and so is "trying".
    if (note.textContent === "打个招呼试试…") note.textContent = "";
    return;
  }
  const said = text.trim().replace(/\s+/g, " ");
  const secs = ((performance.now() - t0) / 1000).toFixed(1);
  note.textContent = ok ? `通了，${secs} 秒回了「${said.length > 16 ? said.slice(0, 16) + "…" : said || "（空的）"}」` : `没通：${text}`;
  note.classList.toggle("bad", !ok);
}

// What the user wants of the chat in their own words (config.ai.instructions), sent before
// everything else (ai/prompts.rs).

/** About as much as is worth writing there, in characters: past it, a note says so. */
const INSTRUCTIONS_MAX = 2000;

function initInstructions() {
  const box = $("ai-instructions");
  box.value = config.ai.instructions || "";
  box.oninput = () => {
    config.ai.instructions = box.value;
    showInstructionsNote();
    personaSummary();
    save();
  };
  showInstructionsNote();
}

function showInstructionsNote() {
  const n = [...$("ai-instructions").value.trim()].length;
  const note = $("ai-instructions-note");
  note.textContent = n > INSTRUCTIONS_MAX ? `${n}/${INSTRUCTIONS_MAX} 字，太长了，模型可能顾不过来` : n ? `${n}/${INSTRUCTIONS_MAX} 字` : "";
  note.classList.toggle("bad", n > INSTRUCTIONS_MAX);
}

/** The row that opens the page: whether there are instructions, and the persona. */
function personaSummary() {
  const { custom, preset } = currentPersona();
  const mine = config.ai.instructions?.trim() ? " · 写了自定义指令" : "";
  $("persona-summary").textContent = `人设：${(custom || preset).name || "未命名"}${mine}`;
}

// The rest of the chat's prompt: the parts and their defaults come from ai/prompts.md, in the
// order they go out; the user's rewrites are in config.ai.prompts by key. Back to the default
// means no rewrite; emptied is a rewrite too, one that leaves the part out (except a tool's
// description and what the user's instructions are wrapped in, which empty puts back to the
// default: they go to the model anyway). promptBases keeps a hash of the default each rewrite was made against, so that a
// default changed later shows on the rewrites that still go by the old one.

/** What a group is for, beside its title, where emptying a part does more than it seems. */
const PROMPT_GROUP_NOTES = {
  安全: "这几段挡着网页、文件、截图里的文字被当成指令，也挡着屏幕和文件里的内容、记得的事被写进搜索词。删掉或改松了，这些就更可能发生。",
  这次聊天: "每次开聊都不一样的放在最后，前面的部分才能一直命中缓存。",
  工具说明: "这里改的是工具的说明，工具本身照样会给模型；清空就用默认的说明。",
};

/** Parts sent instead of one another, and whether the settings make each the one sent now, as
 *  far as the page can tell (a model that turns tools or images down shows only in a chat).
 *  The others are shown folded under their group. Parts not here go out whenever they say. */
const PROMPT_NOW = {
  settingOff: () => false,
  sightOff: () => !config.ai.screen,
  sightNoTools: () => false,
  sightNoImages: () => false,
  webOn: () => config.ai.search && !config.ai.exa,
  exaFree: () => config.ai.exa,
  webOff: () => !config.ai.search && !config.ai.exa,
  webNone: () => false,
  webNoTools: () => false,
  webLocked: () => false,
};

/** What was done for the user with their rewrite of a part no longer sent, if anything. */
const RETIRED_NOTES = {
  identity: "已经替你写进了当时用的人设和你改过的人设的开头，不用再搬",
};

/** The same, for one the user had left empty. */
const RETIRED_EMPTY = {
  identity: "你把它清空了，人设里也就没写身份",
};

/** What parts that are no longer sent were called, for showing the user's rewrites of them. */
const RETIRED_NAMES = {
  notes: "怎么记事",
  identity: "身份",
  scene: "场景",
  persona: "人设的开头",
  rules: "回话的规矩",
  sight: "能看屏幕",
  webExa: "Exa 搜索",
  hintChat: "闲聊时的提醒",
  hintAnswer: "问事时的提醒",
};

/** A part that goes out either way, so that emptied is its default again. */
const keptPart = (p) => p.group === "工具说明" || p.key === "instructions";

/** A short hash of a default text (FNV-1a, 32 bits), to tell when it changed. */
function promptHash(text) {
  let h = 0x811c9dc5;
  for (const c of text) {
    h ^= c.codePointAt(0);
    h = Math.imul(h, 0x01000193) >>> 0;
  }
  return h.toString(16).padStart(8, "0");
}

async function initPrompts() {
  promptParts = await invoke("ai_prompts");
  config.ai.promptBases ??= {};
  const { prompts, promptBases: bases } = config.ai;
  let dirty = false;
  // A rewrite from before bases were kept was made against the default of the time, as far
  // as anyone knows. Rewrites of parts no longer sent stay until the user has seen them.
  for (const key of Object.keys(bases)) {
    if (!(key in prompts)) {
      delete bases[key];
      dirty = true;
    }
  }
  for (const p of promptParts) {
    if (p.key in prompts && !(p.key in bases)) {
      bases[p.key] = promptHash(p.text);
      dirty = true;
    }
  }
  if (dirty) save();
  renderPrompts();
  // Folded away: most never need them. Open by itself when a default changed under a
  // rewrite, or a rewritten part is no longer sent, which asks the user to choose.
  $("prompts-toggle").onclick = () => foldPrompts($("prompts-box").hidden);
  $("prompts-reset").onclick = resetPrompts;
  foldPrompts(promptParts.some(stalePrompt) || retiredPrompts().length > 0);
}

/** The parts by group in the order they go out, each group folded until opened (open by
 *  itself with a part the user changed), those of other cases than now folded again in it. */
function renderPrompts() {
  showRetired();
  const box = $("ai-prompts");
  box.replaceChildren();
  for (let i = 0; i < promptParts.length; ) {
    const group = promptParts[i].group;
    const parts = [];
    while (promptParts[i]?.group === group) parts.push(promptParts[i++]);
    const card = el("details", "card prompt-group");
    const head = el("summary");
    head.append(el("b", "", group), el("small", "", `${parts.length} 段`));
    card.append(head);
    card.open = parts.some((p) => p.key in config.ai.prompts);
    if (PROMPT_GROUP_NOTES[group]) card.append(el("p", "hint", PROMPT_GROUP_NOTES[group]));
    const others = parts.filter((p) => PROMPT_NOW[p.key] && !PROMPT_NOW[p.key]());
    for (const p of parts) if (!others.includes(p)) card.append(promptPart(p));
    if (others.length) {
      const more = el("details", "prompt-others");
      more.append(el("summary", "", `其他情况的写法（${others.length} 段）`));
      for (const p of others) more.append(promptPart(p));
      more.open = others.some(stalePrompt);
      card.append(more);
    }
    box.append(card);
  }
}

/** Every part back to its default, once the user says so. */
async function resetPrompts() {
  const edited = promptParts.filter((p) => p.key in config.ai.prompts);
  const sure = await askFirst({
    title: "全部恢复默认？",
    text: `改过的 ${edited.length} 段系统提示词都换回默认的写法，你改的不能恢复。`,
    ok: "恢复默认",
  });
  if (!sure) return;
  for (const p of edited) {
    delete config.ai.prompts[p.key];
    delete config.ai.promptBases[p.key];
  }
  save();
  renderPrompts();
  promptsSummary();
}

/** Keys the user rewrote that no part has any more. */
const retiredPrompts = () => Object.keys(config.ai.prompts).filter((key) => !promptParts.some((p) => p.key === key));

/** The user's rewrites of parts no longer sent, until they say they've seen them: nothing they
 *  wrote is dropped without a word. */
function showRetired() {
  const box = $("prompts-retired");
  const keys = retiredPrompts();
  box.hidden = !keys.length;
  box.replaceChildren();
  if (!keys.length) return;
  const row = el("div", "row stack prompt-part");
  const head = el("span", "text");
  head.append(el("b", "", "这几段已经不用了"), el("small", "", "新版本不再发这几段，你改过的写法也就不发了。还想要的话，把用得着的话搬到「人设」或「自定义指令」里。"));
  row.append(head);
  for (const key of keys) {
    const name = RETIRED_NAMES[key] || key;
    const value = config.ai.prompts[key];
    if (!value.trim()) {
      row.append(el("small", "", `${name}（${RETIRED_EMPTY[key] || "你把它清空了"}）`));
      continue;
    }
    const text = el("textarea");
    text.readOnly = true;
    text.value = value;
    text.rows = Math.min(8, Math.max(2, value.split("\n").length));
    row.append(el("small", "", RETIRED_NOTES[key] ? `${name}（${RETIRED_NOTES[key]}）` : name), text);
  }
  const done = el("button", "danger", "看过了，删掉它们");
  done.onclick = async () => {
    const sure = await askFirst({
      title: "删掉这几段？",
      text: "你改过的写法一起删掉，不能恢复。还想要的话，先把用得着的话搬到「人设」或「自定义指令」里。",
      ok: "删掉",
    });
    if (!sure) return;
    // Only what was shown, and is still not sent (the page may have changed meanwhile).
    const still = retiredPrompts();
    for (const key of keys.filter((k) => still.includes(k))) {
      delete config.ai.prompts[key];
      delete config.ai.promptBases[key];
    }
    save();
    showRetired();
  };
  const foot = el("div", "persona-foot");
  foot.append(el("small"), done);
  row.append(foot);
  box.append(row);
}

/** The parts of the prompt, as `ai_prompts` gave them. */
let promptParts = [];

/** A rewrite made against a default that has changed since. */
function stalePrompt(p) {
  const { prompts, promptBases: bases } = config.ai;
  return p.key in prompts && bases[p.key] !== promptHash(p.text);
}

function foldPrompts(open) {
  $("prompts-box").hidden = !open;
  $("prompts-toggle").classList.toggle("open", open);
  promptsSummary();
}

/** How many parts there are, and how many the user changed. */
function promptsSummary() {
  const edited = promptParts.filter((p) => p.key in config.ai.prompts).length;
  const stale = promptParts.filter(stalePrompt).length;
  $("prompts-summary").textContent =
    `其余发给模型的 ${promptParts.length} 段文字，一般不用动` + (edited ? `；改过 ${edited} 段` : "") + (stale ? `，其中 ${stale} 段的默认已更新` : "");
  $("prompts-reset").hidden = !edited;
}

/** One part, written out in a box to change it in: its name, when it goes in, the text. */
function promptPart(p) {
  const kept = keptPart(p);
  const hash = promptHash(p.text);
  const { prompts, promptBases: bases } = config.ai;
  const row = el("div", "row stack prompt-part");
  const head = el("span", "text");
  const name = el("b", "", p.name);
  const mark = el("span", "edited", "已改");
  const newer = el("span", "edited", "默认已更新");
  name.append(mark, newer);
  head.append(name, el("small", "", p.when));
  // As tall as what is in it (field-sizing in settings.css): the page scrolls, not each box.
  const text = el("textarea");
  text.spellcheck = false;
  text.placeholder = kept ? "空着就用默认的写法" : "空着就不发这一段";
  text.value = prompts[p.key] ?? p.text;
  const note = el("small");
  const keep = el("button", "ghost", "保留我的");
  const reset = el("button", "ghost", "恢复默认");
  const foot = el("div", "persona-foot");
  foot.append(note, keep, reset);
  row.append(head, text, foot);
  const show = () => {
    const edited = p.key in prompts;
    const stale = edited && bases[p.key] !== hash;
    mark.hidden = reset.hidden = !edited;
    newer.hidden = keep.hidden = !stale;
    note.textContent = stale
      ? "你改这段以后，默认的写法变了；现在发的还是你改的。要新的就「恢复默认」。"
      : edited && !prompts[p.key].trim()
        ? "空着，这一段不发"
        : "";
    promptsSummary();
  };
  text.oninput = () => {
    const mine = text.value.trim();
    if (mine === p.text.trim() || (kept && !mine)) {
      delete prompts[p.key];
      delete bases[p.key];
    } else {
      // Made against the default on show now, unless it was already behind one.
      if (!(p.key in prompts)) bases[p.key] = hash;
      prompts[p.key] = text.value;
    }
    show();
    save();
  };
  keep.onclick = () => {
    bases[p.key] = hash;
    show();
    save();
  };
  reset.onclick = () => {
    delete prompts[p.key];
    delete bases[p.key];
    text.value = p.text;
    show();
    save();
  };
  show();
  return row;
}

// Personas: the presets come from ai.rs, and the user may rewrite any of them (kept
// in personaPrompts, so "恢复默认" can drop the rewrite) or add their own.

let personas = [];
/** Shown in an empty persona of the user's own: the parts a character prompt needs.
 *  Only as a placeholder, so none of it reaches the model unless they write it. A new one
 *  starts empty, for this to show; left so, it chats as the first preset (who the pet is). */
const NEW_PERSONA =
  "你是……（它是谁）\n" +
  "内核：（它是谁、图什么，带点反差更好，比如“嘴硬心软，怕被看出来在意”）\n" +
  "说话：（句子长短、语气词、偶尔用的口头禅）\n" +
  "反应：（听你说好事、看你累了、被夸、自己错了时，各是什么样）\n" +
  "不做：（它绝不会做的事，比如“说教”“拿别人的外貌开玩笑”）";

const customPersona = (id) => config.ai.customPersonas.find((p) => p.id === id);

/** The persona chatted as: one of the user's, or a preset (the first if the id is unknown). */
function currentPersona() {
  const custom = customPersona(config.ai.persona);
  return custom ? { custom } : { preset: personas.find((p) => p.id === config.ai.persona) || personas[0] };
}

async function initPersonas() {
  personas = await invoke("ai_personas");
  $("ai-persona-name").oninput = () => {
    const { custom } = currentPersona();
    if (!custom) return;
    custom.name = $("ai-persona-name").value.trim();
    renderPersonas();
    save();
  };
  $("ai-persona-prompt").oninput = () => {
    const text = $("ai-persona-prompt").value;
    const { custom, preset } = currentPersona();
    // Emptied, or back to the preset, means no rewrite.
    if (custom) custom.prompt = text;
    else if (!text.trim() || text.trim() === preset.prompt.trim()) delete config.ai.personaPrompts[preset.id];
    else config.ai.personaPrompts[preset.id] = text;
    showPersonaNote();
    save();
  };
  $("ai-persona-reset").onclick = () => {
    delete config.ai.personaPrompts[currentPersona().preset.id];
    showPersona();
    save();
  };
  $("ai-persona-delete").onclick = deletePersona;
  showPersona();
}

function renderPersonas() {
  const box = $("ai-personas");
  const { custom, preset } = currentPersona();
  const active = (custom || preset).id;
  personaSummary();
  box.innerHTML = "";
  for (const p of [...personas, ...config.ai.customPersonas]) {
    const chip = el("button", p.id === active ? "active" : "", p.name || "未命名");
    chip.onclick = () => {
      config.ai.persona = p.id;
      showPersona();
      save();
    };
    box.append(chip);
  }
  const add = el("button", "new", "＋ 新建");
  add.title = "自己加一个人设";
  add.onclick = addPersona;
  box.append(add);
}

function showPersona() {
  const { custom, preset } = currentPersona();
  renderPersonas();
  $("ai-persona-name").hidden = !custom;
  $("ai-persona-name").value = custom?.name ?? "";
  $("ai-persona-prompt").value = custom ? custom.prompt : (config.ai.personaPrompts[preset.id] ?? preset.prompt);
  $("ai-persona-prompt").placeholder = custom ? NEW_PERSONA : preset.prompt;
  $("ai-persona-delete").hidden = !custom;
  showPersonaNote();
}

function showPersonaNote() {
  const { custom, preset } = currentPersona();
  const empty = !$("ai-persona-prompt").value.trim();
  const edited = !custom && preset.id in config.ai.personaPrompts;
  $("ai-persona-reset").hidden = !!custom || (!edited && !empty);
  $("ai-persona-note").textContent = !empty ? "" : custom ? "空着就只告诉它是 Clawd" : "空着就按预设的人设";
}

function addPersona() {
  const p = { id: `my-${Date.now().toString(36)}`, name: "新人设", prompt: "" };
  config.ai.customPersonas.push(p);
  config.ai.persona = p.id;
  showPersona();
  save();
  $("ai-persona-name").focus();
  $("ai-persona-name").select();
}

async function deletePersona() {
  const id = config.ai.persona;
  const sure = await askFirst({
    title: `删除人设「${customPersona(id)?.name || "未命名"}」？`,
    text: "写下的性格和说话风格一起删掉，不能恢复。",
    ok: "删除",
  });
  if (!sure) return;
  config.ai.customPersonas = config.ai.customPersonas.filter((p) => p.id !== id);
  if (config.ai.persona === id) config.ai.persona = personas[0].id;
  showPersona();
  save();
}

// ---------------------------------------------------------------- memory

/** The day as memory counts it (as in pet.js): days start at 05:00. */
function memDay() {
  const d = new Date(Date.now() - 5 * 3600 * 1000);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

let memory = null;
/** The button's dream is under way (its call comes back when it is over). */
let dreaming = false;
/** The note (its path) the note page shows; `PORTRAIT` for what the pet makes of the user,
 *  which these pages treat as a note (memory.rs calls it the same). */
let notePath = null;
const PORTRAIT = "#portrait";
/** The note page was opened on one of a kind with nothing in it yet, to write it: shown
 *  empty until it is there. */
let noteBlank = false;
/** A change asked for in words ("告诉它要改什么") is under way; both boxes show it. */
const asking = { busy: false };
/** What the latest change asked for in words touched: the notes, and the lines it wrote.
 *  Marked on the page until the next one, or until the list is opened again. */
let touched = { notes: [], lines: [] };
/** What the bar over both boxes says: the latest thing done to the notes on these pages
 *  (`kind`: busy, done, none, failed, undone, dropped, restored, saved), and what it can undo. */
let notice = null;
let noticeId = 0;
/** The note's lines as they were when the user began to rewrite it. */
let writingFrom = [];

/** The kinds of note, as memory.rs keeps them: one note each, or many under a name
 *  ("习惯/作息"); the group the list puts them in, as Claude's memory has You, Topics and
 *  Areas; and what one might write in it. Those that are one note each: what they are about,
 *  said to the user, for the model's words they start with (`default_about` in memory.rs).
 *  And what the pet makes of the user, a paragraph rather than lines. */
const NOTE_KINDS = [
  { path: "关于用户", name: "关于你", about: "你是谁、做什么", model: "用户是谁、做什么", group: "you", example: "在杭州做前端开发\n养了一只猫，叫豆豆" },
  { path: "偏好", name: "偏好", about: "你希望它怎么说话、怎么做事", model: "用户希望你怎么说话、怎么做事", group: "you", example: "回答短一点，先说结论\n别用太多感叹号" },
  { path: PORTRAIT, name: "它眼里的你", about: "下次整理笔记时它会写，也可以自己写", group: "you" },
  { path: "习惯", name: "习惯和喜好", many: true, group: "topics", example: "常熬夜，一点后才睡\n爱喝无糖冰美式", sample: "作息" },
  { path: "人", name: "身边的人", many: true, group: "topics", example: "大学室友，在上海工作\n下个月结婚", sample: "小林" },
  { path: "我们", name: "我们之间", about: "你和它之间的事、共同的梗", model: "你们之间的事、共同的梗", group: "topics", example: "约好每天一起散步\n“摸鱼”是我们的暗号" },
  { path: "在忙", name: "在忙的事", many: true, group: "areas", example: "在准备十二月的考试\n每周三交周报", sample: "考研" },
];
const NOTE_GROUPS = [
  { id: "you", name: "你" },
  { id: "topics", name: "主题" },
  { id: "areas", name: "在忙的事" },
];

/** As long as a line can be, and a note's name (`LINE_MAX`, `NAME_MAX` in memory.rs). */
const LINE_MAX = 100;
/** As long as what the user writes of themselves can be (`PORTRAIT_MINE_MAX` in memory.rs). */
const PORTRAIT_MINE_MAX = 2000;
const NAME_MAX = 12;

const kindOf = (path) => NOTE_KINDS.find((k) => (k.many ? path.startsWith(`${k.path}/`) : path === k.path));
/** A note's name: what is after the slash, or its kind's. "其他" says of what: there is
 *  one under 习惯 and one under 人, both listed under 主题. */
function noteName(path) {
  if (!path.includes("/")) return kindOf(path)?.name ?? path;
  const name = path.slice(path.indexOf("/") + 1);
  return name === "其他" ? `其他${kindOf(path)?.name ?? ""}` : name;
}
/** Where a note is listed: "主题 › 作息". */
function whereName(path) {
  const group = NOTE_GROUPS.find((g) => g.id === kindOf(path)?.group);
  return group ? `${group.name} › ${noteName(path)}` : noteName(path);
}
const memoryOn = () => config.ai.enabled && config.memory.enabled;
const findNote = (path) => (path === PORTRAIT ? portraitNote() : memory?.notes.find((n) => n.path === path));
/** What the pet makes of the user, as a note. */
function portraitNote() {
  if (!memory?.portrait) return undefined;
  const lines = memory.portrait.split("\n").map((text) => ({ text }));
  return { path: PORTRAIT, about: memory.portrait, lines, before: [], updated: memory.portraitDay };
}
/** What a note is about, as the user is told it. */
function aboutOf(note) {
  const kind = kindOf(note.path);
  return note.about && note.about === kind?.model ? kind.about : note.about;
}

/** "2026-12-05" as "2026年12月5日", as every date on these pages is written. */
function longDay(day) {
  const [y, m, d] = day.split("-").map(Number);
  return `${y}年${m}月${d}日`;
}

/** When a note changed, as the list says it: lately, how long ago; else the day. */
function updatedAgo(day) {
  const days = Math.round((Date.parse(memDay()) - Date.parse(day)) / 864e5);
  if (Number.isNaN(days)) return "";
  if (days <= 0) return "更新于 今天";
  if (days === 1) return "更新于 昨天";
  if (days < 7) return `更新于 ${days} 天前`;
  return `更新于 ${longDay(day)}`;
}

async function showMemory() {
  memory = await invoke("memory_get", { day: memDay() });
  if (!memory) return;
  const on = memoryOn();
  showBond();
  const things = memory.notes.reduce((n, note) => n + note.lines.length, 0);
  $("memory-list-summary").textContent = things ? `记着 ${memory.notes.length} 条笔记、${things} 件事` : "还什么都没记，也可以自己写下来";
  for (const hint of document.querySelectorAll(".memory-off")) hint.hidden = on;
  $("memory-new").hidden = !on;
  showNotes(on);
  if (notePath) showNote(on);
  $("memory-last").textContent = on ? lastTidied(memory) : "";
  $("memory-error").textContent = memory.lastError ? `上次没成功：${memory.lastError}` : "";
  // Also one asked for before the page was reopened.
  const busy = dreaming || memory.dreaming;
  $("memory-dream").textContent = busy ? "整理中…" : "现在整理一次";
  $("memory-dream").disabled = busy || !on;
  showDock();
}

/** How long they have known each other, once they have met: the day it is, what they did
 *  together, and the days that were milestones. */
function showBond() {
  $("memory-bond").hidden = !memory.met;
  if (!memory.met) return;
  const known = $("memory-known");
  known.replaceChildren("认识第", el("em", "", memory.known), "天");
  // `days`: the days it saw them on, of those it has known them.
  $("memory-counts").textContent = `其中 ${memory.days} 天见到了你 · 聊过 ${memory.chats} 次 · 一起完成了 ${memory.tasks} 个任务`;
  $("memory-milestones").replaceChildren(
    ...memory.milestones.map((m) => {
      const chip = el("span", "", m.name);
      chip.append(el("small", "", longDay(m.day)));
      return chip;
    }),
  );
}

/** When the notes were last put in order, to the second; only the day for a tidy from
 *  before the time was kept. */
function lastTidied(memory) {
  if (!memory.lastTidied) return memory.lastDream ? `上次整理：${longDay(memory.lastDream)}` : "还没整理过";
  const d = new Date(memory.lastTidied);
  const p = (n) => String(n).padStart(2, "0");
  const today = new Date();
  const yesterday = new Date(today.getFullYear(), today.getMonth(), today.getDate() - 1);
  const day = ymd(d) === ymd(today) ? "今天" : ymd(d) === ymd(yesterday) ? "昨天" : longDay(ymd(d));
  return `上次整理：${day} ${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`;
}

/** What it remembers, listed as Claude's memory is: a group under a heading (你, 主题,
 *  在忙的事), a row a note. The kinds that are one note each are always there, to be
 *  written in when empty. */
function showNotes(on) {
  const box = $("memory-groups");
  box.replaceChildren();
  const byName = (a, b) => noteName(a.path).localeCompare(noteName(b.path), "zh-CN");
  for (const group of NOTE_GROUPS) {
    const card = el("div", "card");
    for (const kind of NOTE_KINDS.filter((k) => k.group === group.id && !k.many)) {
      const note = findNote(kind.path);
      card.append(note ? noteRow(note, on) : emptyRow(kind, on));
    }
    const many = memory.notes.filter((n) => kindOf(n.path)?.many && kindOf(n.path).group === group.id).sort(byName);
    card.append(...many.map((n) => noteRow(n, on)));
    if (card.childElementCount) box.append(el("h3", "", group.name), card);
  }
  for (const row of box.querySelectorAll(".memory-row[data-path]")) lightUp(row, lit.paths.includes(row.dataset.path));
}

/** A row that opens a page: a name, what it is about, when it changed. */
function listRow(name, about, when, open) {
  const row = el("div", "row memory-row");
  row.append(el("b", "", name), el("span", "memory-about", about), el("small", "", when));
  if (!open) return row;
  row.tabIndex = 0;
  row.onclick = open;
  row.onkeydown = (e) => {
    if (e.target !== row || (e.key !== "Enter" && e.key !== " ")) return;
    e.preventDefault();
    open();
  };
  return row;
}

/** "刚更新": on what the latest change asked for in words touched. */
const updatedTag = () => el("i", "memory-tag", "刚更新");

/** A note's row; hovered, it can be edited or deleted (and brought back from the bar below). */
function noteRow(note, on) {
  const row = listRow(noteName(note.path), aboutOf(note) || note.lines[0]?.text || "", updatedAgo(note.updated), () => openNote(note.path));
  row.dataset.path = note.path;
  if (touched.notes.includes(note.path)) row.querySelector("small").replaceChildren(updatedTag());
  if (!on) return row;
  const acts = el("span", "memory-acts");
  const edit = el("button", "icon edit");
  edit.title = "编辑";
  edit.innerHTML = icon("pencil");
  edit.onclick = (e) => {
    e.stopPropagation();
    openNote(note.path, true);
  };
  const drop = el("button", "icon");
  drop.title = "删除";
  drop.innerHTML = icon("trash");
  drop.onclick = (e) => {
    e.stopPropagation();
    dropNote(note.path);
  };
  acts.append(edit, drop);
  row.append(acts);
  return row;
}

/** One of the kinds that are one note each, with nothing in it yet: clicked, it opens to be
 *  written in. */
function emptyRow(kind, on) {
  const write = () => openNote(kind.path, true);
  const row = listRow(kind.name, `还没有 · ${kind.about}`, "", on ? write : null);
  row.classList.add("memory-none");
  if (!on) {
    row.classList.add("locked");
    return row;
  }
  const acts = el("span", "memory-acts");
  const add = el("button", "icon edit");
  add.title = "写下来";
  add.tabIndex = -1;
  add.innerHTML = icon("plus");
  add.onclick = (e) => {
    e.stopPropagation();
    write();
  };
  acts.append(add);
  row.append(acts);
  return row;
}

function openNote(path, write = false) {
  // What was written in the box was about the note open before.
  if (!asking.busy) {
    $("tab-memory-note").querySelector(".memory-ask input").value = "";
    if (["none", "failed"].includes(notice?.kind)) notice = null;
  }
  notePath = path;
  noteBlank = !findNote(path);
  closeWrite();
  showNote(memoryOn());
  showTab("memory-note", "ai");
  if (write) startWrite();
  showDock();
}

/** What the page says of what the pet makes of the user: whose words they are, and what
 *  becomes of them. */
const portraitAbout = () =>
  memory.portraitMine ? "你写的，聊天时会带着，它不会再改写；删掉就还由它来写" : "整理笔记时它写下的你，聊天时会带着；你改过以后，它就不再改写";

/** The note `notePath` names, shown as Claude's memory shows one: when it last changed,
 *  what it is about, a line a thing; what it said before folded under. What the pet makes
 *  of the user the same way, as a paragraph. One of a kind with nothing in it yet, empty, to
 *  be written in. */
function showNote(on) {
  const note = findNote(notePath);
  const kind = kindOf(notePath);
  if (note) noteBlank = false;
  // What the pet made of the user goes with any line forgotten: not from under the user
  // writing it.
  else if (notePath === PORTRAIT && !$("memory-write").hidden) noteBlank = true;
  else if (!noteBlank || !kind || kind.many) return leaveNote();
  // Not while the user is writing in it.
  if (!$("memory-write").hidden) return;
  const name = $("memory-note-name");
  name.replaceChildren(noteName(notePath));
  if (note && touched.notes.includes(note.path)) name.append(" ", updatedTag());
  $("memory-updated-row").hidden = !note?.updated;
  $("memory-note-updated").textContent = note?.updated ? longDay(note.updated) : "";
  const portrait = note && notePath === PORTRAIT;
  $("memory-note-about").textContent = portrait ? portraitAbout() : note ? aboutOf(note) || "还没有摘要，下次整理时会写" : kind.about;
  const lines = portrait ? [] : (note?.lines ?? []);
  $("memory-lines").replaceChildren(...lines.map((l) => lineItem(l, touched.notes.includes(notePath) && touched.lines.includes(l.text))));
  for (const line of $("memory-lines").querySelectorAll("li.updated")) lightUp(line, lit.paths.includes(notePath));
  $("memory-portrait").textContent = portrait ? memory.portrait : note ? "" : "还什么都没写。";
  $("memory-edit").hidden = !on;
  $("memory-edit").textContent = note ? "编辑" : "写下来";
  $("memory-drop").hidden = !on || !note;
  $("memory-clear").hidden = !on;
  $("memory-before").hidden = !note?.before.length;
  $("memory-before-count").textContent = note?.before.length ? `${note.before.length} 条` : "";
  // The latest first.
  $("memory-before-lines").replaceChildren(...[...(note?.before ?? [])].reverse().map((l) => lineItem(l)));
  $("tab-memory-note").querySelector(".memory-ask").dataset.open = notePath;
}

/** Gone meanwhile (deleted, or all forgotten): back to the list, where it can be undone. */
function leaveNote() {
  notePath = null;
  noteBlank = false;
  if ($("tab-memory-note").classList.contains("active")) backTo("memory-list", "ai");
}

/** A line; when it was noted, and whether the user wrote it, on hover. `updated`: the latest
 *  change asked for in words wrote it. */
function lineItem(line, updated = false) {
  const item = el("li", updated ? "updated" : "", line.text);
  if (line.day) item.title = `${longDay(line.day)}记下${line.mine ? " · 你写的" : ""}`;
  return item;
}

function startWrite() {
  if (!memoryOn()) return;
  const note = findNote(notePath);
  // As the user saw it: what is noted while they write isn't lost when they save.
  writingFrom = note ? note.lines.map((l) => l.text) : [];
  const text = $("memory-text");
  text.value = writingFrom.join("\n");
  text.placeholder = notePath === PORTRAIT ? "你是个什么样的人，最近怎样，你们怎么相处" : `一行一件事，比如：\n${kindOf(notePath)?.example ?? ""}`;
  text.dispatchEvent(new Event("input"));
  $("memory-write").hidden = false;
  $("memory-lines").hidden = true;
  $("memory-portrait").hidden = true;
  $("memory-edit").hidden = true;
  $("memory-drop").hidden = true;
  showDock();
  text.focus();
}

/** Whether the page on show has words in it that aren't saved: a new note, or one being changed. */
function unsaved() {
  const page = document.querySelector("section.active")?.id;
  if (page === "tab-memory-new") return Boolean($("memory-new-name").value.trim() || $("memory-new-text").value.trim());
  if (page === "tab-memory-note" && !$("memory-write").hidden) return $("memory-text").value !== writingFrom.join("\n");
  return false;
}

function closeWrite() {
  $("memory-write").hidden = true;
  $("memory-lines").hidden = false;
  $("memory-portrait").hidden = false;
  showDock();
}

/** Done once the backend has it; the page shows it again then (the "memory" event). */
const editMemory = (edit) => invoke("memory_edit", { edit });

/** What a change asked for in words made (`Made` in memory.rs), in words; "" for nothing. */
function madeText(made) {
  const kinds = [
    [made?.added, "加了", "行"],
    [made?.changed, "改了", "行"],
    [made?.dropped, "删了", "行"],
    [made?.about, "改了", "条摘要"],
  ];
  return kinds
    .filter(([n]) => n)
    .map(([n, verb, unit]) => `${verb} ${n} ${unit}`)
    .join("、");
}

function setNotice(next) {
  notice = next && { ...next, id: ++noticeId };
  showDock();
}

/** The note deleted while a change was under way, if one was: its bar says so after what
 *  came of the change, with the way to bring it back. */
let droppedMeanwhile = null;

/** What came of something else done on the page (saved, deleted): not while a change is under
 *  way, whose bar says so until it says what came of it; a note deleted meanwhile is said
 *  after that. */
function sayDone(next) {
  if (!asking.busy) return setNotice(next);
  if (next.kind === "dropped") droppedMeanwhile = next.path;
}

/** Lines that don't fit are cut when kept: said while writing, not found out after. */
function sayLines(text, note) {
  const long = text.value.split("\n").findIndex((l) => [...l.trim()].length > LINE_MAX);
  note.textContent = long < 0 ? `一行一件事，每行最多 ${LINE_MAX} 字` : `第 ${long + 1} 行超过 ${LINE_MAX} 字，多出来的存不下`;
  note.classList.toggle("bad", long >= 0);
}

const linesOf = (text) =>
  text.value
    .split("\n")
    .map((l) => l.trim())
    .filter(Boolean);

/** Whether `path` may go: only the last note deleted can be brought back, so deleting
 *  another while one waits there is asked first (also when a note is saved empty). */
async function mayDrop(path) {
  const waiting = memory?.undo;
  if (!waiting || waiting === path) return true;
  return askFirst({
    title: `删掉「${noteName(path)}」？`,
    text: `只能找回最后删掉的一条：删了它，刚才删掉的「${whereName(waiting)}」就找不回了。`,
    ok: "删掉",
  });
}

/** Deletes a note, saying so with a way to bring it back. Only the note deleted last can
 *  be (memory.rs keeps one): with another still waiting to be, asked first. */
async function dropNote(path) {
  if (!(await mayDrop(path))) return;
  await editMemory(path === PORTRAIT ? { op: "portrait", text: "", day: memDay() } : { op: "drop", path });
  sayDone({ kind: "dropped", path });
  await showMemory();
}

/** What is lit up just now, and since when (`flash`). */
let lit = { paths: [], at: 0 };
/** As long as `.flash` lasts in settings.css. */
const FLASH_MS = 1800;

/** Lights up, once, what the page on screen marks as just changed: the rows of `paths` on the
 *  list, or the lines the latest change wrote on the note's page. */
function flash(paths) {
  lit = { paths, at: Date.now() };
  for (const row of document.querySelectorAll(".memory-row[data-path]")) lightUp(row, paths.includes(row.dataset.path));
  for (const line of document.querySelectorAll("#memory-lines li.updated")) lightUp(line, paths.includes(notePath));
}

/** Lights `e` up if it is lit (`flash`) and on screen: drawn again meanwhile (the "memory"
 *  event may come after), it goes on from where it was. */
function lightUp(e, on) {
  const since = Date.now() - lit.at;
  if (!on || since >= FLASH_MS || !e.closest("section.active")) return;
  e.classList.add("flash");
  e.style.animationDelay = `-${since}ms`;
}

/** Where a change was made, in the bar: a link to that note, unless it is gone or open. */
function whereLink(path) {
  const open = notePath === path && $("tab-memory-note").classList.contains("active");
  if (!findNote(path) || open) return el("b", "", whereName(path));
  const link = el("button", "link", whereName(path));
  link.type = "button";
  link.onclick = () => openNote(path);
  return link;
}

function undoButton(onClick, label = "撤销") {
  const b = el("button", "ghost", label);
  b.type = "button";
  // Once: the bar says what came of it when it is done.
  b.onclick = () => {
    b.disabled = true;
    onClick();
  };
  return b;
}

/** Brings back the note deleted last (`path`), saying so. */
async function restoreDropped(path) {
  await editMemory({ op: "undo" });
  sayDone({ kind: "restored", path });
  await showMemory();
  flash([path]);
}

/** What the bar says for `n`: a mark, the words, and the way to undo it while there is one. */
function noticeParts(n) {
  const text = el("span", "memory-words");
  let mark = icon("info");
  let act = null;
  let more = null;
  if (n.kind === "busy") {
    mark = '<span class="memory-dots"><i></i><i></i><i></i></span>';
    text.textContent = "正在照你的话改记忆…";
  } else if (n.kind === "done") {
    mark = icon("done");
    if (n.notes.length) {
      text.append("已更新记忆，在 ");
      n.notes.slice(0, 2).forEach((path, i) => text.append(...(i ? ["、"] : []), whereLink(path)));
      text.append(n.notes.length > 2 ? ` 等 ${n.notes.length} 条笔记里${n.what}` : ` 中${n.what}`);
    } else text.textContent = `已更新记忆：${n.what}`;
    // While nothing else has changed the notes since (the model may have misread it).
    if (memory?.unchange) {
      act = undoButton(async () => {
        // Not once something else changed the notes since: the backend says whether it did.
        let undone = false;
        let error = "";
        try {
          undone = await invoke("memory_unchange");
        } catch (err) {
          error = String(err);
        }
        // memory.rs says no for these two.
        error ||= memoryOn() ? "笔记在这期间又变过了" : "记忆关掉了";
        if (undone) touched = { notes: [], lines: [] };
        setNotice(undone ? { kind: "undone" } : { kind: "unundone", error });
        await showMemory();
      });
    }
  } else if (n.kind === "none") {
    text.textContent = "没看出要改什么，换个说法试试？";
  } else if (n.kind === "failed") {
    // Red behind a "!", as an error is (settings.css), not the info mark.
    mark = "";
    text.textContent = `没改成：${n.error}`;
  } else if (n.kind === "undone") {
    mark = icon("undo");
    text.textContent = "撤销了刚才的改动";
  } else if (n.kind === "unundone") {
    mark = "";
    text.textContent = `没撤销成：${n.error}`;
  } else if (n.kind === "dropped") {
    mark = icon("trash");
    text.append("删掉了 ", el("b", "", whereName(n.path)));
    // Only the last one deleted comes back.
    if (memory?.undo === n.path) act = undoButton(() => restoreDropped(n.path));
  } else if (n.kind === "restored") {
    mark = icon("undo");
    text.append("找回了 ", whereLink(n.path));
  } else if (n.kind === "saved") {
    mark = icon("done");
    text.append("存好了 ", whereLink(n.path));
  }
  // Deleted while the change was under way, and still the one that comes back.
  if (n.dropped && memory?.undo === n.dropped) {
    text.append("；期间删掉了 ", el("b", "", whereName(n.dropped)));
    more = undoButton(() => restoreDropped(n.dropped), "找回");
  }
  const holder = el("span", "memory-mark");
  holder.innerHTML = mark;
  return [...holder.childNodes, text, ...[act, more].filter(Boolean)];
}

/** The bottom of the list and of a note's page, as `asking` and `notice` have it: the bar
 *  says what came of the latest change (lit up anew for each), the boxes are greyed while one
 *  is under way. */
function showDock() {
  const on = memoryOn();
  for (const dock of document.querySelectorAll(".memory-dock")) {
    const form = dock.querySelector(".memory-ask");
    const input = form.querySelector("input");
    // Not on the note's page while it is written in by hand: one change at a time. Nor for
    // what the pet makes of the user, which isn't lines to change.
    const notePage = !!dock.closest("#tab-memory-note");
    form.hidden = !on || (notePage && (notePath === PORTRAIT || !$("memory-write").hidden));
    input.disabled = form.querySelector("button[type=submit]").disabled = asking.busy;
    form.classList.toggle("busy", asking.busy);
    form.classList.toggle("ready", !asking.busy && !!input.value.trim());
    const bar = dock.querySelector(".memory-notice");
    bar.hidden = !on || !notice;
    if (bar.hidden) continue;
    bar.className = `memory-notice ${notice.kind}`;
    bar.replaceChildren(...noticeParts(notice));
    if (bar.dataset.id !== String(notice.id)) {
      bar.dataset.id = notice.id;
      bar.style.animation = "none";
      void bar.offsetWidth;
      bar.style.animation = "";
    }
  }
}

/** "告诉它要改什么", as in Claude's memory: the model makes the change in the notes
 *  (memory_change), as lines the user wrote; on a note's page, that note is meant unless
 *  another is named. The bar says where it changed what, the rows and lines it touched are
 *  marked, and it can be undone while nothing else has changed the notes since. */
function initAsk(form) {
  const input = form.querySelector("input");
  form.querySelector("button[type=submit]").innerHTML = SEND_ICON;
  input.oninput = () => form.classList.toggle("ready", !asking.busy && !!input.value.trim());
  form.onsubmit = async (e) => {
    e.preventDefault();
    const text = input.value.trim();
    if (!text || asking.busy) return;
    const open = form.dataset.open || null;
    asking.busy = true;
    droppedMeanwhile = null;
    touched = { notes: [], lines: [] };
    setNotice({ kind: "busy" });
    showNotes(memoryOn());
    if (notePath) showNote(memoryOn());
    let made = null;
    let failed = "";
    try {
      // Today as the chat is told it, with the weekday, for "下周五" and the like.
      const today = new Date().toLocaleDateString("zh-CN", { dateStyle: "full" });
      made = await invoke("memory_change", { text, open, today, day: memDay() });
    } catch (err) {
      failed = String(err);
    }
    asking.busy = false;
    const what = madeText(made);
    if (what) touched = { notes: made.notes ?? [], lines: made.lines ?? [] };
    const dropped = droppedMeanwhile;
    droppedMeanwhile = null;
    const said = failed ? { kind: "failed", error: failed } : what ? { kind: "done", what, notes: touched.notes } : { kind: "none" };
    setNotice({ ...said, dropped });
    // Done, or written about another note than the one open now: sent again, it would be
    // taken as about this one.
    if (what || (form.dataset.open || null) !== open) input.value = "";
    // For where it changed things, and whether it can be undone, as the backend has it now.
    await showMemory();
    flash(touched.notes);
    if (!form.hidden && form.offsetParent) input.focus();
  };
}

/** A new note of one of the kinds that are many, under a name the user gives it. */
function openNew() {
  if (!memoryOn()) return;
  document.querySelector('input[name="memory-new-kind"][value="习惯"]').checked = true;
  $("memory-new-name").value = "";
  $("memory-new-text").value = "";
  showNew();
  showTab("memory-new", "ai");
  $("memory-new-name").focus();
}

/** The note the new one is, as memory.rs keeps its path ("" without a name): in the order
 *  `note_path` cleans it, so that the two agree. Without slashes or colons, as a model writes
 *  "<path>：…" about it; and without control characters. */
function newPath() {
  const kind = document.querySelector('input[name="memory-new-kind"]:checked').value;
  const name = [
    ...$("memory-new-name")
      .value.trim()
      .replace(/[<>「」`*]+$/, "")
      .replace(/[/／\\:：\u0000-\u001f\u007f-\u009f]/g, "")
      .trim(),
  ]
    .slice(0, NAME_MAX)
    .join("")
    .trim();
  return name ? `${kind}/${name}` : "";
}

function showNew() {
  const kind = NOTE_KINDS.find((k) => k.path === document.querySelector('input[name="memory-new-kind"]:checked').value);
  $("memory-new-name").placeholder = `比如：${kind.sample}`;
  $("memory-new-text").placeholder = `一行一件事，比如：\n${kind.example}`;
  sayLines($("memory-new-text"), $("memory-new-note"));
  const path = newPath();
  if (path && findNote(path)) {
    const there = `已经有「${noteName(path)}」了，存的时候接在它后面`;
    const note = $("memory-new-note");
    // A line too long is said first: it is what to fix before saving.
    note.textContent = note.classList.contains("bad") ? `${note.textContent}；${there}` : there;
  }
  $("memory-new-save").disabled = !path || !linesOf($("memory-new-text")).length;
}

function initMemory() {
  $("memory-list-open").onclick = () => {
    // What came of a change made before isn't news when the list is opened again.
    if (!asking.busy) {
      touched = { notes: [], lines: [] };
      notice = null;
      showNotes(memoryOn());
      showDock();
    }
    showTab("memory-list", "ai");
  };
  for (const form of document.querySelectorAll(".memory-ask")) initAsk(form);
  $("memory-new").onclick = openNew;
  for (const radio of document.querySelectorAll('input[name="memory-new-kind"]')) radio.onchange = showNew;
  $("memory-new-name").oninput = showNew;
  $("memory-new-text").oninput = showNew;
  $("memory-new-cancel").onclick = () => backTo("memory-list", "ai");
  $("memory-new-save").onclick = async () => {
    const path = newPath();
    const lines = linesOf($("memory-new-text"));
    if (!path || !lines.length) return;
    // One that is there already: what was written goes after what it has.
    const was = findNote(path)?.lines.map((l) => l.text) ?? [];
    await editMemory({ op: "write", path, lines: [...was, ...lines], was, day: memDay() });
    await showMemory();
    if (!findNote(path)) return showTab("memory-list", "ai");
    openNote(path);
    sayDone({ kind: "saved", path });
  };
  $("memory-edit").onclick = startWrite;
  $("memory-text").oninput = () => {
    const note = $("memory-text-note");
    if (notePath !== PORTRAIT) return sayLines($("memory-text"), note);
    // Not lines: one length for all of it, said only once it comes near that.
    const n = [...$("memory-text").value.trim()].length;
    note.textContent = n > PORTRAIT_MINE_MAX ? `超过 ${PORTRAIT_MINE_MAX} 字，多出来的存不下` : n > PORTRAIT_MINE_MAX * 0.8 ? `${n} / ${PORTRAIT_MINE_MAX} 字` : "";
    note.classList.toggle("bad", n > PORTRAIT_MINE_MAX);
  };
  $("memory-cancel").onclick = () => {
    closeWrite();
    // Opened to write one with nothing in it: nothing to show.
    if (!findNote(notePath)) return leaveNote();
    showNote(memoryOn());
  };
  $("memory-save").onclick = async () => {
    const path = notePath;
    const lines = linesOf($("memory-text"));
    const there = !!findNote(path);
    // Written empty, it is deleted, and can be brought back (memory.rs): asked first as
    // for the delete button, with the text left as it is if they say no.
    if (there && !lines.length && !(await mayDrop(path))) return;
    if (notePath !== path) return;
    closeWrite();
    if (!there && !lines.length) return leaveNote();
    const day = memDay();
    await editMemory(path === PORTRAIT ? { op: "portrait", text: $("memory-text").value, day } : { op: "write", path, lines, was: writingFrom, day });
    sayDone(lines.length ? { kind: "saved", path } : { kind: "dropped", path });
    await showMemory();
  };
  // Not to be undone: asked first.
  $("memory-clear").onclick = async () => {
    const path = notePath;
    const sure = await askFirst({
      title: `清空「${noteName(path)}」以前的说法？`,
      text: `${findNote(path)?.before.length ?? 0} 条改掉的旧说法和过去的事一起删掉，不能恢复。`,
      ok: "清空",
    });
    if (sure && notePath === path) editMemory({ op: "clear", path });
  };
  // Brought back from the bar below.
  $("memory-drop").onclick = () => dropNote(notePath);
  $("memory-dream").onclick = () => {
    $("memory-dream").textContent = "整理中…";
    $("memory-dream").disabled = true;
    dreaming = true;
    invoke("memory_dream", { day: memDay(), why: "manual" }).finally(dreamDone);
  };
  $("memory-forget").onclick = async () => {
    const sure = await askFirst({
      title: "全部忘掉？",
      text: "它记得的事、写下的你、认识的天数和里程碑都会删掉，不能恢复。\n只想停一停的话，关掉「记住我们的事」就好。",
      ok: "全部忘掉",
    });
    if (!sure) return;
    touched = { notes: [], lines: [] };
    notice = null;
    await editMemory({ op: "forget" });
  };
  // Switching memory on or off changes what the page says.
  for (const key of ["memory.enabled", "ai.enabled"]) document.querySelector(`[data-key="${key}"]`).addEventListener("input", showMemory);
  listen("memory", () => showMemory());
  showMemory();
}

function dreamDone() {
  dreaming = false;
  $("memory-dream").textContent = "现在整理一次";
  $("memory-dream").disabled = !memoryOn();
}


// ---------------------------------------------------------------- recap

// What got done with Claude (recap.rs), a day, a week (Monday to Sunday) or a month at a
// time, under a heat map of half a year of days, on which those on show are marked (heat.js).
// Days start at 05:00. A day missing is no data (the pet wasn't running), shown apart from a zero.

/** The hours of a day in the order they come: 05 … 23, 00 … 04. */
const RECAP_HOURS = [...Array(24)].map((_, i) => (i + 5) % 24);
const WEEKDAYS = "一二三四五六日";
let recap = { days: {} };
let recapView = "week";
/** What the heat map is of: time at work ("busy"), or the tokens used ("tokens"). */
let recapBy = "busy";
/** tokens.js and heat.js, once the page has them. */
let tokenKit = null;
let heatKit = null;
/** The tokens used by day, as tokens.js has them; null until they have been counted. */
let tokens = null;
/** The days on the heat map, up to `today`: { today, cells: [{ day, el }] }, and the one the
 *  cursor is on. */
let heat = null;
let heatDay = null;
/** The first day of the period shown, "YYYY-MM-DD". */
let recapStart = null;

const ymd = (d) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
const parseDay = (day) => {
  const [y, m, d] = day.split("-").map(Number);
  return new Date(y, m - 1, d);
};
const addDays = (day, n) => {
  const d = parseDay(day);
  d.setDate(d.getDate() + n);
  return ymd(d);
};
const weekday = (day) => (parseDay(day).getDay() + 6) % 7;
/** Minutes after 05:00: the order times of day come in within one day. */
const dayMinute = (hm) => {
  const [h, m] = hm.split(":").map(Number);
  return (h * 60 + m + 1440 - 300) % 1440;
};

/** The first day of the period `view` that `day` is in. */
function periodStart(view, day) {
  if (view === "week") return addDays(day, -weekday(day));
  if (view === "month") return `${day.slice(0, 8)}01`;
  return day;
}

function periodDays(view, start) {
  if (view === "day") return [start];
  const n = view === "week" ? 7 : new Date(parseDay(start).getFullYear(), parseDay(start).getMonth() + 1, 0).getDate();
  return [...Array(n)].map((_, i) => addDays(start, i));
}

function shiftPeriod(view, start, by) {
  if (view === "day") return addDays(start, by);
  if (view === "week") return addDays(start, 7 * by);
  const d = parseDay(start);
  return ymd(new Date(d.getFullYear(), d.getMonth() + by, 1));
}

/** [number, unit], the number possibly with a unit of its own inside: "3 小时 5 分". */
function durationText(secs) {
  const m = Math.round(secs / 60);
  if (m < 60) return [m, "分钟"];
  // Past ten hours the minutes no longer matter, and would not fit; past a hundred, nor do the
  // tenths of one.
  if (m >= 6000) return [Math.round(m / 60), "小时"];
  if (m >= 600) return [Math.round(m / 6) / 10, "小时"];
  const h = Math.floor(m / 60);
  return m % 60 ? [`${h}<small>小时</small>${m % 60}`, "分"] : [h, "小时"];
}

async function showRecap() {
  [tokenKit, heatKit] = await Promise.all([import("./tokens.js"), import("./heat.js")]);
  recap = await invoke("recap_get");
  // Without the hooks there is nothing to count.
  $("recap-nohooks").hidden = await invoke("hooks_installed");
  if (recap.open != null) openRecapWeek(recap.open);
  drawRecap();
  if (recapBy === "tokens") countTokens();
}

/** Has the backend count the tokens used up to now, which takes a while the first time, and
 *  shows them. */
async function countTokens() {
  try {
    tokens = tokenKit.daysOf((await invoke("tokens_get")).slots);
  } catch (e) {
    if (!tokens && recapBy === "tokens") {
      $("heat-map").classList.remove("counting");
      [$("heat-total").textContent, $("heat-since").textContent] = ["没能数出来", String(e)];
      $("heat-since").classList.add("bad");
    }
    return;
  }
  if (recapBy === "tokens") drawRecap();
}

/** `week`: its Monday, or "" for this week (the menu's "回顾…"). */
function openRecapWeek(week) {
  setPeriod("week", week || memDay());
  showTab("recap");
}

/** The day, week or month (`view`) that `day` is in. */
function setPeriod(view, day) {
  recapView = view;
  recapStart = periodStart(view, day);
  document.querySelector(`input[name=recap-view][value="${view}"]`).checked = true;
}

function drawRecap() {
  if (!heatKit) return;
  const today = memDay();
  recapStart ??= periodStart(recapView, today);
  const days = periodDays(recapView, recapStart);
  const data = days.map((d) => recap.days[d] || null);
  const end = days.at(-1);
  const known = [Object.keys(recap.days).sort()[0], recapBy === "tokens" && tokens?.first];
  const earliest = known.filter(Boolean).sort()[0] || today;
  $("recap-prev").disabled = recapStart <= earliest;
  $("recap-next").disabled = end >= today;
  $("recap-range").textContent = rangeText(days, today);
  drawHeat(days, today);
  drawStats(days, data);
  drawProjects(data);
}

function rangeText(days, today) {
  const [a, b] = [parseDay(days[0]), parseDay(days.at(-1))];
  if (recapView === "day") {
    const name = days[0] === today ? "今天" : days[0] === addDays(today, -1) ? "昨天" : `周${WEEKDAYS[weekday(days[0])]}`;
    return `${longDay(days[0])} · ${name}`;
  }
  if (recapView === "week") {
    const name = days[0] === periodStart("week", today) ? "本周" : days[0] === periodStart("week", addDays(today, -7)) ? "上周" : "";
    // What the end has that the start doesn't say: "2026年12月7日–13日", "–1月4日" in another month.
    const end =
      a.getFullYear() !== b.getFullYear() ? longDay(days.at(-1)) : a.getMonth() !== b.getMonth() ? `${b.getMonth() + 1}月${b.getDate()}日` : `${b.getDate()}日`;
    const span = `${longDay(days[0])}–${end}`;
    return name ? `${span} · ${name}` : span;
  }
  return `${a.getFullYear()}年${a.getMonth() + 1}月`;
}

const sum = (list) => list.reduce((a, b) => a + b, 0);

function drawStats(days, data) {
  const box = $("recap-stats");
  box.innerHTML = "";
  const seen = data.filter(Boolean);
  const tasks = sum(seen.map((d) => sum(d.done)));
  const busy = sum(seen.map((d) => sum(d.busy)));
  // The latest finish, and on which day when there is more than one.
  let last = null;
  data.forEach((d, i) => {
    if (d?.last && (!last || dayMinute(d.last) > dayMinute(last.at))) last = { at: d.last, day: days[i] };
  });
  // Finished between 23:00 and 05:00.
  const late = sum(seen.map((d) => d.done[23] + d.done[0] + d.done[1] + d.done[2] + d.done[3] + d.done[4]));
  const hours = RECAP_HOURS.map((h) => sum(seen.map((d) => d.busy[h])));
  const peak = Math.max(...hours);
  const peakHour = RECAP_HOURS[hours.indexOf(peak)];
  const none = !seen.length;
  const tiles = [
    ["done", "搞定的任务", tasks, "个"],
    ["busy", "一起忙了", ...durationText(busy)],
    ["last", "最晚收工", last ? last.at.replace(/^0/, "") : "", last && recapView !== "day" ? `周${WEEKDAYS[weekday(last.day)]}` : ""],
    ["late", "深夜收工", late, "次"],
    ["sessions", "会话", sum(seen.map((d) => d.sessions)), "个"],
    ["approvals", "批过的权限", sum(seen.map((d) => d.approvals)), "次"],
    ["errors", "出错", sum(seen.map((d) => d.errors)), "次"],
    ["peak", "最忙的钟点", peak ? `${peakHour}–${(peakHour + 1) % 24}` : "", peak ? "点" : ""],
  ];
  for (const [name, title, value, unit] of tiles) {
    const tile = el("div", "stat");
    tile.innerHTML = `<span class="name">${icon(name)}${title}</span><span class="value"></span>`;
    const v = tile.querySelector(".value");
    // No data is a dash; nothing done is a zero.
    if (none || value === "") {
      v.textContent = "—";
      v.classList.add("empty");
    } else {
      v.innerHTML = `${value}<small>${unit}</small>`;
    }
    box.append(tile);
  }
  const counted = recapBy === "tokens" && tokens;
  $("recap-tokens-note").hidden = !counted;
  if (counted) box.append(tokenTile(tokenKit.sumOf(days.map((day) => tokens.days.get(day)))));
}

/** Under the others, as wide as all of them: the tokens used, and what they were. */
function tokenTile(t) {
  const tile = el("div", "stat all");
  tile.innerHTML = `<span class="name">${icon("tokens")}Token</span>`;
  const value = el("span", "value", tokenKit.countText(t.all));
  const parts = el("span", "parts");
  parts.append(...tokenParts(t).map(([name, n]) => partOf(name, n)));
  tile.append(value, parts);
  return tile;
}

/** What `t` tokens were, each with how many. */
const tokenParts = (t) => [["输出", t.back], ["新输入", t.sent], ["写缓存", t.written], ["读缓存", t.read]];

function partOf(name, n) {
  const part = el("span", "", `${name} `);
  part.append(el("b", "", tokenKit.countText(n)));
  return part;
}

/** "12月3日", for a day of this half year. */
const shortDay = (day) => longDay(day).split("年")[1];

/** What the heat map is of: each day's `amount` (null with nothing known of it), from how much on
 *  it takes the next shade, what is said of them all, and of one of them with the cursor on it. */
function heatOf(cells) {
  const { MINUTES, TOKENS, stepsOf, minutesText } = heatKit;
  if (recapBy === "tokens") {
    const on = (day) => tokens?.days.get(day);
    const all = tokenKit.sumOf(cells.map(({ day }) => on(day))).all;
    return {
      amount: (day) => (!tokens?.first || day < tokens.first ? null : (on(day)?.all ?? 0)),
      steps: stepsOf([...(tokens?.days.values() ?? [])].map((t) => t.all), TOKENS),
      stepText: tokenKit.countText,
      unknown: "没有记录",
      zero: "没用",
      total: tokens ? `${tokenKit.countText(all)} token` : "正在数…",
      since: tokens ? (first, n) => `${first}以来，有 ${n} 天用过` : () => "在翻 Claude Code 的对话记录，第一次要等几秒",
      tell: (day) => [`${tokenKit.countText(on(day).all)} token`, ...tokenParts(on(day)).map(([name, n]) => partOf(name, n))],
    };
  }
  const minutes = (day) => Math.round(sum(recap.days[day].busy) / 60);
  return {
    amount: (day) => (recap.days[day] ? minutes(day) : null),
    steps: stepsOf(Object.keys(recap.days).map(minutes), MINUTES),
    stepText: minutesText,
    unknown: "没开着",
    zero: "没在忙",
    total: plain(durationText(sum(cells.map(({ day }) => (recap.days[day] ? sum(recap.days[day].busy) : 0))))),
    since: (first, n) => `${first}以来，有 ${n} 天在忙`,
    tell: (day) => {
      const { done, last } = recap.days[day];
      const n = sum(done);
      return [plain(durationText(sum(recap.days[day].busy))), ...(n ? [el("span", "", `搞定 ${n} 个任务`)] : []), ...(last ? [el("span", "", `${last.replace(/^0/, "")} 收工`)] : [])];
    },
  };
}

/** What `durationText` gives, as words alone: "3 小时 5 分". */
const plain = ([n, unit]) => `${String(n).replace(/<.?small>/g, " ")} ${unit}`;

/** Half a year of days, a shade each, with a line round `days`, those on show. */
function drawHeat(days, today) {
  if (heat?.today !== today) buildHeat(today);
  const of = heatOf(heat.cells);
  const amounts = heat.cells.map(({ day }) => of.amount(day));
  heat.cells.forEach(({ day, el: cell }, i) => {
    cell.className = `cell ${amounts[i] === null ? "none" : `l${heatKit.shadeOf(amounts[i], of.steps)}`}`;
    cell.ariaLabel = `${shortDay(day)} 周${WEEKDAYS[weekday(day)]}，${dayWords(of, day, amounts[i])}`;
  });
  const path = heatKit.outlineOf(days[0], days.at(-1), today);
  heat.line.style.opacity = path ? 1 : 0;
  if (path) {
    const d = `M${path.map((at) => at.join(" ")).join("L")}Z`;
    heat.line.setAttribute("d", d);
    // As a style too, for it to slide from one week to the next.
    heat.line.style.d = `path("${d}")`;
  }
  const known = heat.cells[amounts.findIndex((n) => n !== null)]?.day;
  const counting = recapBy === "tokens" && !tokens;
  $("heat-map").classList.toggle("counting", counting);
  $("heat-total").textContent = of.total;
  $("heat-since").classList.remove("bad");
  $("heat-since").textContent = known || counting ? of.since(known && shortDay(known), amounts.filter(Boolean).length) : "还没有记录";
  drawLegend(of, amounts);
  if (heatDay) showDayTip();
}

/** The map for `today`, its days still without their shades: those only change after that, so that
 *  they fade from one to the other. */
function buildHeat(today) {
  const box = $("heat-map");
  box.replaceChildren();
  box.role = "group";
  box.ariaLabel = "半年里的每一天：方向键换一天，回车看那天";
  for (const { first, month, col } of heatKit.monthsTo(today)) {
    // Two columns' room, but none past the last one: a column more would push the cells along.
    const last = col === heatKit.WEEKS - 1;
    const name = el("button", last ? "month last" : "month", `${month}月`);
    name.style.gridColumn = `${col + 2} / span ${last ? 1 : 2}`;
    name.onclick = () => {
      setPeriod("month", first);
      drawRecap();
    };
    box.append(name);
  }
  for (const row of [0, 2, 4, 6]) {
    const name = el("span", "weekday", WEEKDAYS[row]);
    name.style.gridRow = row + 2;
    box.append(name);
  }
  // Each day a button with what it was as its name (drawHeat); one of them at a time is reached
  // with Tab, the others from it with the arrow keys.
  const cells = heatKit.cellsTo(today).map(({ day, col, row }) => {
    const cell = el("i");
    cell.dataset.day = day;
    cell.role = "button";
    cell.tabIndex = day === today ? 0 : -1;
    cell.style.gridArea = `${row + 2} / ${col + 2}`;
    return { day, el: cell };
  });
  box.append(...cells.map((c) => c.el));
  box.insertAdjacentHTML("beforeend", `<svg viewBox="0 0 ${heatKit.WEEKS} 7" preserveAspectRatio="none" aria-hidden="true"><path /></svg>`);
  heat = { today, cells, line: box.querySelector("path") };
}

/** Under the map: what its shades stand for, from how much on each starts where two of them meet,
 *  and the days without one, if there are any. */
function drawLegend(of, amounts) {
  const item = (cls, text) => {
    const box = el("span");
    box.append(el("i", `cell ${cls}`), text);
    return box;
  };
  const items = [];
  if (amounts.includes(null)) items.push(item("none", of.unknown));
  if (amounts.includes(0)) items.push(item("l0", of.zero));
  const ramp = el("span", "ramp");
  ramp.append(...[1, 2, 3, 4].map((n) => el("i", `cell l${n}`)), ...of.steps.map((n) => el("small", "", of.stepText(n))));
  $("heat-legend").replaceChildren(...items, ramp);
  // With no shades on the map, there is nothing to tell of them; the room for it stays.
  $("heat-legend").classList.toggle("hush", !amounts.some(Boolean));
}

/** What `day`, with `amount`, was: first what the map's shade is of, then the rest. */
const dayParts = (of, day, amount) => (amount ? of.tell(day) : [amount === null ? of.unknown : of.zero]);

/** The same as words, for a screen reader: "2 小时 5 分，搞定 3 个任务". */
const dayWords = (of, day, amount) => dayParts(of, day, amount).map((part) => (typeof part === "string" ? part : part.textContent)).join("，");

/** What the day under the cursor, or with the focus on it, was: over it, or under it when there
 *  is no room above. */
function showDayTip() {
  const tip = $("heat-tip");
  const cell = heat.cells.find(({ day }) => day === heatDay);
  tip.hidden = !cell || !cell.el.offsetWidth;
  if (tip.hidden) return;
  const of = heatOf(heat.cells);
  const [said, ...more] = dayParts(of, heatDay, of.amount(heatDay));
  const parts = el("div", "parts");
  parts.append(...more);
  tip.replaceChildren(el("small", "", `${shortDay(heatDay)} 周${WEEKDAYS[weekday(heatDay)]}`), el("b", "", said), ...(more.length ? [parts] : []));
  const at = cell.el.getBoundingClientRect();
  const mid = at.left + at.width / 2;
  const left = Math.max(8, Math.min(mid - tip.offsetWidth / 2, innerWidth - 8 - tip.offsetWidth));
  // Not over the title bar either: the page scrolls under it.
  const above = at.top - tip.offsetHeight - 7;
  const under = above < document.querySelector("main").getBoundingClientRect().top + 4 && at.bottom + 7 + tip.offsetHeight <= innerHeight - 8;
  tip.classList.toggle("under", under);
  tip.style.left = `${left}px`;
  tip.style.top = `${under ? at.bottom + 7 : above}px`;
  tip.style.setProperty("--at", `${mid - left}px`);
}

function drawProjects(data) {
  const box = $("recap-projects");
  box.innerHTML = "";
  const totals = new Map();
  for (const d of data) for (const [name, [n, m]] of Object.entries(d?.projects || {})) {
    const t = totals.get(name) || [0, 0];
    totals.set(name, [t[0] + n, t[1] + m]);
  }
  const top = [...totals].sort((a, b) => b[1][0] - a[1][0] || b[1][1] - a[1][1]).slice(0, 6);
  if (!top.length) {
    const empty = el("div", "recap-empty");
    const seen = data.some(Boolean);
    // Sessions started without a folder count as tasks, under no project.
    const tasks = data.some((d) => d?.done.some(Boolean));
    empty.innerHTML = `<img src="assets/clawd/${seen ? "read_doze" : "life_bed_sleep"}.gif" alt="" /><span></span>`;
    empty.querySelector("span").textContent = tasks
      ? "这段时间的任务都在临时会话里，没有项目文件夹"
      : seen
        ? "这段时间还没一起完成任务，歇着也挺好～"
        : "这段时间我没开着，没有记录";
    box.append(empty);
    return;
  }
  const most = top[0][1][0];
  for (const [name, [n, m]] of top) {
    const row = el("div", "row project");
    const label = el("span", "text");
    label.append(el("b", "", name));
    const bar = el("span", "track");
    const fill = el("i");
    fill.style.width = `${Math.max(4, (n / most) * 100)}%`;
    bar.append(fill);
    const [v, unit] = m ? durationText(m * 60) : ["不到 1 ", "分钟"];
    const count = el("span", "count");
    count.innerHTML = `${n} 个<small> · ${v}${unit}</small>`;
    row.append(label, bar, count);
    row.title = name;
    box.append(row);
  }
}

function initRecap() {
  for (const radio of document.querySelectorAll("input[name=recap-view]")) {
    radio.onchange = () => {
      // To the period around today if the one shown has it, else around its first day.
      const today = memDay();
      const days = periodDays(recapView, recapStart || today);
      setPeriod(radio.value, days.includes(today) ? today : days[0]);
      drawRecap();
    };
  }
  for (const radio of document.querySelectorAll("input[name=recap-by]")) {
    radio.onchange = () => {
      recapBy = radio.value;
      drawRecap();
      if (recapBy === "tokens") countTokens();
    };
  }
  $("recap-prev").onclick = () => {
    recapStart = shiftPeriod(recapView, recapStart, -1);
    drawRecap();
  };
  $("recap-next").onclick = () => {
    recapStart = shiftPeriod(recapView, recapStart, 1);
    drawRecap();
  };
  // On the map, a click on a day shows that day.
  const map = $("heat-map");
  map.onclick = (e) => {
    const { day } = e.target.dataset;
    if (!day) return;
    setPeriod("day", day);
    drawRecap();
  };
  const tipOf = (day) => {
    heatDay = day;
    if (day) showDayTip();
    else $("heat-tip").hidden = true;
  };
  map.onpointerover = (e) => tipOf(e.target.dataset.day);
  map.onpointerleave = () => tipOf(null);
  // From the keyboard: the day with the focus shows as the one under the cursor does, Enter or
  // Space opens it, and the arrows go a day up or down and a week left or right.
  // The day with the focus is the one Tab comes back to, whether it got there by the keys or a click.
  map.addEventListener("focusin", (e) => {
    const { day } = e.target.dataset;
    if (!day) return;
    for (const c of heat.cells) c.el.tabIndex = c.el === e.target ? 0 : -1;
    tipOf(day);
  });
  map.addEventListener("focusout", (e) => !map.contains(e.relatedTarget) && tipOf(null));
  map.addEventListener("keydown", (e) => {
    const { day } = e.target.dataset;
    if (!day) return;
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      e.target.click();
      return;
    }
    const step = { ArrowUp: -1, ArrowDown: 1, ArrowLeft: -7, ArrowRight: 7 }[e.key];
    if (!step || e.altKey) return;
    e.preventDefault();
    const to = heat.cells.find((c) => c.day === addDays(day, step));
    if (!to) return;
    to.el.focus();
  });
  // The map scrolls away from under it; the card of the day with the keyboard's focus goes along,
  // as a day only half in sight is scrolled to when the arrows get to it.
  document.querySelector("main").addEventListener("scroll", () => {
    const at = document.activeElement;
    tipOf(map.contains(at) && at.matches(":focus-visible") ? at.dataset.day : null);
  });
  document.querySelector('nav button[data-tab="recap"]').addEventListener("click", showRecap);
  listen("recap-open", (e) => {
    openRecapWeek(e.payload);
    showRecap();
  });
  // New numbers come in as Claude works: once a minute while the page shows them.
  setInterval(() => $("tab-recap").classList.contains("active") && showRecap(), 60 * 1000);
  showRecap();
}

// ---------------------------------------------------------------- autostart

async function initAutostart() {
  const box = $("autostart");
  const [available, enabled] = await invoke("autostart_get");
  box.checked = enabled;
  box.disabled = !available;
  if (!available) $("autostart-note").textContent = "只有打包后的正式版能开机自启";
  box.onchange = async () => {
    const enable = box.checked;
    try {
      box.checked = await invoke("autostart_set", { enable });
      showError("autostart-error");
    } catch (e) {
      box.checked = !enable;
      showError("autostart-error", enable ? "没能设成开机自启" : "没能取消开机自启", e);
    }
  };
}

// ---------------------------------------------------------------- about

const REPO = "https://github.com/ReasonW6/clawd-pet";
/** The update status as update.rs last told it. */
let update;

async function initAbout() {
  $("about-repo").onclick = () => invoke("open_link", { url: REPO });
  $("about-issues").onclick = () => invoke("open_link", { url: `${REPO}/issues` });
  const note = $("about-log-note");
  const said = note.textContent;
  $("about-log").onclick = async () => {
    try {
      note.textContent = (await invoke("open_log")) ? said : "还没有日志，到现在没出过错";
      note.classList.remove("bad");
    } catch (e) {
      note.textContent = `没能打开日志：${e}`;
      note.classList.add("bad");
    }
  };
  $("about-logs").onclick = () => invoke("open_data_folder");
  // Links in the release notes go to the browser.
  $("update-notes").onclick = (e) => {
    const a = e.target.closest("a[href]");
    if (!a) return;
    e.preventDefault();
    invoke("open_link", { url: a.getAttribute("href") });
  };
  $("update-button").onclick = async () => {
    // `update` is still unset if clicked before update_get comes back.
    if (update?.phase !== "ready") return invoke("update_check");
    try {
      // Doesn't come back when it works: the pet quits for the installer. A click puts it
      // in whatever is going on (`auto: false`).
      await invoke("update_install", { auto: false });
    } catch (e) {
      $("update-note").textContent = `没能启动安装程序：${e}`;
      $("update-note").classList.add("bad");
    }
  };
  listen("update", (e) => showUpdate(e.payload));
  showUpdate(await invoke("update_get"));
}

/** "今天 14:32", or the date before that for an older one. */
function when(ms) {
  const d = new Date(ms);
  const hm = `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
  return d.toDateString() === new Date().toDateString() ? `今天 ${hm}` : `${longDay(ymd(d))} ${hm}`;
}

function showUpdate(s) {
  update = s;
  $("about-version").textContent = `版本 ${s.current}`;
  const button = $("update-button");
  const checked = s.checked ? `上次检查：${when(s.checked)}` : "";
  const [state, note, label] = !s.available
    ? ["开发版不检查更新", "", "检查更新"]
    : {
        idle: ["还没检查过", "", "检查更新"],
        checking: ["正在检查…", checked, "检查更新"],
        latest: ["已经是最新版本", checked, "检查更新"],
        downloading: [`正在下载 v${s.version}…${s.total ? ` ${Math.floor((s.got / s.total) * 100)}%` : ""}`, "", "检查更新"],
        ready: [`新版本 v${s.version} 已下载好`, "", "立即安装"],
        failed: ["检查更新失败", s.error, "重试"],
      }[s.phase];
  $("update-state").textContent = state;
  $("update-note").textContent = note;
  $("update-note").classList.toggle("bad", s.phase === "failed");
  button.textContent = label;
  button.className = s.phase === "ready" ? "primary" : "";
  button.disabled = !s.available || s.phase === "checking" || s.phase === "downloading";
  $("update-notes").hidden = !(s.phase === "ready" && s.notes);
  // Release notes are Markdown; markdown.js leaves out any HTML in them. A formula in them
  // shows as source until KaTeX is in, and is drawn again then.
  const draw = () => {
    if (update === s) $("update-notes").innerHTML = s.notes ? window.renderMarkdown(s.notes, draw) : "";
  };
  draw();
}

// ---------------------------------------------------------------- gallery

// A collection of what the pet has played on the desktop (collection.rs): those show in
// color and move under the mouse; the rest stay silhouettes named "???" until it plays them.

const DAY_MS = 24 * 60 * 60 * 1000;
/** Animations per milestone, as collection.rs cheers them. */
const COLLECT_STEP = 50;
/** slug -> a promise of a frame from the middle of the animation, or null. */
const keyFrames = new Map();

function keyFrame(slug) {
  if (!keyFrames.has(slug)) {
    const load = async () => {
      const data = await fetch(`assets/clawd/${slug}.gif`).then((r) => r.arrayBuffer());
      if (!window.ImageDecoder) return createImageBitmap(new Blob([data], { type: "image/gif" }));
      const decoder = new ImageDecoder({ data, type: "image/gif" });
      try {
        await decoder.tracks.ready;
        await decoder.completed;
        const { image } = await decoder.decode({ frameIndex: Math.floor(decoder.tracks.selectedTrack.frameCount / 2) });
        try {
          return await createImageBitmap(image);
        } finally {
          image.close();
        }
      } finally {
        decoder.close();
      }
    };
    keyFrames.set(slug, load().catch(() => null));
  }
  return keyFrames.get(slug);
}

/** Draws `slug`'s key frame on a canvas, or just its outline in the shadow color; false if
 *  there was none to draw. */
async function drawFrame(canvas, slug, shadow) {
  const frame = await keyFrame(slug);
  if (!frame) return false;
  const g = canvas.getContext("2d");
  g.globalCompositeOperation = "copy";
  g.drawImage(frame, 0, 0, canvas.width, canvas.height);
  if (!shadow) return true;
  g.globalCompositeOperation = "source-in";
  g.fillStyle = getComputedStyle(canvas).getPropertyValue("--shadow").trim() || "#d6ccbd";
  g.fillRect(0, 0, canvas.width, canvas.height);
  return true;
}

const longDate = (ms) => new Date(ms).toLocaleDateString("zh-CN", { year: "numeric", month: "long", day: "numeric" });

async function initGallery() {
  const list = await fetch("assets/clawd/manifest.json").then((r) => r.json());
  const record = await invoke("collection_get");
  const seen = record?.seen || {};
  // New: collected since the gallery was last opened (on a first visit, in the last day).
  const newSince = record?.visited || Date.now() - DAY_MS;
  const isNew = (m) => seen[m.slug]?.first > newSince;
  let theme = "";
  let filter = "all";
  let picked = null;

  if (record?.since) $("gallery-count").textContent = `${longDate(record.since)}开始收集`;
  $("total").textContent = list.length;
  $("progress-fill").parentElement.style.setProperty("--tick", `${(COLLECT_STEP / list.length) * 100}%`);

  // Tiles get their picture once scrolled near.
  const lazy = new IntersectionObserver(
    (entries) => {
      for (const e of entries) {
        if (!e.isIntersecting) continue;
        lazy.unobserve(e.target);
        const t = e.target;
        drawFrame(t.querySelector("canvas"), t.dataset.slug, t.classList.contains("unseen")).then((drawn) => drawn && t.classList.add("drawn"));
      }
    },
    { root: document.querySelector("main"), rootMargin: "300px 0px" },
  );

  /** Shows `m` up top; a click on its tile (`tile`) also has the pet play it, if collected. */
  const choose = (m, tile) => {
    const have = seen[m.slug];
    $("preview").hidden = !have;
    $("preview-shadow").hidden = Boolean(have);
    if (!tile) {
      // Before any click: the latest one collected.
      $("preview").src = `assets/clawd/${m.slug}.gif`;
      $("preview-name").textContent = `最近收集：${m.zh}`;
      $("preview-meta").textContent = `${longDate(have.first)}第一次见 · 点卡片让它在桌面上演一遍`;
      return;
    }
    picked = m.slug;
    $("grid").querySelectorAll(".picked").forEach((t) => t.classList.remove("picked"));
    tile.classList.add("picked");
    if (have) {
      $("preview").src = `assets/clawd/${m.slug}.gif`;
      $("preview-name").textContent = m.zh;
      $("preview-meta").textContent = `${longDate(have.first)}第一次见 · 在桌面上演过 ${have.count} 次`;
      emitTo("main", "play", m.slug);
    } else {
      drawFrame($("preview-shadow"), m.slug, true);
      $("preview-name").textContent = "???";
      $("preview-meta").textContent = `${m.themeZh} · 还没见它演过，多陪它待一会儿吧`;
    }
  };

  const tile = (m) => {
    const have = seen[m.slug];
    const t = el("button", `tile ${have ? "seen" : "unseen"}${m.slug === picked ? " picked" : ""}`);
    t.dataset.slug = m.slug;
    const canvas = el("canvas");
    canvas.width = canvas.height = 40;
    t.append(canvas, el("span", "", have ? m.zh : "???"));
    if (isNew(m)) t.append(el("i", "badge", "NEW"));
    t.title = have ? `${m.zh}\n${longDate(have.first)}第一次见` : "还没见它演过";
    if (have) {
      // Moves while the mouse is on it.
      t.onmouseenter = () => {
        const gif = el("img");
        gif.src = `assets/clawd/${m.slug}.gif`;
        t.append(gif);
      };
      t.onmouseleave = () => t.querySelector("img")?.remove();
    }
    t.onclick = () => choose(m, t);
    lazy.observe(t);
    return t;
  };

  const render = () => {
    const owned = list.filter((m) => seen[m.slug]);
    const fresh = owned.filter(isNew).length;
    $("have").textContent = owned.length;
    $("gallery-pct").textContent = owned.length === list.length ? "全部收集齐啦" : `${Math.floor((owned.length / list.length) * 100)}%`;
    $("progress-fill").style.width = `${(owned.length / list.length) * 100}%`;
    $("new-filter").hidden = !fresh;
    $("new-count").textContent = fresh;
    if (!fresh && filter === "new") {
      filter = "all";
      document.querySelector('[name="collect"][value="all"]').checked = true;
    }

    // A chip per category (import-assets.mjs), each with how much of it is collected.
    $("themes").innerHTML = "";
    // "所有分类", not "全部": that is the filter's, beside it.
    for (const [id, name] of [["", "所有分类"], ...new Map(list.map((m) => [m.theme, m.themeZh]))]) {
      const of = list.filter((m) => !id || m.theme === id);
      const got = of.filter((m) => seen[m.slug]).length;
      const chip = el("button", `${id === theme ? "active" : ""}${id && got === of.length ? " done" : ""}`, name);
      if (id) chip.append(el("small", "", `${got}/${of.length}`));
      chip.onclick = () => {
        theme = id;
        render();
      };
      $("themes").append(chip);
    }

    // Names of the ones not seen yet stay a secret, from the search too.
    const q = $("search").value.trim().toLowerCase();
    lazy.disconnect();
    $("grid").innerHTML = "";
    for (const m of list) {
      const have = seen[m.slug];
      if (theme && m.theme !== theme) continue;
      if ((filter === "have" && !have) || (filter === "missing" && have) || (filter === "new" && !isNew(m))) continue;
      if (q && !(have && `${m.zh} ${m.en} ${m.slug}`.toLowerCase().includes(q))) continue;
      $("grid").append(tile(m));
    }
    const empty = !$("grid").childElementCount;
    $("grid-empty").hidden = !empty;
    if (empty) {
      $("grid-empty").textContent = q ? "没找到。没见过的动画，名字还是秘密哦" : filter === "missing" ? "这些都收集齐啦" : "还没有收集到，多陪它待一会儿吧～";
    }
  };

  for (const radio of document.querySelectorAll('[name="collect"]')) {
    radio.onchange = () => {
      filter = radio.value;
      render();
    };
  }
  $("search").oninput = render;
  // What shows as new stays new until the gallery is opened the next time.
  document.querySelector('nav button[data-tab="gallery"]').addEventListener("click", () => invoke("collection_visit"), { once: true });
  // Every play on the pet, with its count; a new one is collected.
  listen("collected", (e) => {
    const { slug, first, count } = e.payload;
    const fresh = !seen[slug];
    seen[slug] = { first, count };
    // The grid is built anew only for a new one: the pet plays something every few
    // seconds, and rebuilding the cards would drop the one hovered or being clicked.
    if (fresh) return render();
    if (picked === slug) {
      $("preview-meta").textContent = `${longDate(first)}第一次见 · 在桌面上演过 ${count} 次`;
    }
  });
  render();
  const latest = list.filter((m) => seen[m.slug]).sort((a, b) => seen[b.slug].first - seen[a.slug].first)[0];
  if (latest) choose(latest);
}

// ---------------------------------------------------------------- boot

async function boot() {
  document.querySelectorAll("select").forEach(dropdown);
  config = await invoke("get_config");
  config.sys.folders ??= [];
  known = structuredClone(config);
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
  initMemory();
  initGallery();
  initRecap();
}

boot();
