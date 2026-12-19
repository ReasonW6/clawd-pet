// Code blocks as the chat draws them (ui/markdown.js, a plain script that only needs a
// `window`). Run with `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const window = {};
new Function("window", "document", readFileSync(new URL("../ui/markdown.js", import.meta.url), "utf8"))(window, {});
const draw = (src) => window.renderMarkdown(src, () => {});
const langOf = (src) => /<div class="code-bar"><span>(.*?)<\/span>/.exec(draw(src))?.[1];

test("a code block says its language, as it is called", () => {
  assert.equal(langOf("```js\nlet a\n```"), "JavaScript");
  assert.equal(langOf("```C++\nint a;\n```"), "C++");
  assert.equal(langOf('``` python title="a.py"\nx\n```'), "Python");
  assert.equal(langOf("~~~{.rust}\nx\n~~~"), "Rust");
  // One it doesn't know, as it is written; none, just that it is code.
  assert.equal(langOf("```zig\nx\n```"), "zig");
  assert.equal(langOf("```\nx\n```"), "代码");
  assert.equal(langOf("```constructor\nx\n```"), "constructor");
});

test("half a language isn't said while the fence is still being written", () => {
  assert.equal(langOf("```java"), "代码");
  assert.equal(langOf("```java\n"), "Java");
});

test("what a fence says goes in as text", () => {
  assert.equal(langOf("```<img/src=x>\nx\n```"), "&lt;img/src=x&gt;");
});

test("a code block has buttons to wrap and to copy it, and its code as written", () => {
  const html = draw("```sh\necho <b>\n  x\n```");
  assert.match(html, /class="code-wrap" type="button" title="自动换行" aria-pressed="true"/);
  assert.match(html, /class="code-copy"/);
  assert.match(html, /<pre><code>echo &lt;b&gt;\n  x<\/code><\/pre>/);
});

test("a code block's wrap button shows how long lines are set to wrap", () => {
  const src = "```sh\necho a\n```\n\ntext";
  assert.match(window.renderMarkdown(src, () => {}, null, false), /class="code-wrap" type="button" title="自动换行" aria-pressed="false"/);
  assert.match(window.renderMarkdown(src, () => {}, null, true), /aria-pressed="true"/);
  // Drawn again as it is set, it is the same, so the chat keeps the block it drew.
  assert.equal(window.renderMarkdown(src, () => {}, null, false), window.renderMarkdown(src + " more", () => {}, null, false).replace(" more", ""));
});
