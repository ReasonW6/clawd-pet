// The settings page's pages: the tabs in the sidebar, the pages gone to from inside one (the AI
// chat's provider, persona and memory pages) and the way back from them, and the links between
// them. For every part of the page (settings.js and its settings-*.js).

import { $, icon } from "./settings-kit.js";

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

// The way back from a page within another: the button, and the words beside it that say where
// to (the mouse's own back button and Alt+Left press it: settings.js).
for (const back of document.querySelectorAll("button.back")) {
  const from = back.nextElementSibling;
  back.innerHTML = icon("back");
  back.title = `返回「${from.textContent}」`;
  back.ariaLabel = back.title;
  back.onclick = from.onclick = () => backTo(back.dataset.back, back.dataset.under);
}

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
export function showTab(id, under = id) {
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
export function backTo(id, under) {
  showTab(id, under);
  document.querySelector("main").scrollTop = scrolled[id] ?? 0;
}
