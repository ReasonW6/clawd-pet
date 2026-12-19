// What the settings say about an API address typed in (ui/address.js). Run with `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { addressTrouble } from "../ui/address.js";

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
