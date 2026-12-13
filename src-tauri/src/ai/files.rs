//! Files the user gives the chat: dropped on the pet, pasted, or written out as a path in a
//! message.
//! The start of each goes along with the message it came with (`beside`), read once, so that
//! the chat stays the same for the provider's cache; the rest of a long one, and what is in a
//! folder, the model reads with a tool (`read`). Nothing the user didn't give can be read, and
//! the page only ever gets names and sizes.

use super::{office, pictures};
use crate::lock::Locked;
use base64::Engine as _;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

/// Characters of a text read at a time, with the message or by the tool.
pub const READ_CHARS: usize = 20_000;
/// Characters of files that go with one message, all told, to begin with, and once the chat is
/// too long for the model (`less`), the last time without the pictures.
const ROOMS: &[usize] = &[40_000, 10_000, 2_500];
/// Characters the tool gives in one turn (each round sends them all again), and what a picture
/// counts as.
pub const TURN_CHARS: usize = 60_000;
pub const PICTURE_CHARS: usize = 5_000;
/// Pages of a PDF at a time, each a picture.
const PAGES: usize = 6;
const MAX_BYTES: u64 = 50 * 1024 * 1024;
/// Of a folder's list.
const ENTRIES: usize = 200;
/// Files in one chat, and paths looked for in one message.
const MAX_GIVEN: usize = 60;
const MAX_PATHS: usize = 10;

const PICTURES: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff", "ico", "heic", "avif"];
pub const NO_PICTURES: &str = "现在用的模型不支持看图";
const UNREADABLE: &str = "读不了这种文件，能读的有文本、代码、Word、Excel、PPT、PDF 和图片";

/// What a file has to say.
pub enum Content {
    /// `text` from character `from` on, of `all`.
    Text { text: String, from: usize, all: usize },
    /// Base64 JPEGs: the picture itself, or the pages of a PDF from page `from` (the first is
    /// 1) on, of `all`.
    Pictures { jpegs: Vec<String>, from: usize, all: usize },
    /// The words in those, page by page, for a model that takes no pictures.
    Words { pages: Vec<String>, from: usize, all: usize },
    /// What is in a folder, a line each.
    Folder(String),
}

/// A file as the page shows it.
#[derive(Clone, Serialize)]
pub struct Shown {
    pub id: u64,
    pub name: String,
    pub path: String,
    /// "text", "picture", "pdf", "folder"; empty for one that can't be read.
    pub kind: &'static str,
    pub size: u64,
    pub error: Option<String>,
}

/// Where a file's content is from.
#[derive(Clone)]
enum Source {
    /// As the system has it, links followed: what may be read goes by this.
    At(PathBuf),
    /// Pasted, and in no file: the picture as it came.
    Pasted(Vec<u8>),
}

struct Given {
    shown: Shown,
    source: Source,
    content: Result<Content, String>,
    /// Instead of pictures, once a model that takes none was asked (`recognise`).
    words: Option<Result<Content, String>>,
}

/// The files of a chat.
struct Shelf {
    /// The chat's number.
    chat: u64,
    files: Vec<Given>,
    /// Which of `ROOMS` they have to fit in.
    room: usize,
}

static SHELF: Mutex<Shelf> = Mutex::new(Shelf::of(0));

impl Shelf {
    const fn of(chat: u64) -> Shelf {
        Shelf { chat, files: Vec::new(), room: 0 }
    }

    fn find(&self, id: u64) -> Option<&Given> {
        self.files.iter().find(|g| g.shown.id == id)
    }
}

/// Chat number `chat` is the one open; the files of another are gone.
pub fn open(chat: u64) {
    let mut shelf = SHELF.locked();
    if shelf.chat != chat {
        *shelf = Shelf::of(chat);
    }
}

/// Chat number `chat` is over.
pub fn close(chat: u64) {
    let mut shelf = SHELF.locked();
    if shelf.chat == chat {
        *shelf = Shelf::of(0);
    }
}

/// Takes a file or a folder the user gave `chat`, reading how it starts. Waits for the disk.
pub fn attach(chat: u64, path: &Path) -> Shown {
    let content = content(path, 0, true);
    let shown = Shown {
        id: 0,
        name: path.file_name().map_or_else(|| path.to_string_lossy(), |n| n.to_string_lossy()).into_owned(),
        path: path.to_string_lossy().into_owned(),
        kind: match &content {
            Ok(Content::Text { .. } | Content::Words { .. }) => "text",
            Ok(Content::Pictures { .. }) if extension(path) == "pdf" => "pdf",
            Ok(Content::Pictures { .. }) => "picture",
            Ok(Content::Folder(_)) => "folder",
            Err(_) => "",
        },
        size: fs::metadata(path).ok().filter(|m| m.is_file()).map_or(0, |m| m.len()),
        error: content.as_ref().err().cloned(),
    };
    let real = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    put(chat, shown, Source::At(real), content)
}

/// Takes a picture the user pasted into `chat`.
pub fn paste(chat: u64, picture: Vec<u8>) -> Shown {
    static PASTED: AtomicU64 = AtomicU64::new(1);
    let content = picture_in(&picture, true);
    let shown = Shown {
        id: 0,
        name: "粘贴的图片".into(),
        // Told from the others by that, where the model goes by paths. It is no path that could be read.
        path: format!("粘贴的图片 {}", PASTED.fetch_add(1, Ordering::Relaxed)),
        kind: if content.is_ok() { "picture" } else { "" },
        size: picture.len() as u64,
        error: content.as_ref().err().cloned(),
    };
    put(chat, shown, Source::Pasted(picture), content)
}

/// Puts it on the shelf, with a number to find it by.
fn put(chat: u64, mut shown: Shown, source: Source, content: Result<Content, String>) -> Shown {
    static IDS: AtomicU64 = AtomicU64::new(1);
    shown.id = IDS.fetch_add(1, Ordering::Relaxed);
    open(chat);
    let mut shelf = SHELF.locked();
    if shelf.files.len() >= MAX_GIVEN {
        shown.error = Some("这次聊天给的文件太多了，重新开一次聊天再给".into());
        shown.kind = "";
        return shown;
    }
    shelf.files.push(Given { shown: shown.clone(), source, content, words: None });
    shown
}

/// Takes the files and folders whose paths are in `text`, what the user is sending.
pub fn attach_said(chat: u64, text: &str) -> Vec<Shown> {
    paths_in(text).iter().map(|p| attach(chat, p)).collect()
}

/// Has the words in the pictures among the files `ids` ready, for a model that takes none.
/// Waits for the disk and for Windows to recognise them.
pub fn recognise(ids: &[u64]) {
    for id in ids {
        let source = {
            let shelf = SHELF.locked();
            let given = shelf.find(*id).filter(|g| g.words.is_none() && matches!(g.content, Ok(Content::Pictures { .. })));
            given.map(|g| g.source.clone())
        };
        let words = match source {
            Some(Source::At(path)) => content(&path, 0, false),
            Some(Source::Pasted(picture)) => picture_in(&picture, false),
            None => continue,
        };
        if let Some(given) = SHELF.locked().files.iter_mut().find(|g| g.shown.id == *id) {
            given.words = Some(words);
        }
    }
}

/// What goes to the model with a message that came with files `ids`: how each starts, and the
/// pictures among them. `sees`: it takes pictures; if not, the words in them go instead, which
/// `recognise` has ready.
pub fn beside(ids: &[u64], sees: bool) -> (String, Vec<String>) {
    SHELF.locked().beside(ids, sees)
}

impl Shelf {
    fn beside(&self, ids: &[u64], sees: bool) -> (String, Vec<String>) {
        let files: Vec<&Given> = ids.iter().filter_map(|id| self.find(*id)).collect();
        let each = READ_CHARS.min(ROOMS[self.room] / files.len().max(1));
        let full = self.room + 1 == ROOMS.len();
        let (mut told, mut pictures) = (Vec::new(), Vec::new());
        for g in files {
            let content = match (&g.content, &g.words) {
                (Ok(Content::Pictures { .. }), Some(words)) if !sees => words,
                (content, _) => content,
            };
            match content {
                Ok(Content::Pictures { .. }) if !sees => told.push(unread(&g.shown.path, NO_PICTURES)),
                Ok(Content::Pictures { .. }) if full => told.push(unread(&g.shown.path, "聊天太长，模型装不下图了")),
                Ok(content) => {
                    told.push(tell(&g.shown.path, content, each));
                    if let Content::Pictures { jpegs, .. } = content {
                        pictures.extend(jpegs.iter().cloned());
                    }
                }
                Err(e) => told.push(unread(&g.shown.path, e)),
            }
        }
        (told.join("\n"), pictures)
    }
}

/// The chat is too long for the model, with messages that came with the files `turns`: from
/// now on less of them goes along. Whether that made any difference.
pub fn less(turns: &[&[u64]]) -> bool {
    let mut shelf = SHELF.locked();
    // With pictures or with the words in them: whichever the model gets is in there.
    let size = |s: &Shelf| {
        let both = turns.iter().flat_map(|ids| [s.beside(ids, true), s.beside(ids, false)]);
        both.map(|(text, pictures)| text.len() + pictures.len() * 1000).sum::<usize>()
    };
    let before = size(&shelf);
    while shelf.room + 1 < ROOMS.len() {
        shelf.room += 1;
        if size(&shelf) < before {
            return true;
        }
    }
    false
}

/// Where the files `ids` are, for a chat put shorter, which goes on without them.
pub fn paths(ids: &[u64]) -> Vec<String> {
    let shelf = SHELF.locked();
    ids.iter().filter_map(|id| Some(shelf.find(*id)?.shown.path.clone())).collect()
}

/// What the tool reads: `path`, which the user gave or which is in a folder they gave, from
/// character (or page of a PDF) `from` on. `sees`: the model takes pictures. Waits for the
/// disk.
pub fn read(chat: u64, path: &str, from: usize, sees: bool) -> Result<Content, String> {
    let path = path.trim();
    // By name before anything on the disk is looked up: a path to another computer would tell
    // it who is asking, and whatever the path says.
    let named = |p: &str| p.replace('/', "\\").to_lowercase();
    let within = |g: &Given| {
        let rest = named(path).strip_prefix(&named(&g.shown.path)).map(str::to_owned);
        rest.is_some_and(|rest| rest.is_empty() || (g.shown.kind == "folder" && rest.starts_with('\\')))
    };
    let given: Vec<PathBuf> = {
        let shelf = SHELF.locked();
        let real = |g: &Given| match &g.source {
            Source::At(real) => Some(real.clone()),
            Source::Pasted(_) => None,
        };
        shelf.files.iter().filter(|g| shelf.chat == chat && within(g)).filter_map(real).collect()
    };
    // Then by where it really is: ".." and links lead elsewhere.
    let path = Path::new(path);
    if given.is_empty() || !fs::canonicalize(path).is_ok_and(|real| given.iter().any(|g| real.starts_with(g))) {
        return Err("没有这个文件，或者用户没给过它。只能读用户消息里写了完整路径的、附上来的，和用户给的文件夹里的".into());
    }
    content(path, from, sees)
}

/// The file as the model gets it: where it is, what part of it this is, and, of a text, no
/// more than `most` characters.
pub fn tell(path: &str, content: &Content, most: usize) -> String {
    match content {
        Content::Text { text, from, all } => {
            let text = text.char_indices().nth(most).map_or(text.as_str(), |(i, _)| &text[..i]);
            let to = from + text.chars().count();
            let part = if *from == 0 && to == *all { String::new() } else { format!(" shown=\"{from}-{to}\"") };
            format!("<file path=\"{path}\" chars=\"{all}\"{part}>\n{text}\n</file>")
        }
        Content::Pictures { jpegs, from, all } if extension(Path::new(path)) == "pdf" => {
            format!("<file path=\"{path}\" pages=\"{all}\" shown=\"{from}-{}\" as=\"pictures\" />", from + jpegs.len() - 1)
        }
        Content::Words { pages, from, all } => {
            // Whole pages, for the model to know where to go on.
            let mut left = most;
            let fits = pages.iter().take_while(|page| {
                let long = page.chars().count();
                let fits = long <= left;
                left = left.saturating_sub(long);
                fits
            });
            let shown = fits.count().max(1).min(pages.len());
            let text = pages[..shown].join("\n\n");
            let cut = if shown == 1 { text.char_indices().nth(most).map_or(text.len(), |(i, _)| i) } else { text.len() };
            let part = if extension(Path::new(path)) == "pdf" {
                format!(" pages=\"{all}\" shown=\"{from}-{}\" as=\"text\"", from + shown - 1)
            } else {
                " as=\"ocr\"".to_owned()
            };
            let short = if cut < text.len() { " cut=\"true\"" } else { "" };
            format!("<file path=\"{path}\"{part}{short}>\n{}\n</file>", &text[..cut])
        }
        Content::Pictures { .. } => format!("<picture path=\"{path}\" />"),
        Content::Folder(list) => format!("<folder path=\"{path}\">\n{list}\n</folder>"),
    }
}

fn unread(path: &str, why: &str) -> String {
    format!("<file path=\"{path}\" error=\"{why}\" />")
}

fn extension(path: &Path) -> String {
    path.extension().map_or_else(String::new, |e| e.to_string_lossy().to_lowercase())
}

/// What is in the file, from character (or page) `from` on. `sees`: in pictures, where it is
/// made of them.
fn content(path: &Path, from: usize, sees: bool) -> Result<Content, String> {
    let shut = |e: std::io::Error| format!("打不开：{e}");
    let meta = fs::metadata(path).map_err(shut)?;
    if meta.is_dir() {
        return folder(path).map_err(shut);
    }
    if meta.len() > MAX_BYTES {
        return Err("文件太大了，最多读 50 MB 的".into());
    }
    let kind = extension(path);
    let bytes = fs::read(path).map_err(shut)?;
    if PICTURES.contains(&kind.as_str()) {
        return picture_in(&bytes, sees);
    }
    if kind == "pdf" {
        let from = from.max(1);
        if !sees {
            return pdf_words(&bytes, from);
        }
        let (pages, all) = pictures::pages(&bytes, from, PAGES)?;
        if pages.is_empty() {
            return Err(format!("一共只有 {all} 页"));
        }
        return Ok(Content::Pictures { jpegs: pages.into_iter().map(base64).collect(), from, all });
    }
    let text = match office::text(&kind, &bytes) {
        Some(text) => text?,
        None => decode(&bytes).ok_or(UNREADABLE)?,
    };
    let all = text.chars().count();
    if from > 0 && from >= all {
        return Err(format!("一共只有 {all} 个字"));
    }
    Ok(Content::Text { text: text.chars().skip(from).take(READ_CHARS).collect(), from, all })
}

/// What a picture has to say: itself, or the words in it.
fn picture_in(bytes: &[u8], sees: bool) -> Result<Content, String> {
    if sees {
        return Ok(Content::Pictures { jpegs: vec![base64(pictures::picture(bytes)?)], from: 1, all: 1 });
    }
    let text = pictures::picture_words(bytes)?.ok_or(NO_PICTURES)?;
    let text = if text.is_empty() { "（图里没认出字）".to_owned() } else { text };
    Ok(Content::Words { pages: vec![text], from: 1, all: 1 })
}

fn base64(jpeg: Vec<u8>) -> String {
    base64::engine::general_purpose::STANDARD.encode(jpeg)
}

/// The words on the pages of a PDF from page `from` on.
fn pdf_words(bytes: &[u8], from: usize) -> Result<Content, String> {
    let (pages, all) = pictures::page_words(bytes, from, READ_CHARS, PAGES)?.ok_or(NO_PICTURES)?;
    if pages.is_empty() {
        return Err(format!("一共只有 {all} 页"));
    }
    let head = |n: usize, guessed: bool| format!("# 第 {n} 页{}", if guessed { "（图片里认出来的字）" } else { "" });
    let pages = pages.iter().enumerate().map(|(i, p)| format!("{}\n{}", head(from + i, p.guessed), p.text)).collect();
    Ok(Content::Words { pages, from, all })
}

/// What is in a folder: the folders first, then the files with their sizes, by name.
fn folder(path: &Path) -> std::io::Result<Content> {
    let mut list: Vec<(bool, String, u64)> = fs::read_dir(path)?
        .flatten()
        .map(|e| {
            let meta = e.metadata().ok();
            let file = !meta.as_ref().is_some_and(|m| m.is_dir());
            (file, e.file_name().to_string_lossy().into_owned(), meta.map_or(0, |m| m.len()))
        })
        .collect();
    list.sort_by_key(|(file, name, _)| (*file, name.to_lowercase()));
    let all = list.len();
    let mut lines: Vec<String> = list
        .into_iter()
        .take(ENTRIES)
        .map(|(file, name, size)| if file { format!("{name} ({} KB)", size.div_ceil(1024)) } else { format!("{name}\\") })
        .collect();
    if all > ENTRIES {
        lines.push(format!("……一共 {all} 个，只列了前 {ENTRIES} 个"));
    } else if all == 0 {
        lines.push("（空的）".into());
    }
    Ok(Content::Folder(lines.join("\n")))
}

/// The text in `bytes`: UTF-8, UTF-16 with its mark, or what Chinese Windows wrote before
/// those. None when it isn't text.
fn decode(bytes: &[u8]) -> Option<String> {
    let wide = |unit: fn([u8; 2]) -> u16| {
        let units = bytes[2..].as_chunks::<2>().0.iter().map(|b| unit(*b));
        char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)).collect()
    };
    match bytes {
        [0xff, 0xfe, ..] => return Some(wide(u16::from_le_bytes)),
        [0xfe, 0xff, ..] => return Some(wide(u16::from_be_bytes)),
        _ => {}
    }
    if bytes.iter().take(8192).any(|b| *b == 0) {
        return None;
    }
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(s) => Some(s.to_owned()),
        Err(_) => Some(gb18030(bytes).unwrap_or_else(|| String::from_utf8_lossy(bytes).into_owned())),
    }
}

#[cfg(windows)]
fn gb18030(bytes: &[u8]) -> Option<String> {
    use windows_sys::Win32::Globalization::{MultiByteToWideChar, MB_ERR_INVALID_CHARS};
    const GB18030: u32 = 54936;
    let len = i32::try_from(bytes.len()).ok()?;
    unsafe {
        let n = MultiByteToWideChar(GB18030, MB_ERR_INVALID_CHARS, bytes.as_ptr(), len, std::ptr::null_mut(), 0);
        let mut wide = vec![0u16; usize::try_from(n).ok().filter(|n| *n > 0)?];
        MultiByteToWideChar(GB18030, MB_ERR_INVALID_CHARS, bytes.as_ptr(), len, wide.as_mut_ptr(), n);
        String::from_utf16(&wide).ok()
    }
}

#[cfg(not(windows))]
fn gb18030(_bytes: &[u8]) -> Option<String> {
    None
}

/// The files and folders written out in `text` with their whole path (`D:\a\b.txt`,
/// `~/b.txt`), which may have spaces in it and other words right after it: the longest there
/// is. Not one that stops within a name (the folder of a file that isn't there), not a whole
/// drive, and not one on another computer, where just looking tells it who is asking.
fn paths_in(text: &str) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    for line in text.lines() {
        let mut rest = line;
        while let Some((at, home)) = path_start(rest) {
            let said = &rest[at..];
            let never = |c: char| matches!(c, '<' | '>' | '"' | '|' | '?' | '*' | ':');
            let end = said.char_indices().skip(2).find(|(_, c)| never(*c)).map_or(said.len(), |(i, _)| i);
            let path = longest(&said[..end], home.as_deref());
            rest = &said[path.as_ref().map_or(2, |(_, len)| *len)..];
            if let Some((path, _)) = path.filter(|(p, _)| !found.contains(p)) {
                found.push(path);
                if found.len() == MAX_PATHS {
                    return found;
                }
            }
        }
    }
    found
}

/// Where the next path in `s` starts, and what its "~" stands for, if it has one.
fn path_start(s: &str) -> Option<(usize, Option<PathBuf>)> {
    let b = s.as_bytes();
    (0..b.len().saturating_sub(2)).find_map(|i| {
        if i > 0 && b[i - 1].is_ascii_alphanumeric() {
            return None;
        }
        match (b[i], b[i + 1], b[i + 2]) {
            (drive, b':', b'\\' | b'/') if drive.is_ascii_alphabetic() => Some((i, None)),
            (b'~', b'\\' | b'/', _) => std::env::home_dir().map(|home| (i, Some(home))),
            _ => None,
        }
    })
}

/// The longest start of `said` that is there, as a path, and how much of `said` it is.
fn longest(said: &str, home: Option<&Path>) -> Option<(PathBuf, usize)> {
    let ends = said.char_indices().map(|(i, c)| i + c.len_utf8()).rev().take_while(|end| *end > 2);
    ends.filter(|end| {
        // Not in the middle of a name, as far as can be told.
        let (name, mut after) = (&said[..*end], said[*end..].chars());
        match after.next() {
            Some(c) if name.ends_with(['\\', '/']) => !c.is_alphanumeric(),
            Some('.') => !after.next().is_some_and(|c| c.is_ascii_alphanumeric()),
            Some(c) => !(c.is_ascii_alphanumeric() || matches!(c, '\\' | '/' | '_' | '-')),
            None => true,
        }
    })
    .find_map(|end| {
        // Windows takes a space at the end for nothing.
        let name = said[..end].trim_end();
        let path = match home {
            Some(home) => home.join(name.get(2..)?),
            None => PathBuf::from(name),
        };
        // A drive on its own has no name.
        (path.file_name().is_some() && path.exists()).then_some((path, end))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of the test's own, gone with it.
    struct Dir(PathBuf);

    impl Dir {
        fn new(name: &str) -> Dir {
            let dir = std::env::temp_dir().join(format!("clawd-files-{name}-{}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            Dir(dir)
        }

        fn file(&self, name: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
            let path = self.0.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, bytes).unwrap();
            path
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn text_is_read_however_it_was_written() {
        assert_eq!(decode("你好".as_bytes()).unwrap(), "你好");
        assert_eq!(decode(b"\xef\xbb\xbfhi").unwrap(), "hi");
        assert_eq!(decode(b"\xff\xfe\x60\x4f\x7d\x59").unwrap(), "你好");
        assert_eq!(decode(b"\xfe\xff\x4f\x60\x59\x7d").unwrap(), "你好");
        assert_eq!(decode(b""), Some(String::new()));
        assert_eq!(decode(b"MZ\x90\0\x03"), None);
        #[cfg(windows)]
        assert_eq!(decode(b"\xc4\xe3\xba\xc3").unwrap(), "你好");
    }

    #[test]
    fn only_what_the_user_gave_can_be_read() {
        let _alone = crate::ai::tests::ONE_AT_A_TIME.locked();
        let dir = Dir::new("given");
        let long = dir.file("长文.txt", "字".repeat(READ_CHARS + 5));
        let inside = dir.file("项目/src/a.rs", "fn main() {}");
        let other = dir.file("别的.txt", "秘密");
        let chat = 7;
        let said = |p: &Path| p.to_string_lossy().into_owned();
        let shown = attach(chat, &long);
        assert_eq!((shown.name.as_str(), shown.kind, shown.error.is_none()), ("长文.txt", "text", true));
        // With the message goes as much as there is room for, and what part that is.
        let (text, pictures) = beside(&[shown.id], true);
        assert!(text.contains(&format!("chars=\"{}\" shown=\"0-{READ_CHARS}\"", READ_CHARS + 5)) && pictures.is_empty());
        // On from there, and no further than it goes.
        let on = read(chat, &said(&long), READ_CHARS, true).ok().unwrap();
        assert!(tell("x", &on, READ_CHARS).ends_with("\n字字字字字\n</file>"));
        assert!(read(chat, &said(&long), READ_CHARS + 5, true).is_err());
        // Less of it once the chat is too long for the model, as long as that helps.
        assert!(less(&[&[shown.id]]) && beside(&[shown.id], true).0.contains("shown=\"0-10000\""));
        assert!(less(&[&[shown.id]]) && !less(&[&[shown.id]]));
        // Not given; in a folder that was; by way of one that was; in another chat.
        assert!(read(chat, &said(&other), 0, true).is_err());
        let folder = attach(chat, &dir.0.join("项目"));
        assert!(folder.kind == "folder" && beside(&[folder.id], true).0.contains("src\\"));
        assert!(read(chat, &said(&inside), 0, true).is_ok());
        assert!(read(chat, &said(&dir.0.join("项目/../别的.txt")), 0, true).is_err());
        assert!(read(chat + 1, &said(&long), 0, true).is_err());
        // One that isn't text says so.
        let bad = attach(chat, &dir.file("a.bin", b"\0\x01"));
        assert!(bad.kind.is_empty() && bad.error.as_deref() == Some(UNREADABLE));
        assert!(beside(&[bad.id], true).0.contains("error=\""));
        // Another chat starts with none.
        attach(chat + 1, &other);
        assert!(read(chat, &said(&long), 0, true).is_err() && beside(&[shown.id], true).0.is_empty());
    }

    #[test]
    #[cfg(windows)]
    fn paths_are_found_among_the_words() {
        let dir = Dir::new("said");
        let (a, b) = (dir.file("笔记 一.txt", "a"), dir.file("b.txt", "b"));
        let (a, b, d) = (a.to_string_lossy(), b.to_string_lossy(), dir.0.to_string_lossy());
        let of = |s: &str| paths_in(s).iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>();
        assert_eq!(of(&format!("看看{a}讲了啥")), [a.as_ref()]);
        assert_eq!(of(&format!("比较 \"{a}\" 和 {b}，{b}。")), [a.as_ref(), b.as_ref()]);
        assert_eq!(of(&format!("{} 里有什么", b.replace('\\', "/"))), [b.replace('\\', "/")]);
        assert_eq!(of(&format!("{d}这个文件夹")), [d.as_ref()]);
        // A file that isn't there isn't its folder, nor is a drive or a link one to read.
        assert!(of(&format!("{d}\\没有.txt 和 {b}.bak")).is_empty());
        assert!(of("C:\\ 盘满了，https://example.com/a 和 \\\\server\\share\\a.txt").is_empty());
    }

    #[test]
    fn a_folder_lists_its_folders_first() {
        let dir = Dir::new("list");
        dir.file("a.txt", "12");
        dir.file("z/b.txt", "");
        assert!(matches!(content(&dir.0, 0, true), Ok(Content::Folder(list)) if list == "z\\\na.txt (1 KB)"));
        assert!(matches!(content(&dir.0.join("没有.txt"), 0, true), Err(e) if e.starts_with("打不开")));
    }

    #[test]
    fn only_whole_pages_are_told() {
        let pages = |pages: &[&str]| Content::Words { pages: pages.iter().map(|p| p.to_string()).collect(), from: 3, all: 9 };
        let three = pages(&["一一一", "二二二", "三三三"]);
        assert_eq!(tell("a.pdf", &three, 7), "<file path=\"a.pdf\" pages=\"9\" shown=\"3-4\" as=\"text\">\n一一一\n\n二二二\n</file>");
        assert!(tell("a.pdf", &three, 9).contains("shown=\"3-5\""));
        // Only where there is no other way is a page cut.
        let cut = tell("a.pdf", &three, 2);
        assert!(cut.contains("shown=\"3-3\" as=\"text\" cut=\"true\">\n一一\n<"), "{cut}");
        assert_eq!(tell("a.png", &pages(&["字"]), 9), "<file path=\"a.png\" as=\"ocr\">\n字\n</file>");
    }

    #[cfg(windows)]
    #[test]
    fn a_pasted_picture_is_given_but_is_no_path() {
        let _alone = crate::ai::tests::ONE_AT_A_TIME.locked();
        // A 24-bit BMP of one black pixel.
        let mut bmp = b"BM".to_vec();
        for n in [58u32, 0, 54, 40, 1, 1, 1 | 24 << 16, 0, 4, 0, 0, 0, 0] {
            bmp.extend(n.to_le_bytes());
        }
        bmp.resize(58, 0);
        let (first, second) = (paste(77, bmp.clone()), paste(77, bmp));
        assert!(first.kind == "picture" && first.error.is_none() && first.path != second.path);
        let (told, pictures) = beside(&[first.id, second.id], true);
        assert!(told.contains(&format!("<picture path=\"{}\" />", second.path)) && pictures.len() == 2);
        assert!(read(77, &first.path, 0, true).is_err());
        assert!(!paste(77, b"nothing".to_vec()).error.unwrap().is_empty());
        close(77);
    }
}
