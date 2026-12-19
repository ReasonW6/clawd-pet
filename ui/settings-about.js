// The settings page's about tab (settings.html `tab-about`): the version and its updates as
// update.rs tells them, the release notes of one ready to install, and the links to the code, the
// issues and the log.

import { $ } from "./settings-kit.js";
import { timeOn } from "./days.js";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const REPO = "https://github.com/ReasonW6/clawd-pet";
/** The update status as update.rs last told it. */
let update;

export async function initAbout() {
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

function showUpdate(s) {
  update = s;
  $("about-version").textContent = `版本 ${s.current}`;
  const button = $("update-button");
  const checked = s.checked ? `上次检查：${timeOn(s.checked)}` : "";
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
