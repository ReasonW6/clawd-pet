// What the permission bubble (pet.js) says about a request Claude Code sends it, and the
// answer it gives back: a tool's call to allow or deny, or AskUserQuestion's questions to
// answer. No page state in here.

/** The line the permission bubble shows for a call's arguments. server.rs (`SHOWN_ARGS`,
 *  `CONTENT_ARGS`) sends only the one picked here, or the rest cut short. */
export function summarize(input = {}) {
  if (input.command) return String(input.command);
  if (input.file_path) return String(input.file_path);
  if (input.notebook_path) return String(input.notebook_path);
  if (input.url) return String(input.url);
  if (input.query) return String(input.query);
  if (input.pattern) return String(input.pattern);
  // Anything else (MCP tools mostly): one "key: value" line per argument.
  const text = Object.entries(input)
    .map(([k, v]) => `${k}: ${typeof v === "string" ? v : JSON.stringify(v)}`)
    .join("\n");
  return text.length > 400 ? text.slice(0, 400) + "…" : text;
}

/** "mcp__github__create_pull_request" reads as "github · create_pull_request", without the
 *  prefixes claude.ai's and plugins' servers get; a server named by an id (a claude.ai
 *  connector's) leaves just the tool. The full name stays in the tooltip. */
export function toolName(name = "") {
  const m = /^mcp__(.+?)__(.+)$/.exec(name);
  if (!m) return name;
  if (/^[0-9a-f]{8}-[0-9a-f]{4}-/i.test(m[1])) return m[2];
  return `${serverName(m[1])} · ${m[2]}`;
}

/** A plugin's server is "plugin_<plugin>_<server>". Plugin names are kebab-case, as Claude
 *  Code asks, so the plugin's ends at the first "_"; one with a "_" in it is allowed (with
 *  a warning), and leaves the rest of it in front of the server's, unless the server is
 *  named as the plugin is ("plugin_my_tool_my_tool"). */
function serverName(server) {
  server = server.replace(/^claude_ai_/, "");
  const plugin = /^plugin_(.+)$/.exec(server);
  if (!plugin) return server;
  const twice = /^(.+)_\1$/.exec(plugin[1]);
  return twice ? twice[1] : plugin[1].replace(/^[^_]+_/, "");
}

/** What "always allow" would do, as its button's tooltip says it. */
export function suggestionText(sug) {
  if (sug.type === "addRules") {
    const r = (sug.rules || []).map((x) => (x.ruleContent ? `${x.toolName}(${x.ruleContent})` : x.toolName));
    return `以后自动允许：${r.join(", ")}`;
  }
  if (sug.type === "setMode") return `切换权限模式为 ${sug.mode}`;
  if (sug.type === "addDirectories") return `添加目录：${(sug.directories || []).join(", ")}`;
  return sug.type;
}

/** What goes back to Claude Code for a call allowed ("allow", "always" with `suggestion`)
 *  or denied ("deny"); nothing for one passed back to it ("pass"), which it asks about
 *  itself then. */
export function decisionBody(kind, suggestion) {
  if (kind === "pass") return "";
  const decision =
    kind === "deny"
      ? { behavior: "deny", message: "The user denied this from the Clawd desktop pet." }
      : { behavior: "allow", ...(kind === "always" && suggestion ? { updatedPermissions: [suggestion] } : {}) };
  return JSON.stringify({ hookSpecificOutput: { hookEventName: "PermissionRequest", decision } });
}

// AskUserQuestion, answered in the bubble: one page per question. A choice question has
// its options plus a box to write one's own answer; with `kind` "text" or "number" there
// is only the box. The public AskUserQuestion docs have only question / header / options /
// multiSelect: `kind`, `title`, `unit`, `placeholder`, `min` / `max` / `step` and
// `defaultValue` are read in case a newer Claude Code sends such forms, and haven't been
// checked against one.

const ASK_KINDS = [undefined, "choice", "text", "number"];

/** A question answered by writing (or typing a number), with no options to pick. */
export const isTyped = (q) => q.kind === "text" || q.kind === "number";

/** Whether the bubble can show questions `qs` (a call's `questions`): there are some, and
 *  each is one of the kinds it knows, with its options unless it is typed. */
export function askable(qs) {
  const fits = (q) => q && typeof q.question === "string" && ASK_KINDS.includes(q.kind) && (Array.isArray(q.options) || isTyped(q));
  return Array.isArray(qs) && qs.length > 0 && qs.every(fits);
}

/** What has been answered of questions `qs` before any of it is: the options picked, the
 *  text written, whether one's own answer counts for a choice question. Only a default the
 *  question gives is filled in: the smallest number allowed would count as answered without
 *  the user having looked. */
export function blankAnswers(qs) {
  return {
    picks: qs.map(() => new Set()), // indexes of the options picked
    text: qs.map((q) => (q.kind === "number" ? String(q.defaultValue ?? "") : "")),
    own: qs.map(() => false),
  };
}

/** The answer to question `i` as Claude Code takes it (a label, the text written, or
 *  for multi-select the labels joined with commas, which every version reads), or null
 *  while there is none. `a`: what has been answered (blankAnswers). */
export function askAnswer(q, a, i) {
  const text = a.text[i].trim();
  if (q.kind === "number") {
    const n = Number(text);
    return text && Number.isFinite(n) && !(n < q.min) && !(n > q.max) ? text : null;
  }
  if (q.kind === "text") return text || null;
  const picked = q.options.filter((_, j) => a.picks[i].has(j)).map((o) => String(o.label));
  if (a.own[i] && text) picked.push(text);
  if (!picked.length) return null;
  return q.multiSelect ? picked.join(", ") : picked[0];
}

/** The answers to questions `qs`, keyed by each question's text, as `{ answers }`; or the
 *  first one still without one, as `{ missing }`. */
export function askAnswers(qs, a) {
  const answers = {};
  for (let i = 0; i < qs.length; i++) {
    const answer = askAnswer(qs[i], a, i);
    if (answer === null) return { missing: i };
    answers[qs[i].question] = answer;
  }
  return { answers };
}

/** What goes back to Claude Code with the answers: the call's input as it was asked, with
 *  `answers` added. */
export function answersBody(input, answers) {
  const decision = { behavior: "allow", updatedInput: { ...input, answers } };
  return JSON.stringify({ hookSpecificOutput: { hookEventName: "PermissionRequest", decision } });
}
