// The labels for the pages a reply points at (ui/cites.js), and in its Markdown
// (ui/markdown.js, a plain script that only needs a `window`). Run with `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const { hostOf, siteOf, label, labels, withLinks, pagesUsed, spotIn, atSpot } = await import("../ui/cites.js");

const window = {};
new Function("window", "document", readFileSync(new URL("../ui/markdown.js", import.meta.url), "utf8"))(window, {});

const PAGES = [
  { n: 1, url: "https://zhuanlan.zhihu.com/p/1" },
  { n: 2, url: "https://www.japan-guide.com/e.html" },
  { n: 12, url: "https://sports.sina.com.cn/a(b)" },
  { n: 1234, url: "https://example.org/far" },
];
const find = (n) => PAGES.find((p) => p.n === n);
const at = (url) => PAGES.find((p) => p.url === url) ?? { n: 1000, url };
const draw = (src) => window.renderMarkdown(src, () => {}, labels(find, at));
const cited = (html) => [...html.matchAll(/data-cites="([\d ]+)"/g)].map((m) => m[1]);

test("a site goes by its name", () => {
  assert.equal(hostOf("https://www.japan-guide.com/e"), "japan-guide.com");
  const names = {
    "https://zhuanlan.zhihu.com/p/1": "zhihu",
    "https://sports.sina.com.cn/": "sina",
    "https://www.bbc.co.uk/news": "bbc",
    "https://github.com/a/b": "github",
    "https://go.dev/": "go",
    "http://192.168.1.2:8080/": "192.168.1.2",
    "http://localhost/": "localhost",
    "no address": "no address",
  };
  for (const [url, name] of Object.entries(names)) assert.equal(siteOf(url), name);
});

test("marks in a row are one label, for pages there are", () => {
  assert.deepEqual(cited(draw("早点去[1][2]。")), ["1 2"]);
  assert.deepEqual(cited(draw("早点去 [1, 2]，人少【12】")), ["1 2", "12"]);
  assert.deepEqual(cited(draw("- 早点去[1][1]\n- 人少[^2]")), ["1", "2"]);
  assert.match(draw("早点去[1][2]。"), /早点去<button [^>]*><span>zhihu<\/span><small>\+1<\/small><\/button>。/);
  // A long chat's pages go past three figures.
  assert.deepEqual(cited(draw("后来又查到[1234]，人少【1, 1234】")), ["1234", "1 1234"]);
  // Not one of the pages: something else in brackets, left as it is.
  assert.equal(draw("a[7] = 1"), "<p>a[7] = 1</p>");
  assert.deepEqual(cited(draw("`a[1]`，[ ] 待办")), []);
  assert.deepEqual(cited(draw("```\na[1]\n```")), []);
});

test("links stay links, but for one with only a number for its words", () => {
  const html = draw("见[官方指南](https://kyoto.travel/)[2]");
  assert.match(html, /<a href="https:\/\/kyoto\.travel\/"[^>]*>官方指南<\/a>/);
  assert.deepEqual(cited(html), ["2"]);
  assert.deepEqual(cited(draw("早点去[1](https://zhuanlan.zhihu.com/p/1)")), ["1"]);
  assert.doesNotMatch(draw("早点去[1](javascript:alert)"), /data-cites|href/);
});

test("a bare link keeps the brackets in it, and the marks after it are labels", () => {
  const html = draw("看 https://x.com/q?a[1]=2 吧");
  assert.match(html, /<a href="https:\/\/x\.com\/q\?a\[1\]=2"/);
  assert.deepEqual(cited(html), []);
  const after = draw("看 https://x.com/a[1][2]。");
  assert.match(after, /<a href="https:\/\/x\.com\/a"/);
  assert.deepEqual(cited(after), ["1 2"]);
  // Not pages there are: part of the link.
  assert.match(draw("看 https://x.com/a[7]"), /<a href="https:\/\/x\.com\/a\[7\]"/);
});

test("without pages to point at, marks are just text", () => {
  assert.equal(
    window.renderMarkdown("早点去[1]", () => {}),
    "<p>早点去[1]</p>",
  );
});

test("a site's name is no HTML", () => {
  assert.doesNotMatch(label([{ n: 1, url: '"><img src=x>' }]), /<img/);
});

test("copied, the marks are links", () => {
  assert.equal(withLinks("早点去[1][2]。", find), "早点去（[zhihu](https://zhuanlan.zhihu.com/p/1)、[japan-guide](https://www.japan-guide.com/e.html)）。");
  assert.equal(withLinks("`a[1]` 和 a[7]", find), "`a[1]` 和 a[7]");
  assert.equal(withLinks("早点去[1](https://a.com)", find), "早点去[1](https://a.com)");
});

test("a reply used the pages it points at and those it read, or else the first it found", () => {
  const search = { how: "search", found: [12, 2, 1, 4, 5, 6] };
  const read = { how: "read", found: [2] };
  // Each once, as they come; a number in code, or of no page, is none.
  assert.deepEqual(pagesUsed("早点去[12]，人少[1][12]。`a[2]` 和 b[7]", [search], find), [12, 1]);
  assert.deepEqual(pagesUsed("早点去[1]", [search, read], find), [1, 2]);
  assert.deepEqual(pagesUsed("早点去", [search, read, { how: "look" }], find), [2]);
  assert.deepEqual(pagesUsed("早点去", [search, { how: "search", found: [2, 3] }], find), [12, 2, 1, 4, 5]);
  // The provider's own searches don't say what they found.
  assert.deepEqual(pagesUsed("早点去", [{ how: "search" }], find), []);
});

test("a label drawn again is found again by which of those for the same pages it was", () => {
  const cite = (cites) => ({ dataset: { cites } });
  const was = [cite("1"), cite("2"), cite("1"), cite("1 2"), cite("1")];
  assert.equal(spotIn(was, was[2]), 1);
  assert.equal(spotIn(was, was[3]), 0);
  assert.equal(spotIn(was, cite("1")), -1);
  // The words drawn again: a label for other pages came in before it.
  const now = [cite("3"), cite("1"), cite("2"), cite("1"), cite("1 2"), cite("1")];
  assert.equal(atSpot(now, "1", spotIn(was, was[2])), now[3]);
  assert.equal(atSpot(now, "1 2", 0), now[4]);
  // Fewer of them now, or none it was: nothing to point at.
  assert.equal(atSpot(now, "1", 3), null);
  assert.equal(atSpot(now, "1", -1), null);
  assert.equal(atSpot([], "1", 0), null);
});
