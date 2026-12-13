// The files the user gives the chat, as the page shows them (ui/files.js). Run with `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";

const { mayNameFile, nameOf, sizeText, nameParts } = await import("../ui/files.js");

test("a message that may have a path in it is looked into", () => {
  for (const text of ["看看D:\\笔记\\一.txt", '"c:/a b/c.md" 讲了啥', "~/notes.md", "（~\\桌面）"]) assert.ok(mayNameFile(text), text);
  for (const text of ["https://example.com/a", "今天 12:30 见", "a/b/c", "1~/2", ""]) assert.ok(!mayNameFile(text), text);
});

test("a file is called by the end of its path", () => {
  assert.equal(nameOf("D:\\笔记\\一.txt"), "一.txt");
  assert.equal(nameOf("D:/项目/"), "项目");
});

test("sizes read at a glance", () => {
  assert.equal(sizeText(0), "0 B");
  assert.equal(sizeText(1023), "1023 B");
  assert.equal(sizeText(23_456), "23 KB");
  assert.equal(sizeText(3_500_000), "3.3 MB");
});

test("a long name keeps its end, with what kind of file it is", () => {
  for (const name of ["2026 年终总结最终版（改 3）.docx", "a.txt", "项目", "没有扩展名的很长很长的文件名", "x.这不是扩展名"]) assert.equal(nameParts(name).join(""), name);
  assert.equal(nameParts("2026 年终总结最终版（改 3）.docx")[1], "改 3）.docx");
  assert.equal(nameParts("a.txt")[1], "xt");
});
