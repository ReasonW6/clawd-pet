// Markdown in the chat's replies (chat.js), for what a model puts in a short reply
// rather than all of CommonMark: paragraphs, headings, lists, quotes, code, tables,
// links, bold / italic / struck text and formulas. Everything is escaped first and only
// the tags made here come out, since a reply may echo what a web page said; links go
// out only as http(s) or mailto, and images only as links, never loaded. **Bold**
// also closes next to Chinese punctuation, where CommonMark would leave the stars.
//
// Formulas ($…$, $$…$$, \(…\), \[…\]) go through KaTeX (vendor/katex), loaded the
// first time one turns up, as MathML: the WebView draws that with the system's math
// font, so no stylesheet or fonts come with it.
//
// Marks that point at pages ("[3]") become labels that open them, where the caller knows
// the pages (cites.js `labels`).
//
// A plain script like the others: it defines window.renderMarkdown.

(function () {
  const ESC = { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" };
  /** A code block's copy button: two sheets, and a tick once copied (style.css). */
  const COPY =
    '<svg class="i-copy" viewBox="0 0 16 16" aria-hidden="true"><rect x="5.5" y="5.5" width="8" height="8" rx="2"/><path d="M10.5 3.2A1.7 1.7 0 0 0 8.8 1.5H4.2a1.7 1.7 0 0 0-1.7 1.7v4.6a1.7 1.7 0 0 0 1.7 1.7"/></svg><svg class="i-ok" viewBox="0 0 16 16" aria-hidden="true"><path d="M3 8.5 6.5 12 13 4.5"/></svg>';
  /** Its button for whether long lines wrap: a line turning back under itself. */
  const WRAP = '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M2 3.5h12M2 8h9.5a2.3 2.3 0 0 1 0 4.6H8.5M2 12.6h3"/><path d="M10.3 10.8 8.5 12.6l1.8 1.8"/></svg>';
  const esc = (s) => s.replace(/[&<>"']/g, (c) => ESC[c]);

  /** Languages by what a fence calls them, where that isn't what they are called. */
  const LANGS = {
    js: "JavaScript", javascript: "JavaScript", mjs: "JavaScript", cjs: "JavaScript", node: "JavaScript", jsx: "JSX",
    ts: "TypeScript", typescript: "TypeScript", tsx: "TSX",
    py: "Python", python: "Python", python3: "Python", ipynb: "Python",
    rs: "Rust", rust: "Rust", go: "Go", golang: "Go", java: "Java", kt: "Kotlin", kotlin: "Kotlin", swift: "Swift", scala: "Scala", dart: "Dart",
    c: "C", h: "C", cpp: "C++", "c++": "C++", cc: "C++", hpp: "C++", cs: "C#", csharp: "C#", "c#": "C#", fs: "F#", fsharp: "F#", objc: "Objective-C",
    rb: "Ruby", ruby: "Ruby", php: "PHP", pl: "Perl", perl: "Perl", lua: "Lua", r: "R", jl: "Julia", julia: "Julia", hs: "Haskell", haskell: "Haskell", ex: "Elixir", elixir: "Elixir",
    sh: "Shell", shell: "Shell", bash: "Bash", zsh: "Zsh", console: "终端", terminal: "终端", ps1: "PowerShell", powershell: "PowerShell", pwsh: "PowerShell", bat: "批处理", cmd: "批处理", batch: "批处理",
    html: "HTML", htm: "HTML", xml: "XML", svg: "SVG", vue: "Vue", svelte: "Svelte", css: "CSS", scss: "SCSS", sass: "Sass", less: "Less",
    json: "JSON", json5: "JSON5", jsonc: "JSON", yaml: "YAML", yml: "YAML", toml: "TOML", ini: "INI", env: "ENV", csv: "CSV",
    sql: "SQL", graphql: "GraphQL", md: "Markdown", markdown: "Markdown", tex: "LaTeX", latex: "LaTeX", diff: "Diff", patch: "Diff", regex: "正则",
    dockerfile: "Dockerfile", docker: "Dockerfile", makefile: "Makefile", make: "Makefile", cmake: "CMake", nginx: "Nginx", mermaid: "Mermaid",
    text: "文本", txt: "文本", plain: "文本", plaintext: "文本",
  };

  /** What a code block says its language is, from its fence's info string. */
  function langOf(info) {
    const name = /^[^\s{]*/.exec(info.trim().replace(/^\{\s*\.?/, ""))[0].replace(/[},:].*$/, "");
    return (Object.hasOwn(LANGS, name.toLowerCase()) ? LANGS[name.toLowerCase()] : name.slice(0, 24)) || "代码";
  }

  // ---- formulas

  let katex = null;
  let katexState = "none"; // "loading", "ready" or "failed"
  /** Called once KaTeX is in, to draw again what showed formulas as source meanwhile. */
  const waiting = new Set();
  const drawn = new Map(); // (display ? "d" : "i") + source -> html

  function loadKatex() {
    if (katexState !== "none") return;
    katexState = "loading";
    const script = document.createElement("script");
    script.src = "vendor/katex/katex.min.js";
    script.onload = () => {
      katex = window.katex;
      katexState = katex ? "ready" : "failed";
      for (const f of waiting) f();
      waiting.clear();
    };
    script.onerror = () => {
      katexState = "failed";
      waiting.clear();
    };
    document.head.append(script);
  }

  function math(tex, display, onReady) {
    const source = () => `<code class="tex">${esc(display ? `$$${tex}$$` : `$${tex}$`)}</code>`;
    if (katexState !== "ready") {
      if (katexState !== "failed") {
        if (onReady) waiting.add(onReady);
        loadKatex();
      }
      return source();
    }
    const key = (display ? "d" : "i") + tex;
    let html = drawn.get(key);
    if (html === undefined) {
      try {
        // trust: false (the default) keeps \href, \url and the like out.
        html = katex.renderToString(tex.trim(), { displayMode: display, output: "mathml", throwOnError: false, strict: "ignore", maxSize: 10, maxExpand: 200 });
      } catch {
        html = source();
      }
      if (drawn.size > 300) drawn.clear();
      drawn.set(key, html);
    }
    return html;
  }

  // ---- inline

  const SAFE_URL = /^(https?:\/\/|mailto:)/i;
  /** What usually ends a sentence rather than a bare link. */
  const URL_TAIL = new Set(".,;:!?'\"。，、；：！？）」』】》*_");
  /** Text that reads as a formula, not as \(…\) or \[…\] in a regex or a path: with
   *  a formula's marks, or short letters, digits and brackets without a word in them
   *  ("\(n\)", "\(O(n)\)", but not "\(foo\)"). */
  const TEXY = /[\\^_{}=+<>\s]/;
  const SHORT_TEX = /^(?!.*[A-Za-z]{3})[\p{L}\p{N}(),.']{1,12}$/u;
  const texy = (tex) => TEXY.test(tex) || SHORT_TEX.test(tex);
  const PLACEHOLDER = /\u0000/;
  /** A line longer than this shows as plain text: some of the marks' patterns take
   *  the square of a line's length when left open, and a reply is drawn every frame. */
  const MAX_LINE = 4000;

  /** A bare link without what follows it: the end of the sentence, the bold or italic
   *  marks round it, or a ")" it doesn't open. */
  function bareUrl(url) {
    let end = url.length;
    let open = 0;
    for (const c of url) open += c === "(" ? 1 : c === ")" ? -1 : 0;
    for (;;) {
      const c = url[end - 1];
      if (c === ")" && open < 0) open++;
      else if (!URL_TAIL.has(c)) break;
      end--;
    }
    return url.slice(0, end);
  }

  /**
   * One line of text, with its marks turned into tags. `to`: what renderMarkdown was given
   * for it. `kept` is shared with the call this one is for a link's text in, whose
   * placeholders that text may carry; `inLink` keeps bare links out of a link's text.
   */
  function inline(text, to, kept = [], inLink = false) {
    // Bits already turned into HTML wait behind a marker that escaping leaves alone
    // (renderMarkdown takes any such marker out of the source first).
    const keep = (html) => `\u0000${kept.push(html) - 1}\u0000`;
    if (text.length > MAX_LINE) return esc(text);
    // A formula with code in it, or a link with a marker in its address, stays text.
    const formula = (display, test) => (m, tex) => (PLACEHOLDER.test(tex) || (test && !texy(tex)) ? m : keep(math(tex, display, to.onReady)));
    let s = text;
    // A "`" that is a face's eye, not code: after a mark that isn't Latin or Chinese,
    // before the closing bracket, and with no code open before it on the line, as in
    // "(´・ω・`)" but not "（`ログ`）".
    let ticks = 0;
    let seen = 0;
    s = s.replace(/(?<=[^\x00-\x7f\u3400-\u9fff]|-)`(?=\*?[)）])/g, (eye, at, all) => {
      ticks += all.slice(seen, at).split("`").length - 1;
      seen = at + 1;
      if (ticks % 2) {
        ticks++; // it closes that code
        return eye;
      }
      return keep("`");
    });
    s = s.replace(/(`+)([\s\S]+?)\1(?!`)/g, (_, __, code) => keep(`<code>${esc(code)}</code>`));
    s = s.replace(/\\\$/g, () => keep("$"));
    s = s.replace(/\$\$([\s\S]+?)\$\$/g, formula(true));
    s = s.replace(/\\\(([\s\S]+?)\\\)/g, formula(false, true));
    s = s.replace(/\\\[([\s\S]+?)\\\]/g, formula(true, true));
    // $…$ that doesn't start or end in a space, nor runs into a Latin letter or digit on
    // either side: "$5 and $10" stays money, and "$PATH:$HOME" a path; Chinese text
    // right next to a formula is usual.
    s = s.replace(/(?<![A-Za-z0-9])\$([^\s$](?:[^$\n]*?[^\s$\\])?)\$(?![A-Za-z0-9])/g, formula(false));
    // Backslash escapes. Not "(" and ")", which only escape as formula delimiters:
    // "\(^o^)/" is a face. Marks that only mean something at the start of a line only
    // escape there, so a path keeps its "\.".
    s = s.replace(/^(\s*\d*)\\([#+\-.>!])/, (_, lead, c) => lead + keep(esc(c)));
    s = s.replace(/\\([\\`*_{}[\]~|]|!(?=\[))/g, (_, c) => keep(esc(c)));
    const url = String.raw`((?:[^\s()\u0000]|\([^\s()\u0000]*\))+)(?:\s+"[^"\n]*")?\)`;
    s = s.replace(new RegExp(String.raw`!\[([^\[\]\n]{0,300})\]\(` + url, "g"), (_, alt, href) => keep(link(href, `图片：${alt ? inline(alt, to, kept, true) : "（没写名字）"}`)));
    s = s.replace(new RegExp(String.raw`\[([^\[\]\n]{1,300})\]\(` + url, "g"), (_, label, href) =>
      // A number for a link's words says nothing: the site's name does.
      keep(to.cites && /^\d{1,5}$/.test(label) && /^https?:/i.test(href) ? to.cites.link(href) : link(href, inline(label, to, kept, true))),
    );
    if (!inLink) {
      s = s.replace(/<((?:https?:\/\/|mailto:)[^\s<>\u0000]+)>/gi, (_, href) => keep(link(href, esc(href))));
      // Chinese text and full-width punctuation right after a link aren't part of it.
      s = s.replace(/https?:\/\/[^\s<>"'\u0000\u3000-\u303f\u3400-\u4dbf\u4e00-\u9fff\uff00-\uffef]+/gi, (found) => {
        let bare = bareUrl(found);
        // Pages pointed at right after it ("…/a[1]") are labels, not part of it.
        const marks = to.cites && /(?:\[\^?\d{1,5}(?:\s*[,，、]\s*\d{1,5})*\])+$/.exec(bare);
        if (marks && marks.index > 0 && to.cites.draw(marks[0])) bare = bareUrl(bare.slice(0, marks.index));
        return keep(link(bare, esc(bare))) + found.slice(bare.length);
      });
    }
    // After the bare links: "?a[1]=2" in one is part of it.
    if (to.cites && !inLink) {
      s = s.replace(to.cites.run, (run) => {
        const html = to.cites.draw(run);
        return html ? keep(html) : run;
      });
    }
    s = esc(s);
    // Letters and digits of any script count as part of a word round underscores.
    s = s.replace(/\*\*(?=\S)([\s\S]*?\S)\*\*/g, "<strong>$1</strong>");
    s = s.replace(/(^|[^\p{L}\p{N}_])__(?=\S)([\s\S]*?\S)__(?![\p{L}\p{N}_])/gu, "$1<strong>$2</strong>");
    // Not where "~~" draws a word out: after Chinese or full-width text, closing at the
    // end of the line or before a space or punctuation ("嗯嗯~~知道啦~~", but "原价~~199~~现在99").
    s = s.replace(/~~(?=\S)([\s\S]*?\S)~~/g, (m, body, at, all) => {
      const before = all[at - 1] || "";
      const after = all[at + m.length] || "";
      const drawn = /[\u3000-\u9fff\uff00-\uffef]/.test(before) && (!after || /[\s\p{P}]/u.test(after));
      return drawn ? m : `<del>${body}</del>`;
    });
    // Faces: a "*" right inside brackets isn't emphasis ("(*^▽^*)"), and "_" only
    // emphasises text that starts and ends with a letter or digit ("_(:з」∠)_", "^_^").
    // Nor is one round a face with no letter or digit in it ("*_*", "*^_^*").
    s = s.replace(/(^|[^\w*(（])\*([^\s*)）](?:[^*\n]*?[^\s*(（])?)\*(?![\w*)）])/g, (m, lead, body) =>
      /[\p{L}\p{N}\u0000]/u.test(body.replace(/&\w+;/g, "")) ? `${lead}<em>${body}</em>` : m,
    );
    s = s.replace(/(^|[^\p{L}\p{N}_])_([\p{L}\p{N}\u0000](?:[^_\n]*?[\p{L}\p{N}\u0000])?)_(?![\p{L}\p{N}_])/gu, "$1<em>$2</em>");
    return s.replace(/\u0000(\d+)\u0000/g, (_, i) => kept[i]);
  }

  function link(url, label) {
    if (!SAFE_URL.test(url)) return label;
    return `<a href="${esc(url)}" title="${esc(url)}">${label}</a>`;
  }

  // ---- blocks

  // A "`" fence's info string has no "`" in it: "```npm i```" is code within a line.
  const FENCE = /^ {0,3}(`{3,}(?=[^`]*$)|~{3,})/;
  const HEADING = /^ {0,3}(#{1,6})\s+(.*)$/;
  const RULE = /^ {0,3}([-*_])(?:\s*\1){2,}\s*$/;
  // ">" then a space, another ">" or nothing: ">_<" starts a line, not a quote.
  const QUOTE = /^ {0,3}>(?=\s|>|$)\s?(.*)$/;
  const ITEM = /^(\s*)([-*+]|\d{1,9}[.)])(\s+)(.*)$/;
  const MATH_OPEN = /^\s*(\$\$|\\\[)(.*)$/;
  const TABLE_RULE = /^\|?\s*:?-+:?\s*(?:\|\s*:?-+:?\s*)*\|?$/;
  /** Quotes and lists inside each other this deep are shown as plain text. */
  const MAX_DEPTH = 12;

  /** A row's cells; "\|" is a "|" inside one, also inside code (cells() drops the backslash). */
  const cellsOf = (l) => l.trim().replace(/^\|/, "").replace(/(?<!\\)\|$/, "").split(/(?<!\\)\|/);
  /** A table's header: its next line is a rule with as many columns. */
  const isTable = (line, next) => line.includes("|") && TABLE_RULE.test(next.trim()) && cellsOf(line).length === cellsOf(next).length;
  const width = (s) => s.replace(/\t/g, "    ").length;
  /** `line` without up to `n` columns of its indent. */
  function dedent(line, n) {
    let i = 0;
    for (let col = 0; i < line.length && col < n && /[ \t]/.test(line[i]); i++) col += line[i] === "\t" ? 4 : 1;
    return line.slice(i);
  }

  function blocks(lines, to, depth = 0) {
    let out = "";
    let para = [];
    const flush = () => {
      if (para.length) out += `<p>${para.map((l) => inline(l, to)).join("<br>")}</p>`;
      para = [];
    };
    for (let i = 0; i < lines.length; i++) {
      const line = lines[i];
      let m;
      if (!line.trim()) {
        flush();
      } else if ((m = FENCE.exec(line))) {
        // Runs to its closing fence, or to the end while the reply is still coming.
        flush();
        const close = new RegExp(`^ {0,3}\\${m[1][0]}{${m[1].length},}\\s*$`);
        const code = [];
        // While the fence itself is still being written, half a name is none.
        const lang = langOf(i < lines.length - 1 ? line.slice(m[0].length) : "");
        for (i++; i < lines.length && !close.test(lines[i]); i++) code.push(lines[i]);
        // Over it, its language, and buttons for whether long lines wrap and to copy it (chat.js).
        const bar = `<div class="code-bar"><span>${esc(lang)}</span><button class="code-wrap" type="button" title="自动换行" aria-pressed="${to.wrap !== false}">${WRAP}</button><button class="code-copy" type="button" title="复制代码">${COPY}</button></div>`;
        out += `<div class="code">${bar}<pre><code>${esc(code.join("\n"))}</code></pre></div>`;
      } else if ((m = MATH_OPEN.exec(line)) && (m = displayMath(lines, i, m))) {
        flush();
        out += `<div class="math">${math(m.tex, true, to.onReady)}</div>`;
        i = m.end;
      } else if ((m = HEADING.exec(line))) {
        flush();
        out += `<div class="h h${m[1].length}">${inline(headingText(m[2]), to)}</div>`;
      } else if (RULE.test(line)) {
        flush();
        out += "<hr>";
      } else if (depth < MAX_DEPTH && QUOTE.test(line)) {
        flush();
        const quoted = [];
        for (; i < lines.length && (m = QUOTE.exec(lines[i])); i++) quoted.push(m[1]);
        i--;
        out += `<blockquote>${blocks(quoted, to, depth + 1)}</blockquote>`;
      } else if (depth < MAX_DEPTH && ITEM.test(line)) {
        flush();
        i = items(lines, i, (html) => (out += html), to, depth);
      } else if (isTable(line, lines[i + 1] || "")) {
        flush();
        const cells = (l) => cellsOf(l).map((c) => inline(c.trim().replace(/\\\|/g, "|"), to));
        let t = `<div class="table"><table><thead><tr>${cells(line).map((c) => `<th>${c}</th>`).join("")}</tr></thead><tbody>`;
        for (i += 2; i < lines.length && lines[i].includes("|"); i++) t += `<tr>${cells(lines[i]).map((c) => `<td>${c}</td>`).join("")}</tr>`;
        i--;
        out += `${t}</tbody></table></div>`;
      } else {
        para.push(line);
      }
    }
    flush();
    return out;
  }

  /** A heading's text without the "#"s that may close it. By hand: a regex for the
   *  closing marks tries a long run of spaces or "#"s again from each of its starts. */
  function headingText(t) {
    t = t.trimEnd();
    let end = t.length;
    while (end > 0 && t[end - 1] === "#") end--;
    if (end === t.length || (end > 0 && !/\s/.test(t[end - 1]))) return t;
    return t.slice(0, end).trimEnd();
  }

  /** A formula on lines of its own from `lines[i]` on, or null (also while it isn't closed yet). */
  function displayMath(lines, i, open) {
    const close = open[1] === "$$" ? "$$" : "\\]";
    let rest = open[2];
    const body = [];
    for (let j = i; j < lines.length; j++) {
      if (j > i) rest = lines[j];
      const at = rest.indexOf(close);
      if (at < 0) {
        body.push(rest);
        continue;
      }
      // Text after it on the same line: a formula inside a paragraph, for inline() to take.
      if (rest.slice(at + close.length).trim()) return null;
      body.push(rest.slice(0, at));
      return { tex: body.join("\n"), end: j };
    }
    return null;
  }

  /**
   * The list starting at `lines[i]`; returns the index of its last line. An item takes
   * the indented lines under it, without the indent its text has, and draws them as
   * blocks of their own: code, formulas, tables and quotes inside an item stay what
   * they are. A fence inside an item runs to its close whatever is in it.
   */
  function items(lines, i, emit, to, depth) {
    const found = [];
    let m;
    for (; i < lines.length; i++) {
      const l = lines[i];
      let body = null;
      if ((m = ITEM.exec(l))) {
        const indent = width(m[1]);
        found.push({ indent, marker: m[2], col: indent + m[2].length + width(m[3]), lines: [m[4]] });
        body = m[4];
      } else if (l.trim() && /^\s/.test(l)) {
        body = dedent(l, found.at(-1).col);
        found.at(-1).lines.push(body);
      }
      if (body !== null) {
        // A fence, on the marker's line too, runs to its close whatever is in it.
        const it = found.at(-1);
        const fence = FENCE.exec(body);
        if (fence) {
          const close = new RegExp(`^ {0,3}\\${fence[1][0]}{${fence[1].length},}\\s*$`);
          for (i++; i < lines.length; i++) {
            const inner = dedent(lines[i], it.col);
            it.lines.push(inner);
            if (close.test(inner)) break;
          }
        }
      } else if (!l.trim()) {
        const next = lines[i + 1] || "";
        if (ITEM.test(next)) continue; // a gap between items
        if (next.trim() && /^\s/.test(next)) found.at(-1).lines.push(""); // a gap inside one
        else break;
      } else {
        break;
      }
    }
    emit(list(found, to, depth));
    return i - 1;
  }

  /** List items, nested by how far each is indented compared with the one before. */
  function list(items, to, depth) {
    let html = "";
    const open = []; // { indent, tag }
    for (const it of items) {
      const tag = /\d/.test(it.marker) ? "ol" : "ul";
      while (open.length && it.indent < open.at(-1).indent) html += `</li></${open.pop().tag}>`;
      // A bulleted item at the same indent as a numbered one, or the other way round,
      // starts a list of its own, as in CommonMark.
      if (open.length && it.indent === open.at(-1).indent && open.at(-1).tag !== tag) html += `</li></${open.pop().tag}>`;
      if (!open.length || it.indent > open.at(-1).indent) {
        const n = parseInt(it.marker, 10);
        html += `<${tag}${tag === "ol" && n !== 1 ? ` start="${n}"` : ""}>`;
        open.push({ indent: it.indent, tag });
      } else {
        html += "</li>";
      }
      // Text right after the marker reads on from it rather than as a paragraph.
      html += `<li>${blocks(it.lines, to, depth + 1).replace(/^<p>([\s\S]*?)<\/p>/, "$1")}`;
    }
    while (open.length) html += `</li></${open.pop().tag}>`;
    return html;
  }

  /** `onReady`: called once if formulas showed as source while KaTeX loads, to draw again.
   *  `cites`: the marks that point at pages, and their labels (cites.js `labels`).
   *  A NUL in the source would pass for inline()'s marker, so none is let in. */
  // `wrap`: whether code blocks' long lines wrap, which their button shows (chat.js draws it
  // as it is set, so that a reply typing out isn't drawn again for the button).
  window.renderMarkdown = (src, onReady, cites = null, wrap = true) =>
    blocks(src.replace(/\u0000/g, "\uFFFD").replace(/\r\n?/g, "\n").split("\n"), { onReady, cites, wrap });
})();
