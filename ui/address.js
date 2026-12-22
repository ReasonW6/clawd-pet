// What is wrong with an API address typed in the settings (settings-ai.js), and what a provider
// still needs before a chat can work, said before the first request does. The backend checks
// again on its own (ai/target.rs); nothing here sends a key.

/** Hosts on this computer or the local network, where a model server without TLS (Ollama,
 *  LM Studio, on this machine or another at home) is the usual thing, and mostly takes no key. */
const LOCAL = /^(localhost|127(\.\d{1,3}){3}|\[::1\]|\[f[cd][0-9a-f]{0,2}:.*\]|\[fe[89ab][0-9a-f]:.*\]|10(\.\d{1,3}){3}|192\.168(\.\d{1,3}){2}|172\.(1[6-9]|2\d|3[01])(\.\d{1,3}){2}|[^.[\]]+|.+\.(local|lan|home\.arpa))$/i;

/** What is wrong with address `text`, in words; "" for nothing (or nothing typed, which is the
 *  provider's own address). */
export function addressTrouble(text) {
  const t = text.trim();
  if (!t) return "";
  if (/\s/.test(t)) return "地址里有空格";
  if (!/^[a-z][a-z0-9+.-]*:\/\//i.test(t)) return "地址要以 https:// 开头";
  let url;
  try {
    url = new URL(t);
  } catch {
    return "这不像一个网址";
  }
  if (url.protocol !== "https:" && url.protocol !== "http:") return "地址要以 https:// 开头";
  if (!url.hostname) return "地址里少了主机名";
  if (url.username || url.password) return "地址里别带用户名和密码，密钥填在下面";
  if (url.protocol === "http:" && !LOCAL.test(url.hostname)) return "这是 http 地址，密钥会不加密地发出去；服务商支持的话换成 https";
  return "";
}

/** What a provider still needs before a chat can work, in words; "" when nothing. `p`: the
 *  provider (`ai_providers`), `mine`: what is set for it, `key`: its saved key (`ai_keys`), if
 *  any. `unread`: the Credential Manager can't be read, so a key may well be there. */
export function setupMissing(p, mine, key, unread) {
  if (!p.baseUrl && !mine.baseUrl) return "还没填 API 地址";
  if (p.needsKey && !key && !unread) return "还没填 API 密钥";
  // Sent nowhere until it is filled in again, needed or not (ai/target.rs).
  if (key?.moved) return "API 密钥要重新填";
  if (!mine.model && !p.model) return "还没选模型";
  return "";
}
