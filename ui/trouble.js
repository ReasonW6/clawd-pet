// What went wrong with a reply, explained: what it means, whose end it is on, and what to do
// about it (chat.js shows it in the card of peek.js). No page state in here.

/** Where the pet's own words end and the provider's begin (ai/fail.rs `THEY_SAID`). */
const THEY_SAID = "。服务商说：";

// By the status (`code`) or what the provider said (`is`), or the pet did where nothing came
// back. The first that fits.
const KINDS = [
  {
    code: /^504$/,
    is: /gateway time-?out/i,
    title: "服务商等模型等超时了",
    what: "请求送到了，但模型迟迟没有给出结果，服务商那边先放弃了。模型太忙、想得太久时常见，免费的模型尤其多；和你的网络、问的内容无关。",
  },
  {
    is: /abort|cancell?ed/i,
    title: "服务商中途掐断了",
    what: "模型还在想或者正在写，服务商那头就把这次请求停掉了，多半是到了它的时限。和你的网络、问的内容无关。",
  },
  {
    is: /stream (ended|closed)|terminal response|incomplete|unexpected eof/i,
    title: "回复传到一半断了",
    what: "模型已经开始回复，连接没等它写完就结束了。",
  },
  {
    code: /^503$/,
    is: /overload|unavailable|no (available|allowed) provider|capacity|繁忙|过载/i,
    title: "模型现在太忙",
    what: "服务商没有空着的地方来跑这个模型。过一会儿再试，或者换个模型。",
  },
  {
    code: /^429$/,
    is: /rate.?limit|too many requests|太频繁/i,
    title: "请求太频繁",
    what: "短时间里发得太多，或者这个模型的额度用完了。等一会儿再试。",
  },
  {
    code: /^502$/,
    is: /bad gateway|provider returned error|upstream/i,
    title: "服务商背后的模型出错了",
    what: "服务商把请求转给了真正跑模型的那一家，那边报了错。和你的网络、问的内容无关。",
  },
  {
    code: /^5\d\d$/,
    is: /internal (server )?error/i,
    title: "服务商那边出错了",
    what: "是它自己的故障，过一会儿多半就好。",
  },
  {
    code: /^408$/,
    is: /等了半天|timed? ?out/i,
    title: "等太久没有回音",
    what: "请求发出去了，很久没有等到任何回应。看看网络，或者换个模型。",
  },
  {
    is: /连不上|网络出错/,
    title: "连不上服务商",
    what: "请求没送到。看看网络和代理，还有设置里的地址对不对。",
  },
  {
    is: /什么都没回/,
    title: "模型回了个空的",
    what: "请求是成功的，但回来的内容里一个字都没有。",
  },
  {
    is: /截断|输出长度上限/,
    title: "写到长度上限了",
    what: "模型一次能写的字数用完了，多半是想得太久。可以让它接着写，也可以在设置里把推理调低一档。",
  },
];

/** The status of `error`: the one the pet put in brackets, or one the provider named as such
 *  ("error code: 504"). Not just any number: "max_tokens must be <= 512" has none. */
const statusOf = (own, said) =>
  /（([45]\d\d)）/.exec(own)?.[1] ?? /\b(?:code|status)\b\W{0,3}([45]\d\d)\b/i.exec(said)?.[1] ?? "";

/** `error`, as ai/fail.rs words it: `title`, `what` it means, what the provider `said` in its
 *  own words, the status `code`, and all of it in a line to `say` in the reply. Without a kind
 *  it fits, the pet's own words are what it means. A request turned down (4xx, but for waiting
 *  too long or asking too often) goes by the pet's own words alone: they say what to change,
 *  and what the provider said with it may sound like trouble that passes. */
export function tell(error) {
  const [own, said = ""] = error.split(THEY_SAID);
  const code = statusOf(own, said);
  const turnedDown = /^4/.test(code) && code !== "408" && code !== "429";
  const fits = (k) => k.code?.test(code) || k.is.test(own) || (!turnedDown && k.is.test(said));
  const kind = KINDS.find(fits);
  if (kind) return { title: kind.title, what: kind.what, said, code, say: kind.title };
  const [title, ...more] = own.split("。");
  return { title, what: more.join("。"), said, code, say: own };
}

/** The tries so far as text, for passing on: `tries` as chat.js keeps them, oldest first. */
export const report = (tries) =>
  tries.map(({ n, why, secs }) => `${n ? `第 ${n} 次出错` : "最后一次出错"}${secs ? `（等了 ${secs} 秒）` : ""}：${why}`).join("\n");
