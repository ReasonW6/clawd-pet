// The settings page's own controls, for every part of it (settings.js and its settings-*.js):
// the confirmation asked before what can't be undone, the remove button, the drop-down lists
// that stand in for <select>, the right-click menu, and errors said under a row.

import { el } from "./util.js";
import { $ } from "./settings-kit.js";


/** Asks before something that can't be brought back: true once the user says go ahead. */
export function askFirst({ title, text, ok }) {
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

/** `what`: what it takes away, for its name as a screen reader says it. */
export function removeButton(onClick, what = "") {
  const b = el("button", "icon");
  b.title = "移除";
  b.ariaLabel = what ? `移除${what}` : "移除";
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

/** For the ids of the items, which a screen reader is pointed at as the arrows go. */
let dropdownIds = 0;

export function dropdown(select) {
  const button = el("button", "dropdown");
  const label = el("span");
  button.append(label, el("i", "chevron"));
  // Read out as what the select stands for, and what is picked.
  button.setAttribute("aria-haspopup", "listbox");
  button.setAttribute("aria-expanded", "false");
  const name = select.getAttribute("aria-label") || select.labels?.[0]?.textContent.trim() || select.closest(".row")?.querySelector(".text b")?.textContent.trim() || "";
  select.classList.add("native");
  select.after(button);
  const show = () => {
    const option = select.selectedOptions[0];
    label.textContent = option?.textContent ?? "";
    if (name) button.setAttribute("aria-label", `${name}：${label.textContent || "未选"}`);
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
  list.id = `dropdown-${++dropdownIds}`;
  list.setAttribute("role", "listbox");
  if (button.hasAttribute("aria-label")) list.setAttribute("aria-label", button.getAttribute("aria-label").split("：")[0]);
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
    item.id = `${list.id}-${items.length}`;
    item.setAttribute("role", "option");
    item.setAttribute("aria-selected", String(option.selected));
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
    group.head.setAttribute("role", "presentation");
    groups.push(group);
    list.append(group.head);
    for (const option of child.children) add(option, group);
  }
  // Keyboard: the arrows move a mark, Enter picks it.
  // Unshown at first, but the arrows move on from the selected one.
  let marked = items.findIndex((item) => item.classList.contains("selected"));
  /** What has the focus, and so tells a screen reader which item is marked. */
  let focused = list;
  const mark = (i, scroll = true) => {
    items[marked]?.classList.remove("marked");
    marked = i;
    const item = items[i];
    if (!item) return focused.removeAttribute("aria-activedescendant");
    focused.setAttribute("aria-activedescendant", item.id);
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
    search.setAttribute("role", "combobox");
    search.setAttribute("aria-controls", list.id);
    search.setAttribute("aria-expanded", "true");
    search.setAttribute("aria-autocomplete", "list");
    focused = search;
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
  list.tabIndex = -1;
  // Its border, padding and the gap over the list take no focus: pressed there, the focus
  // would go to the page and close it.
  pop.onmousedown = (e) => e.target === pop && e.preventDefault();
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
  focused.focus();
  if (items[marked]) focused.setAttribute("aria-activedescendant", items[marked].id);
  button.classList.add("open");
  button.setAttribute("aria-expanded", "true");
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
  button.setAttribute("aria-expanded", "false");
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

/** Says what went wrong under a row, in words first and then as it was told (`e`). */
export function showError(id, words, e) {
  $(id).textContent = e === undefined ? "" : `${words}：${e}`;
  $(id).hidden = e === undefined;
}
