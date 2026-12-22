// The settings page's AI chat: the switch on its tab (settings.html `tab-ai`), and the provider
// page (`tab-provider`): which provider, its address and model, the keys (kept in the Windows
// Credential Manager, never in the config), how it searches, and its reasoning levels with
// the slider they are picked on (settings-effort.js). The persona page is settings-persona.js.

import { el } from "./util.js";
import { $ } from "./settings-kit.js";
import { addressTrouble, setupMissing } from "./address.js";
import { config, save, saveNow } from "./settings-config.js";
import { askFirst, dropdown, removeButton } from "./settings-controls.js";
import { showTab } from "./settings-nav.js";
import { initEffort, showEffort } from "./settings-effort.js";

const { invoke } = window.__TAURI__.core;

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

export async function initAi() {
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
  // What is wrong with the address is said once it is left, not at every key.
  $("ai-base").addEventListener("change", () => {
    showAddressTrouble();
    // Whether the key was saved for this address, once the backend has it: it goes by the new
    // one even when that couldn't be written to disk (state.rs, set_config).
    saveNow().catch(() => {}).then(readKeys);
  });
  $("ai-base").addEventListener("input", () => showAddressTrouble(false));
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
  initEffort([levelKit, blazeKit], (name) => {
    profile().reasoning = name;
    profile().reasoningModel = modelInUse();
    showReasoning();
    save();
  });
  initLevels();
  // The DeepSeek warning depends on the screen too.
  document.querySelector('[data-key="ai.screen"]').addEventListener("input", () => showReasoning());
  showAi();
  showWeb();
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
  showAddressTrouble();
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
  const missing = setupMissing(p, profile(), keys[p.id], Boolean(keyTrouble));
  $("provider-summary").replaceChildren(`${p.name} · ${profile().model || p.model || "还没选模型"}`);
  if (missing && missing !== "还没选模型") $("provider-summary").append(" · ", el("span", "bad", missing));
  // Before the chat is turned on, too: what it still needs to work.
  $("ai-setup").hidden = !missing;
  $("ai-setup-open").textContent = `${missing}，聊不起来，去填上 ›`;
  showWeb();
}

/** Under "API 地址": what is wrong with the one typed in, if anything. `look`: false to
 *  only take a note away once it is put right, while it is still being typed. */
function showAddressTrouble(look = true) {
  const said = addressTrouble($("ai-base").value);
  const note = $("ai-base-bad");
  if (!look && said) return;
  note.textContent = said;
  note.hidden = !said;
}

// ---- API keys: in the Windows Credential Manager, never in the config; the page only
// learns which there are (`ai_keys`), by their last few characters.

/** By provider id ("exa" for Exa's): { tail, moved }. `moved`: it was saved for another address
 *  than the one set now, or for none known, so it isn't sent until it is filled in again. */
let keys = {};
/** Why the Credential Manager couldn't be read, if it couldn't; `keys` is empty then. */
let keyTrouble = null;
const vaults = [];
let providerVault;
/** How many times `keys` was told anew. */
let keysTold = 0;

/** Reads the keys again; once more if a key was saved or removed meanwhile, which the answer
 *  may not have in it. */
async function readKeys() {
  const at = keysTold;
  const status = await invoke("ai_keys");
  if (at === keysTold) showKeys(status);
  else await readKeys();
}

function showKeys(status) {
  keysTold++;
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
    // An address still to be filled in comes first, and is said elsewhere.
    const moved = key?.moved && (provider().baseUrl || profile().baseUrl) ? "这个密钥不是给现在的 API 地址存的，不会发过去。先看看地址对不对，没问题就点「替换」把密钥重新填一次。" : "";
    warn.textContent = failed || trouble || moved;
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
    ? `这个月发出 ${many(u.sent)} Token，其中 ${share(u)} 命中缓存（便宜很多）；收到 ${many(u.back)}。` + (kinds.length ? `命中缓存按请求分：${kinds.join("，")}。` : "")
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
  const what = budget ? "最多想多少 Token" : "发给接口的值";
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
    remove.title = remove.ariaLabel = `去掉 ${level.name}`;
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
  $("ai-levels-bad").textContent = bad.length ? `${bad.map((l) => l.name).join("、")} 写的不是 Token 数，会原样当档位名发出去：写成 8k 或 8000 这样` : "";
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
