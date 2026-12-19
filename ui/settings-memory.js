// The settings page's memory pages (settings.html `tab-memory-list`, `tab-memory-note`,
// `tab-memory-new`): what the pet remembers, listed as Claude's memory is, a group a heading and a
// note a row; a note's page to read and write it; a new note; and the box to tell it in words what
// to change, with the bar under it that says what came of the latest change and can undo it. What
// a note is and is called is notes.js.

import { el, SEND_ICON } from "./util.js";
import { $, icon } from "./settings-kit.js";
import { memDay, longDay } from "./days.js";
import { PORTRAIT, NOTE_KINDS, NOTE_GROUPS, LINE_MAX, PORTRAIT_MINE_MAX, kindOf, noteName, whereName, aboutOf, newNotePath, longLine, updatedAgo as updatedAgoOn, tidiedText, madeText, linesIn } from "./notes.js";
import { config } from "./settings-config.js";
import { askFirst } from "./settings-controls.js";
import { showTab, backTo } from "./settings-nav.js";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

let memory = null;
/** The button's dream is under way (its call comes back when it is over). */
let dreaming = false;
/** The note (its path) the note page shows; `PORTRAIT` for what the pet makes of the user. */
let notePath = null;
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

const memoryOn = () => config.ai.enabled && config.memory.enabled;
const findNote = (path) => (path === PORTRAIT ? portraitNote() : memory?.notes.find((n) => n.path === path));
/** What the pet makes of the user, as a note. */
function portraitNote() {
  if (!memory?.portrait) return undefined;
  const lines = memory.portrait.split("\n").map((text) => ({ text }));
  return { path: PORTRAIT, about: memory.portrait, lines, before: [], updated: memory.portraitDay };
}
/** When a note changed, as the list says it (notes.js). */
const updatedAgo = (day) => updatedAgoOn(day, memDay());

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
  $("memory-last").textContent = on ? tidiedText(memory) : "";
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
export function unsaved() {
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
  const long = longLine(text.value);
  note.textContent = long < 0 ? `一行一件事，每行最多 ${LINE_MAX} 字` : `第 ${long + 1} 行超过 ${LINE_MAX} 字，多出来的存不下`;
  note.classList.toggle("bad", long >= 0);
}

/** The lines written in a box, a thing each (notes.js). */
const linesOf = (box) => linesIn(box.value);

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

/** The note the new one is, as memory.rs keeps its path ("" without a name; notes.js). */
const newPath = () => newNotePath(document.querySelector('input[name="memory-new-kind"]:checked').value, $("memory-new-name").value);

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

export function initMemory() {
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
