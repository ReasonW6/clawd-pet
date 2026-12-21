// The settings page's character tab (settings.html `tab-character`), what isn't a plain field
// there (settings-fields.js): the birthday, a month and a day, and the times the pet sleeps.

import { el } from "./util.js";
import { $ } from "./settings-kit.js";
import { windowName, overlapText } from "./sleep.js";
import { config, save } from "./settings-config.js";
import { removeButton } from "./settings-controls.js";
import { afterNeeds, afterChat } from "./settings-fields.js";

// A birthday the chat changed shows; what is said of the times, only while they are in use, follows
// the switches.
afterChat(() => showBirthday());
afterNeeds(() => showOverlap());

/** The days a month can have; February's 29th for those born on it. */
const MONTH_DAYS = [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

export function bindBirthday() {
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

export function showBirthday() {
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

// ---------------------------------------------------------------- sleep windows

/** Two windows that overlap, or one that is never on (overlapText), said while the times are in
 *  use. */
export function showOverlap() {
  const said = overlapText(config.sleepEnabled ? config.sleepWindows : []);
  $("sleep-overlap").textContent = said;
  $("sleep-overlap").hidden = !said;
}

export function renderSleepWindows() {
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
      input.ariaLabel = `第 ${i + 1} 段${field === "start" ? "开始" : "结束"}时间`;
      input.onchange = () => {
        // Emptied, it shows again what is kept.
        if (!input.value) return void (input.value = w[field]);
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
      }, `第 ${i + 1} 段`),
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
