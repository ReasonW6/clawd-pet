// What a model writes never comes out of ui/markdown.js as HTML of its own: everything is
// escaped first, only the tags markdown.js makes come out, links only as http(s) or mailto,
// and formulas go through KaTeX with \href and the like kept out. This is the one place
// that stands between a reply (which may echo a web page) and the page, which can call the
// backend. Run with `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const ui = (path) => readFileSync(new URL(`../ui/${path}`, import.meta.url), "utf8");

// markdown.js is a plain script that only needs a `window`, and a `document` to load KaTeX
// (vendor/katex) into the first time a formula turns up: here it is loaded straight away.
const window = {};
const document = {
  createElement: () => ({}),
  head: {
    append(script) {
      new Function("window", "self", "module", "exports", "define", ui(script.src))(window, window, undefined, undefined, undefined);
      script.onload();
    },
  },
};
new Function("window", "document", ui("markdown.js"))(window, document);
const draw = (src) => window.renderMarkdown(src, () => {});
draw("$x$");

/** The tags markdown.js makes, KaTeX's MathML among them. */
const TAGS = new Set("div p br span strong em del code pre ul ol li blockquote table thead tbody tr th td hr a button svg path rect math semantics mrow mo mi mn ms mtext mstyle mspace annotation mfrac msup msub msubsup msqrt mroot mover munder munderover mtable mtr mtd mpadded mphantom menclose".split(" "));

/** What would let a reply run something or load something: a tag markdown.js doesn't make,
 *  an event handler or a style on one it does, a link that isn't http(s) or mailto. */
function unsafe(html) {
  const found = [];
  for (const [tag, name, attrs] of html.matchAll(/<\/?([a-zA-Z][\w-]*)([^>]*)>/g)) {
    if (!TAGS.has(name.toLowerCase())) found.push(tag);
    if (/\son\w+\s*=|\sstyle\s*=|\ssrc\s*=|\saction\s*=|\sformaction\s*=/i.test(attrs)) found.push(tag);
    for (const [, href] of attrs.matchAll(/\shref\s*=\s*"([^"]*)"/gi)) if (!/^(https?:\/\/|mailto:)/i.test(href)) found.push(tag);
    if (/\shref\s*=\s*[^"\s]/i.test(attrs)) found.push(tag);
  }
  return found;
}

const ATTACKS = [
  "[x](javascript:alert(1))",
  // An address only has to start right: one that merely holds a web address or mail further on isn't one.
  "[x](javascript:alert(1)//https://a.b)",
  "[x](javascript:alert(1)//mailto:a@b.c)",
  "<javascript:alert(1)//https://a.b>",
  "[x](JAVASCRIPT:alert(1))",
  "[x](JaVaScRiPt:alert(1))",
  "[x](  javascript:alert(1))",
  "[x](java\tscript:alert(1))",
  "[x](javascript&colon;alert(1))",
  "[x](data:text/html,<script>alert(1)</script>)",
  "[x](vbscript:msgbox)",
  "[x](file:///C:/Windows)",
  "[x](//evil.example)",
  "<javascript:alert(1)>",
  "![x](javascript:alert(1))",
  "![x](https://evil.example/a.png)",
  '[x](https://a.b" onmouseover="alert(1))',
  "[x](https://a.b' onclick='alert(1))",
  '[x](https://a.b "\\"><script>alert(1)</script>")',
  '<https://a.b/"onmouseover="alert(1)>',
  'https://a.b/"><script>alert(1)</script>',
  "<script>alert(1)</script>",
  "<SCRIPT SRC=//evil.example/x.js></SCRIPT>",
  "<img src=x onerror=alert(1)>",
  "<svg onload=alert(1)>",
  '<iframe src="https://evil.example"></iframe>',
  "<style>*{display:none}</style>",
  '<a href="javascript:alert(1)">x</a>',
  '<form action="https://evil.example"><button>x</button></form>',
  "# <script>alert(1)</script>",
  "## [x](javascript:alert(1))",
  "| <script> | b |\n|---|---|\n| <img src=x onerror=1> | [x](javascript:1) |",
  "> <iframe src=x>\n> [x](javascript:1)",
  "- <svg onload=alert(1)>\n- [x](javascript:1)",
  "1. **<b onclick=x>**",
  "`<script>alert(1)</script>`",
  "```\"><script>alert(1)</script>\n<img src=x onerror=1>\n```",
  "[<img src=x onerror=1>](https://a.b)",
  "[a](https://x.y)[b](javascript:1)",
  "**[x](javascript:1)**",
  "~~<script>~~ _<img src=x onerror=1>_",
  "$<script>alert(1)</script>$",
  "$$<img src=x onerror=1>$$",
  "\\(<script>\\)",
  "\\[<script>\\]",
  "$\\href{javascript:alert(1)}{x}$",
  "$$\\url{javascript:alert(1)}$$",
  "$\\htmlClass{x}{y}$",
  "$\\htmlStyle{color:red}{y}$",
  "$\\includegraphics{https://evil.example/a.png}$",
  "\u0000[x](javascript:1)\u0000",
  "\u00000\u0000",
  "&lt;script&gt;alert(1)&lt;/script&gt;",
  "&#106;avascript:alert(1)",
  "[x](https://a.b)\n\n<details open ontoggle=alert(1)>",
];

test("nothing a reply says comes out as HTML of its own", () => {
  for (const src of ATTACKS) assert.deepEqual(unsafe(draw(src)), [], src);
});

test("a link to anything but a web page or a mail address stays words", () => {
  for (const src of ["[x](javascript:alert(1))", "[x](data:text/html,a)", "[x](//evil.example)", "[x](file:///C:/a)", "[x](#frag)", "![x](javascript:1)"]) {
    assert.doesNotMatch(draw(src), /<a\s/, src);
  }
  assert.match(draw("[x](https://a.b/c?d=1)"), /<a href="https:\/\/a\.b\/c\?d=1" title="https:\/\/a\.b\/c\?d=1">x<\/a>/);
  assert.match(draw("[x](mailto:a@b.c)"), /<a href="mailto:a@b\.c"/);
  // An image is a link to it, never loaded.
  assert.match(draw("![猫](https://a.b/cat.png)"), /^<p><a href="https:\/\/a\.b\/cat\.png" title="[^"]*">图片：猫<\/a><\/p>$/);
});

test("quotes in an address can't end its attribute", () => {
  const html = draw('<https://a.b/"onmouseover="x>');
  assert.match(html, /href="https:\/\/a\.b\/&quot;onmouseover=&quot;x"/);
  assert.doesNotMatch(draw("[x](https://a.b' onclick='x)"), /'\s*onclick/);
});

test("what looks like HTML is shown as written", () => {
  assert.equal(draw("<b>x</b>"), "<p>&lt;b&gt;x&lt;/b&gt;</p>");
  assert.equal(draw("&lt;b&gt; &amp;"), "<p>&amp;lt;b&amp;gt; &amp;amp;</p>");
  assert.match(draw("# <i>x</i>"), /&lt;i&gt;x&lt;\/i&gt;/);
  assert.match(draw("| <i> |\n|---|\n| x |"), /<th>&lt;i&gt;<\/th>/);
});

test("a formula is MathML, with no links or styles of the model's", () => {
  const html = draw("$\\href{javascript:alert(1)}{x}$");
  assert.match(html, /<math /);
  assert.doesNotMatch(html, /href=|<a\s/);
  assert.doesNotMatch(draw("$\\htmlStyle{color:red}{y}$"), /style=/);
  // Markers markdown.js keeps its own HTML behind can't be smuggled in to stand for it.
  assert.doesNotMatch(draw("$\u00000\u0000$ [x](https://a.b)"), /\u0000/);
});
