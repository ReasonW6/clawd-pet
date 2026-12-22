// The settings page's persona page (settings.html `tab-persona`): who the chat is (a preset, one
// rewritten, or one of the user's own), what the user wants of it in their own words, and the
// rest of the prompt part by part, each rewritable (prompt-parts.js).

import { el } from "./util.js";
import { $ } from "./settings-kit.js";
import { promptHash, keptPart, stalePart, syncBases } from "./prompt-parts.js";
import { config, save, TYPING_MS } from "./settings-config.js";
import { askFirst } from "./settings-controls.js";
import { showTab } from "./settings-nav.js";

const { invoke } = window.__TAURI__.core;

// What the user wants of the chat in their own words (config.ai.instructions), sent before
// everything else (ai/prompts.rs).

/** About as much as is worth writing there, in characters: past it, a note says so. */
const INSTRUCTIONS_MAX = 2000;

/** Starts the page, and the row on the AI chat's tab that opens it. */
export async function initPersona() {
  $("persona-open").onclick = () => {
    // Which of the parts go out now follows the settings, which may have changed since.
    renderPrompts();
    showTab("persona", "ai");
  };
  initInstructions();
  await initPersonas();
  await initPrompts();
}

function initInstructions() {
  const box = $("ai-instructions");
  box.value = config.ai.instructions || "";
  box.oninput = () => {
    config.ai.instructions = box.value;
    showInstructionsNote();
    personaSummary();
    save(TYPING_MS);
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

async function initPrompts() {
  promptParts = await invoke("ai_prompts");
  promptsIn = true;
  config.ai.promptBases ??= {};
  // A rewrite from before bases were kept was made against the default of the time, as far
  // as anyone knows. Rewrites of parts no longer sent stay until the user has seen them.
  if (syncBases(config.ai.prompts, config.ai.promptBases, promptParts)) save();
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
const retiredPrompts = () => (promptsIn ? Object.keys(config.ai.prompts).filter((key) => !promptParts.some((p) => p.key === key)) : []);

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
/** Whether they are in. The page can be opened before; until then no rewrite counts as one of a
 *  part no longer sent, or each would show with a button that deletes it. */
let promptsIn = false;

/** A rewrite made against a default that has changed since. */
const stalePrompt = (p) => stalePart(config.ai.prompts, config.ai.promptBases, p);

function foldPrompts(open) {
  $("prompts-box").hidden = !open;
  $("prompts-toggle").classList.toggle("open", open);
  $("prompts-toggle").ariaExpanded = String(open);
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
    save(TYPING_MS);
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
    save(TYPING_MS);
  };
  $("ai-persona-prompt").oninput = () => {
    const text = $("ai-persona-prompt").value;
    const { custom, preset } = currentPersona();
    // Emptied, or back to the preset, means no rewrite.
    if (custom) custom.prompt = text;
    else if (!text.trim() || text.trim() === preset.prompt.trim()) delete config.ai.personaPrompts[preset.id];
    else config.ai.personaPrompts[preset.id] = text;
    showPersonaNote();
    save(TYPING_MS);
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
    chip.ariaPressed = String(p.id === active);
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
