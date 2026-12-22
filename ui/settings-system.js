// The settings page's switches that change things outside the pet's config, each asking the
// backend and showing what it says: autostart, Claude Code's hooks and status line relay, the
// global git config. And the lists the user adds to: folders watched, programs the pet doesn't
// make way for in full screen.

import { el } from "./util.js";
import { $ } from "./settings-kit.js";
import { config, save } from "./settings-config.js";
import { askFirst, removeButton, showError } from "./settings-controls.js";
import { showNeeds } from "./settings-fields.js";

const { invoke } = window.__TAURI__.core;

// ---------------------------------------------------------------- folder lists

export function pathList(boxId, addId, list) {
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
        }, ` ${path}`),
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

export function initFullscreenExclude() {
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
    toggle.ariaExpanded = String(open);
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
        }, ` ${name}`),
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

export async function initGitWatch() {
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

export async function initStatusline() {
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

/** `state` as hooks.rs has it: "missing", "outdated" (some of them gone, or an older version's:
 *  they work only in part until put in again) or "installed". */
export function showHooks(state) {
  const installed = state !== "missing";
  const outdated = state === "outdated";
  $("hook-status").textContent = outdated ? "需要更新" : installed ? "已安装" : "未安装";
  $("hook-status").classList.toggle("on", state === "installed");
  $("hook-status").classList.toggle("bad", outdated);
  $("hook-outdated").hidden = $("hook-update").hidden = !outdated;
  $("hook-toggle").textContent = installed ? "卸载" : "安装联动";
  $("hook-toggle").classList.toggle("primary", !installed);
  const change = async (install, trouble) => {
    showError("hook-error");
    try {
      showHooks(await invoke("hooks_set", { install }));
    } catch (e) {
      showError("hook-error", trouble, e);
    }
  };
  $("hook-update").onclick = () => change(true, "没能更新联动");
  $("hook-toggle").onclick = async () => {
    const sure =
      !installed ||
      (await askFirst({
        title: "卸载 Claude Code 联动？",
        text: "会从 ~/.claude/settings.json 里拿掉桌宠的 hook（先备份）。之后它看不到 Claude 在忙什么，也不再弹权限气泡；回顾里不再有新的记录。",
        ok: "卸载",
      }));
    if (sure) change(!installed, installed ? "没能卸载联动" : "没能装上联动");
  };
}

// ---------------------------------------------------------------- autostart

export async function initAutostart() {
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
