// What the settings say about an API address typed in, and what a provider still needs
// (ui/address.js). Run with `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { addressTrouble, setupMissing } from "../ui/address.js";

test("an address that works says nothing", () => {
  for (const a of ["", "  ", "https://api.example.com/v1", " https://api.example.com/v1/ ", "http://localhost:11434/v1", "http://127.0.0.1:1234/v1", "http://[::1]:8080",
    // Another machine on the local network.
    "http://192.168.1.20:11434/v1", "http://10.0.0.5/v1", "http://172.20.1.2:8000", "http://nas.local:11434", "http://gpu-box:8080", "http://[fd12:3456::1]:11434", "http://[fe80::1]:8080"]) {
    assert.equal(addressTrouble(a), "", a);
  }
});

test("what is wrong with one is said", () => {
  assert.match(addressTrouble("api.example.com/v1"), /https:\/\//);
  assert.match(addressTrouble("ftp://api.example.com"), /https:\/\//);
  assert.match(addressTrouble("https://api.example .com"), /空格/);
  assert.match(addressTrouble("https://"), /网址|主机名/);
  assert.match(addressTrouble("https://me:secret@api.example.com"), /用户名和密码/);
  // Not on this computer, without TLS: the key would go out readable.
  assert.match(addressTrouble("http://api.example.com/v1"), /不加密/);
  assert.match(addressTrouble("http://172.32.0.1/v1"), /不加密/);
  assert.match(addressTrouble("http://8.8.8.8/v1"), /不加密/);
  assert.match(addressTrouble("http://[2001:db8::1]:8080/v1"), /不加密/);
});

test("what a provider still needs is said, the address first", () => {
  const builtIn = { baseUrl: "https://api.example.com", needsKey: true, model: "chat" };
  const own = { baseUrl: "", needsKey: false, model: "" };
  const set = { baseUrl: "", model: "" };
  assert.equal(setupMissing(builtIn, set, { tail: "abcd", moved: false }, false), "");
  assert.equal(setupMissing(builtIn, set, undefined, false), "还没填 API 密钥");
  // It may well be there.
  assert.equal(setupMissing(builtIn, set, undefined, true), "");
  assert.equal(setupMissing(own, set, undefined, false), "还没填 API 地址");
  assert.equal(setupMissing(own, { ...set, baseUrl: "http://localhost:1234/v1" }, undefined, false), "还没选模型");
});

test("a key saved for another address has to be filled in again", () => {
  const p = { baseUrl: "https://api.example.com", needsKey: true, model: "chat" };
  const moved = { tail: "abcd", moved: true };
  assert.equal(setupMissing(p, { baseUrl: "https://elsewhere.example/v1", model: "" }, moved, false), "API 密钥要重新填");
  // Sent nowhere either where none is needed.
  assert.equal(setupMissing({ ...p, needsKey: false }, { baseUrl: "", model: "" }, moved, false), "API 密钥要重新填");
  // With no address at all, that is what comes first.
  assert.equal(setupMissing({ ...p, baseUrl: "" }, { baseUrl: "", model: "" }, moved, false), "还没填 API 地址");
});
