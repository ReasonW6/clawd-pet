// What a reply points at: the numbers the pages of a search have (ai/exa.rs), "[3]" or
// "[3][5]", as a label with the site's name on it that opens the page (chat.js, peek.js). Links
// the model writes out itself stay links. No page state in here.

const ESC = { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" };
const esc = (s) => s.replace(/[&<>"']/g, (c) => ESC[c]);

// One "[3]", "[3, 5]" or "【3】", and as many of them as there are in a row.
const NUMBERS = String.raw`\d{1,5}(?:\s*[,，、]\s*\d{1,5})*`;
const MARK = String.raw`(?:\[\^?${NUMBERS}\]|【${NUMBERS}】)`;
const RUN = String.raw`[ \t]*${MARK}(?:[ \t]*[,，、]?[ \t]*${MARK})*`;
/** What is in code, where a number in brackets is no mark. */
const CODE = String.raw`(\`\`\`[\s\S]*?(?:\`\`\`|$)|\`[^\`\n]+\`)`;

/** Where a page is, without the "www." nobody says. */
export function hostOf(url) {
  try {
    return new URL(url).hostname.replace(/^www\./, "");
  } catch {
    return url;
  }
}

/** Endings that are no part of a site's name: the country, and what comes before it there. */
const ENDINGS = new Set(["com", "net", "org", "gov", "edu", "co", "ac", "or", "ne", "go"]);

/** A site's name, short enough for a label: "zhihu" for zhuanlan.zhihu.com, "sina" for
 *  sports.sina.com.cn. */
export function siteOf(url) {
  const host = hostOf(url);
  const parts = host.split(".");
  if (parts.length < 2 || /^[\d.]+$/.test(host) || host.includes(":")) return host;
  parts.pop();
  if (parts.length > 1 && ENDINGS.has(parts.at(-1))) parts.pop();
  return parts.at(-1);
}

/** The label for `list`, pages as `{ n, url }`: the first one's site, and how many more. */
export function label(list) {
  const more = list.length > 1 ? `<small>+${list.length - 1}</small>` : "";
  const say = `来源：${list.map((s) => siteOf(s.url)).join("、")}`;
  return `<button type="button" class="cite" data-cites="${list.map((s) => s.n).join(" ")}" aria-label="${esc(say)}"><span>${esc(siteOf(list[0].url))}</span>${more}</button>`;
}

/** The pages `run` of marks names, each once; null unless `find` knows them all: then it may
 *  be something else in brackets, and stays as it is. */
function named(run, find) {
  const list = [...new Set(run.match(/\d+/g).map(Number))].map(find);
  return list.every(Boolean) ? list : null;
}

/** For markdown.js: what to turn into labels, and how. `find`: the page with a number;
 *  `at`: the one at an address, for a link with nothing but a number for its words. */
export const labels = (find, at) => ({
  run: new RegExp(RUN, "g"),
  draw(run) {
    const list = named(run, find);
    return list && label(list);
  },
  link: (url) => label([at(url)]),
});

/** `text` with its marks as links, for copying: the numbers mean nothing anywhere else. What
 *  is in code stays. */
export function withLinks(text, find) {
  return text.replace(new RegExp(`${CODE}|${RUN}(?![(（]http)`, "g"), (run, kept) => {
    const list = !kept && named(run, find);
    return list ? `（${list.map((s) => `[${siteOf(s.url)}](${s.url})`).join("、")}）` : run;
  });
}

/** Of a reply that points at no page and read none, how many of those it found count as used. */
const UNCITED = 5;

/** The pages a reply used, by number, for the next message to say what they are (ai/brief.rs),
 *  as the model only has what it found while it answers: those `text` points at, and those it
 *  read; with neither, the first ones its searches found. `steps`: how it got to the answer,
 *  each with the pages it `found`; `find`: the page with a number. */
export function pagesUsed(text, steps, find) {
  const used = new Set();
  for (const [run, kept] of text.matchAll(new RegExp(`${CODE}|${RUN}`, "g"))) {
    for (const s of (!kept && named(run, find)) || []) used.add(s.n);
  }
  const found = (how) => steps.filter((s) => s.how === how).flatMap((s) => s.found ?? []);
  for (const n of found("read")) used.add(n);
  return used.size ? [...used] : [...new Set(found("search"))].slice(0, UNCITED);
}

/** Which of the labels in `all` for the same pages as `at` it is: `-1` when it isn't there. */
export const spotIn = (all, at) => all.filter((c) => c.dataset.cites === at.dataset.cites).indexOf(at);

/** The `i`th of the labels in `all` for pages `cites`, if there is one. */
export const atSpot = (all, cites, i) => (i < 0 ? null : (all.filter((c) => c.dataset.cites === cites)[i] ?? null));
