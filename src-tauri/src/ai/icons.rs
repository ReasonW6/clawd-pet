//! The icons of the sites a reply points at, for the cards about them (peek.js). Asked for
//! from the site itself, with nothing but its address: no other service hears of it.
//! Only sites of pages that Exa found or that were read (`exa::has_number`): an address the
//! model made up could carry what it saw off in its name.

use super::exa::has_number;
use super::target::client;
use reqwest::header::{ACCEPT, LOCATION, USER_AGENT};
use reqwest::Url;
use std::time::Duration;

/// Names no browser, as it is none.
const AGENT: &str = concat!("Mozilla/5.0 (compatible; clawd-pet/", env!("CARGO_PKG_VERSION"), ")");
const WAIT: Duration = Duration::from_secs(8);
/// Bytes of an icon, at most, and of a site's front page, which only says where the icon is.
const MAX_ICON: usize = 300 << 10;
const MAX_PAGE: usize = 400 << 10;
/// Times the site may send on to another address, for one thing asked.
const MAX_HOPS: usize = 4;

/// The icon of the site page `url` of `chat` is on, as a data URL.
pub async fn icon_of(chat: u64, url: &str) -> Option<String> {
    if !has_number(chat, url) {
        return None;
    }
    let host = Url::parse(url).ok()?.domain()?.to_owned();
    let front = Url::parse(&format!("https://{host}/")).ok()?;
    if let Some((_, icon)) = get(front.join("favicon.ico").ok()?, MAX_ICON).await {
        if let Some(icon) = as_data(&icon) {
            return Some(icon);
        }
    }
    let (at, page) = get(front, MAX_PAGE).await?;
    let named = icon_in(&String::from_utf8_lossy(&page))?;
    let (_, icon) = get(at.join(&named).ok()?, MAX_ICON).await?;
    as_data(&icon)
}

/// Whether an icon may come from `url`: a name on the web, over https. What answers there has
/// to prove that the name is its own, so no name leads to a device at home.
fn fits(url: &Url) -> bool {
    url.scheme() == "https" && url.port().is_none() && url.username().is_empty() && url.domain().is_some_and(|d| d.contains('.'))
}

/// What is at `url`, up to `most` bytes of it (more than that, and an icon is no use), and
/// where it was in the end. The client follows no redirects, for the keys it carries elsewhere;
/// there are none here, so they are followed by hand, each looked at first.
async fn get(mut url: Url, most: usize) -> Option<(Url, Vec<u8>)> {
    for _ in 0..=MAX_HOPS {
        if !fits(&url) {
            return None;
        }
        let ask = client(url.as_str()).get(url.clone()).header(USER_AGENT, AGENT).header(ACCEPT, "*/*").timeout(WAIT);
        let mut resp = ask.send().await.ok()?;
        if resp.status().is_redirection() {
            url = url.join(resp.headers().get(LOCATION)?.to_str().ok()?).ok()?;
            continue;
        }
        if !resp.status().is_success() {
            return None;
        }
        let mut got = Vec::new();
        while let Some(more) = resp.chunk().await.ok()? {
            got.extend_from_slice(&more);
            if got.len() >= most {
                got.truncate(most);
                break;
            }
        }
        return Some((url, got));
    }
    None
}

/// `bytes` as a data URL, if they are a picture by how they start, whatever the site calls them.
fn as_data(bytes: &[u8]) -> Option<String> {
    use base64::Engine as _;
    if bytes.len() >= MAX_ICON {
        return None;
    }
    let start = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]).to_ascii_lowercase();
    let svg = start.trim_start_matches(['\u{feff}', ' ', '\r', '\n', '\t']);
    let kind = match bytes {
        [0x89, b'P', b'N', b'G', ..] => "png",
        [0, 0, 1, 0, ..] => "x-icon",
        [b'G', b'I', b'F', b'8', ..] => "gif",
        [0xFF, 0xD8, 0xFF, ..] => "jpeg",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "webp",
        _ if svg.starts_with("<svg") || ((svg.starts_with("<?xml") || svg.starts_with("<!--")) && svg.contains("<svg")) => "svg+xml",
        _ => return None,
    };
    Some(format!("data:image/{kind};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

/// Where `page` (HTML) says its icon is: the first `<link rel="icon">`, or else the one for a
/// phone's home screen.
fn icon_in(page: &str) -> Option<String> {
    // Lower case ASCII only: the same bytes at the same places.
    let lower = page.to_ascii_lowercase();
    let mut phone = None;
    for (at, _) in lower.match_indices("<link") {
        let end = lower[at..].find('>').map_or(lower.len(), |e| at + e);
        let tag = at + "<link".len()..end;
        let of = |name: &str| attribute(&page[tag.clone()], &lower[tag.clone()], name);
        let (Some(rel), Some(href)) = (of("rel"), of("href")) else { continue };
        if href.is_empty() || href.starts_with("data:") {
            continue;
        }
        let rel = rel.to_ascii_lowercase();
        if rel.split_whitespace().any(|r| r == "icon") {
            return Some(href.replace("&amp;", "&"));
        }
        if rel.split_whitespace().any(|r| r.starts_with("apple-touch-icon")) {
            phone.get_or_insert_with(|| href.replace("&amp;", "&"));
        }
    }
    phone
}

/// The value of attribute `name` in `tag`, `lower` being that in lower case.
fn attribute<'a>(tag: &'a str, lower: &str, name: &str) -> Option<&'a str> {
    let starts = |at: &usize| lower[..*at].ends_with(|c: char| c.is_ascii_whitespace() || "\"'".contains(c));
    let found = lower.match_indices(name).map(|(at, _)| at).filter(starts);
    let mut values = found.filter_map(|at| tag[at + name.len()..].trim_start().strip_prefix('='));
    let value = values.next()?.trim_start();
    match value.chars().next()? {
        quote @ ('"' | '\'') => value[1..].split(quote).next().map(str::trim),
        _ => value.split(|c: char| c.is_ascii_whitespace()).next().map(|v| v.trim_end_matches('/')),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_says_where_its_icon_is() {
        let of = |page: &str| icon_in(page);
        assert_eq!(of(r#"<LINK REL="shortcut icon" HREF="/a.ico?x=1&amp;y=2">"#).as_deref(), Some("/a.ico?x=1&y=2"));
        assert_eq!(of("<link data-href='/no' href=/b.png rel=icon>").as_deref(), Some("/b.png"));
        // The plain one first, wherever it is.
        let both = r#"<link rel="apple-touch-icon" href="/phone.png"><link rel="stylesheet" href="/s.css"><link rel='icon' href='//cdn.example.com/c.svg'/>"#;
        assert_eq!(of(both).as_deref(), Some("//cdn.example.com/c.svg"));
        assert_eq!(of(r#"<link rel="apple-touch-icon-precomposed" href="/phone.png">图标"#).as_deref(), Some("/phone.png"));
        assert_eq!(of(r#"<link rel="mask-icon" href="/m.svg"><link rel="icon" href="data:,"><link rel="icon""#), None);
        assert_eq!(of("没有图标的网页"), None);
    }

    #[test]
    fn an_icon_is_one_by_what_it_is() {
        let kind = |bytes: &[u8]| as_data(bytes).map(|s| s.split(';').next().unwrap_or("").to_owned());
        assert_eq!(kind(b"\x89PNG\r\n\x1a\n").as_deref(), Some("data:image/png"));
        assert_eq!(kind(&[0, 0, 1, 0, 1, 0]).as_deref(), Some("data:image/x-icon"));
        assert_eq!(kind(b"\n<svg xmlns='http://www.w3.org/2000/svg'/>").as_deref(), Some("data:image/svg+xml"));
        assert_eq!(kind(b"<?xml version='1.0'?><svg/>").as_deref(), Some("data:image/svg+xml"));
        // A page in its place, as some sites have it, and nothing at all.
        assert_eq!(kind(b"<!doctype html><svg></svg>"), None);
        assert_eq!(kind(b""), None);
    }

    #[test]
    fn icons_come_only_from_names_on_the_web() {
        let ok = |url: &str| fits(&Url::parse(url).unwrap());
        assert!(ok("https://github.com/favicon.ico"));
        for url in [
            "http://github.com/",
            "https://192.168.1.1/",
            "https://[::1]/",
            "https://localhost/",
            "https://a.com:8443/",
            "https://u@a.com/",
        ] {
            assert!(!ok(url), "{url}");
        }
    }

    /// The real sites, to run by hand: `cargo test --release real_sites -- --ignored --nocapture`.
    #[test]
    #[ignore = "goes online"]
    fn real_sites_have_icons() {
        let chat = u64::MAX - 7;
        super::super::exa::seen_open(chat);
        for site in ["github.com", "www.zhihu.com", "www.bilibili.com", "openai.com", "docs.rs", "stackoverflow.com", "www.nature.com"] {
            let url = format!("https://{site}/some/page");
            assert!(tauri::async_runtime::block_on(icon_of(chat, &url)).is_none(), "{site}: not a page there is");
            super::super::exa::number_for_test(chat, &url, "");
            let icon = tauri::async_runtime::block_on(icon_of(chat, &url));
            println!("{site}: {}", icon.map_or("none".into(), |i| format!("{} ({} chars)", i.split(';').next().unwrap_or(""), i.len())));
        }
    }
}
