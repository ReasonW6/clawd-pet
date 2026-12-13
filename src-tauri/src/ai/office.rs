//! The words in Word, Excel and PowerPoint files (.docx, .xlsx, .pptx): a zip of XML each, of
//! which only the text is taken, with a line for each paragraph or row.

use miniz_oxide::inflate::decompress_to_vec_with_limit;
use std::cell::Cell;

/// One file of the zip unpacked, at most, and all of them together: a small zip can unpack to
/// far more than that (a "zip bomb").
const MAX_PART: usize = 64 * 1024 * 1024;
const MAX_UNPACKED: usize = 128 * 1024 * 1024;
/// Text taken out of a file, in bytes, at most: more than anyone reads through with the tool.
/// Checked as it is put together, since a few words a sheet points to many times are many.
const MAX_TEXT: usize = 2_000_000;
/// Cells left empty before one that isn't, at most, kept as tabs.
const MAX_GAP: usize = 100;
const BROKEN: &str = "这个文件打不开，可能坏了或者加了密";
const TOO_BIG: &str = "这个文件解开以后太大了，读不了";
/// Put after text that stops short of the end of the file.
const CUT: &str = "\n……（后面太长，没有读）";

/// The text of a file with extension `kind`; None when it isn't one of these.
pub fn text(kind: &str, bytes: &[u8]) -> Option<Result<String, String>> {
    let read = match kind {
        "docx" | "docm" => word,
        "xlsx" | "xlsm" => sheets,
        "pptx" | "pptm" => slides,
        _ => return None,
    };
    let Some(zip) = Zip::new(bytes) else { return Some(Err(BROKEN.into())) };
    Some(match read(&zip) {
        Some(text) if zip.over.get() => Ok(text + CUT),
        Some(text) => Ok(text),
        None if zip.over.get() => Err(TOO_BIG.into()),
        None => Err(BROKEN.into()),
    })
}

fn word(zip: &Zip) -> Option<String> {
    let mut out = Text::new(MAX_TEXT);
    paragraphs(&zip.part("word/document.xml")?, &mut out);
    zip.over.set(zip.over.get() || out.cut);
    Some(out.done())
}

fn slides(zip: &Zip) -> Option<String> {
    zip.each("ppt/slides/slide", |n, xml, out| {
        out.push(&format!("# 第 {n} 页\n"));
        paragraphs(xml, out);
    })
}

fn sheets(zip: &Zip) -> Option<String> {
    // The words in cells, kept apart from the sheets, which have their numbers.
    let mut shared: Vec<String> = Vec::new();
    for tag in visible(tags(&zip.part("xl/sharedStrings.xml").unwrap_or_default())) {
        match (tag.name, tag.closes) {
            ("si", false) => shared.push(String::new()),
            ("t", false) => {
                if let Some(s) = shared.last_mut() {
                    s.push_str(&plain(tag.text));
                }
            }
            _ => {}
        }
    }
    zip.each("xl/worksheets/sheet", |n, xml, out| {
        out.push(&format!("# 工作表 {n}\n"));
        rows(xml, &shared, out);
    })
}

/// Text put together, no longer than the room it was given; what doesn't fit is left out.
struct Text {
    out: String,
    room: usize,
    /// Whether something was left out.
    cut: bool,
}

impl Text {
    fn new(room: usize) -> Text {
        Text { out: String::new(), room, cut: false }
    }

    fn push(&mut self, s: &str) {
        let fits = self.room.saturating_sub(self.out.len());
        if s.len() <= fits {
            self.out.push_str(s);
            return;
        }
        let end = (0..=fits).rev().find(|&i| s.is_char_boundary(i)).unwrap_or(0);
        self.out.push_str(&s[..end]);
        self.cut = true;
    }

    /// The text, without what is blank at its end.
    fn done(mut self) -> String {
        self.out.truncate(self.out.trim_end().len());
        self.out
    }
}

/// A sheet's rows as lines, with tabs between their cells.
fn rows(xml: &str, shared: &[String], out: &mut Text) {
    // What the cell holds ("s": the number of one of `shared`), its column, and the column
    // the line has got to; the first is 1. A cell that doesn't say its column is the one after
    // the cell before it.
    let (mut kind, mut column, mut at) = ("", 0, 1);
    for tag in visible(tags(xml)) {
        if out.cut {
            return;
        }
        match (tag.name, tag.closes) {
            ("row", false) => (at, column) = (1, 0),
            ("row", true) => out.push("\n"),
            ("c", false) => {
                kind = tag.attribute("t");
                let letters = tag.attribute("r").bytes().take_while(u8::is_ascii_alphabetic).take(3);
                column = match letters.fold(0, |n, b| n * 26 + (b & 31) as usize) {
                    0 => column + 1,
                    n => n,
                };
            }
            // Its value, or the words in it; how it was worked out ("f") is left out.
            ("v" | "t", false) => {
                let gap = column.saturating_sub(at).min(MAX_GAP);
                out.push(&"\t".repeat(gap));
                at = at.max(column);
                let said = plain(tag.text);
                match kind {
                    "s" => out.push(said.trim().parse().ok().and_then(|i: usize| shared.get(i)).map_or("", String::as_str)),
                    _ => out.push(&said),
                }
            }
            _ => {}
        }
    }
}

/// What is written in a document, a line for each paragraph.
fn paragraphs(xml: &str, out: &mut Text) {
    for tag in visible(tags(xml)) {
        if out.cut {
            return;
        }
        match (tag.name, tag.closes) {
            ("t", false) => out.push(&plain(tag.text)),
            ("tab", false) => out.push("\t"),
            ("p", true) | ("br" | "cr", false) => out.push("\n"),
            // An empty paragraph, written as one tag.
            ("p", false) if tag.empty => out.push("\n"),
            _ => {}
        }
    }
}

/// What is in these isn't part of the text: how to read the words above them (`rPh` in a
/// sheet, `rt` of ruby in a document), where tab stops are (`tabs`, whose `tab`s are no tabs),
/// and the same again for programs that can't show the way it is drawn (`Fallback`).
const UNSEEN: &[&str] = &["rPh", "rt", "tabs", "Fallback"];

/// The tags not inside one of `UNSEEN`.
fn visible<'a>(tags: impl Iterator<Item = Tag<'a>>) -> impl Iterator<Item = Tag<'a>> {
    let mut within = 0usize;
    tags.filter(move |tag| {
        if UNSEEN.contains(&tag.name) && !tag.empty {
            if tag.closes {
                within = within.saturating_sub(1);
            } else {
                within += 1;
            }
            return false;
        }
        within == 0
    })
}

/// A tag of the XML, its name without its namespace, and the text right after it.
struct Tag<'a> {
    name: &'a str,
    closes: bool,
    /// Opens and closes at once (`<w:p/>`).
    empty: bool,
    attributes: &'a str,
    text: &'a str,
}

impl<'a> Tag<'a> {
    fn attribute(&self, name: &str) -> &'a str {
        let mut rest = self.attributes;
        while let Some((key, after)) = rest.split_once("=\"") {
            let (value, next) = after.split_once('"').unwrap_or((after, ""));
            if key.trim() == name {
                return value;
            }
            rest = next;
        }
        ""
    }
}

fn tags(xml: &str) -> impl Iterator<Item = Tag<'_>> {
    xml.split('<').skip(1).filter_map(|piece| {
        let (tag, text) = piece.split_once('>')?;
        let empty = tag.ends_with('/');
        let (name, attributes) = tag.split_once(char::is_whitespace).unwrap_or((tag, ""));
        let bare = name.trim_start_matches('/').trim_end_matches('/');
        Some(Tag { name: bare.rsplit(':').next().unwrap_or(bare), closes: name.starts_with('/'), empty, attributes, text })
    })
}

/// `text` with what XML writes another way as it is.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('&') {
        out.push_str(before);
        let Some((code, next)) = after.split_once(';') else {
            rest = after;
            break;
        };
        let number = |s: &str| s.strip_prefix('x').map_or_else(|| s.parse().ok(), |hex| u32::from_str_radix(hex, 16).ok());
        match code {
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "amp" => out.push('&'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            _ => out.extend(code.strip_prefix('#').and_then(number).and_then(char::from_u32)),
        }
        rest = next;
    }
    out.push_str(rest);
    out
}

/// A file in a zip: its name, how it is packed, and where it starts and how long it is, packed.
struct Entry<'a> {
    name: &'a str,
    how: u16,
    at: usize,
    len: usize,
}

/// A zip, read by the list at its end.
struct Zip<'a> {
    bytes: &'a [u8],
    files: Vec<Entry<'a>>,
    /// How much more may be unpacked, and whether something was left packed for want of it.
    left: Cell<usize>,
    over: Cell<bool>,
}

fn half(bytes: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(bytes.get(at..at.checked_add(2)?)?.try_into().ok()?) as usize)
}

fn whole(bytes: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(bytes.get(at..at.checked_add(4)?)?.try_into().ok()?) as usize)
}

impl<'a> Zip<'a> {
    fn new(bytes: &'a [u8]) -> Option<Zip<'a>> {
        // The end may have a comment after it.
        let from = bytes.len().saturating_sub(22 + 65535);
        let end = from + bytes[from..].windows(4).rposition(|w| w == b"PK\x05\x06")?;
        let mut at = whole(bytes, end + 16)?;
        let mut files = Vec::new();
        for _ in 0..half(bytes, end + 10)? {
            if bytes.get(at..at + 4)? != b"PK\x01\x02" {
                return None;
            }
            let (name, extra, comment) = (half(bytes, at + 28)?, half(bytes, at + 30)?, half(bytes, at + 32)?);
            files.push(Entry {
                name: std::str::from_utf8(bytes.get(at + 46..at + 46 + name)?).unwrap_or(""),
                how: half(bytes, at + 10)? as u16,
                at: whole(bytes, at + 42)?,
                len: whole(bytes, at + 20)?,
            });
            at += 46 + name + extra + comment;
        }
        Some(Zip { bytes, files, left: Cell::new(MAX_UNPACKED), over: Cell::new(false) })
    }

    /// The file `name` unpacked, as long as there is room for it.
    fn part(&self, name: &str) -> Option<String> {
        let Entry { how, at, len, .. } = *self.files.iter().find(|f| f.name == name)?;
        // Its name is written again before it, with something of its own after that.
        let start = at + 30 + half(self.bytes, at + 26)? + half(self.bytes, at + 28)?;
        let packed = self.bytes.get(start..start.checked_add(len)?)?;
        let room = MAX_PART.min(self.left.get());
        let bytes = match how {
            0 if packed.len() <= room => packed.to_vec(),
            8 => match decompress_to_vec_with_limit(packed, room) {
                Ok(bytes) => bytes,
                Err(e) => {
                    self.over.set(self.over.get() || e.status == miniz_oxide::inflate::TINFLStatus::HasMoreOutput);
                    return None;
                }
            },
            0 => {
                self.over.set(true);
                return None;
            }
            _ => return None,
        };
        self.left.set(self.left.get() - bytes.len());
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// The text of the files called `start`, a number and ".xml", put by `say` with each
    /// number into the room left, in the order of the numbers; each number once. Until it is
    /// long enough, or there is no more room to unpack them.
    fn each(&self, start: &str, say: impl Fn(u32, &str, &mut Text)) -> Option<String> {
        let number = |f: &Entry<'a>| Some((f.name.strip_prefix(start)?.strip_suffix(".xml")?.parse::<u32>().ok()?, f.name));
        let mut all: Vec<(u32, &str)> = self.files.iter().filter_map(number).collect();
        // The first in the file of those with one number, whatever the name sorts as.
        all.sort_by_key(|(n, _)| *n);
        all.dedup_by_key(|(n, _)| *n);
        let mut out: Vec<String> = Vec::new();
        let mut long = 0;
        for (n, name) in all {
            if long >= MAX_TEXT {
                self.over.set(true);
                break;
            }
            let Some(xml) = self.part(name) else { continue };
            let mut text = Text::new(MAX_TEXT - long);
            say(n, &xml, &mut text);
            self.over.set(self.over.get() || text.cut);
            // Once one is cut short, none after it: the blank its end loses doesn't make room.
            if text.cut {
                out.push(text.done());
                break;
            }
            let text = text.done();
            // With the blank line before the next.
            long += text.len() + 2;
            out.push(text);
        }
        (!out.is_empty()).then(|| out.join("\n\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A zip with these files in it, the first packed, the second as it is, and so on.
    fn zip(files: &[(&str, &str)]) -> Vec<u8> {
        let (mut out, mut list) = (Vec::new(), Vec::new());
        for (i, (name, text)) in files.iter().enumerate() {
            let (how, data) = match i % 2 {
                0 => (8u16, miniz_oxide::deflate::compress_to_vec(text.as_bytes(), 6)),
                _ => (0, text.as_bytes().to_vec()),
            };
            let at = out.len() as u32;
            // How it is packed, no time or checksum, both sizes, and how long its name is.
            let mut about = how.to_le_bytes().to_vec();
            about.extend([0; 8]);
            about.extend((data.len() as u32).to_le_bytes());
            about.extend((text.len() as u32).to_le_bytes());
            about.extend((name.len() as u16).to_le_bytes());
            for (into, start, gap) in [(&mut out, &b"PK\x03\x04\x14\0\0\0"[..], 2), (&mut list, b"PK\x01\x02\x14\0\x14\0\0\0", 12)] {
                into.extend(start);
                into.extend(&about);
                into.extend(vec![0; gap]);
            }
            out.extend(name.as_bytes());
            out.extend(&data);
            list.extend(at.to_le_bytes());
            list.extend(name.as_bytes());
        }
        let at = out.len() as u32;
        out.extend(&list);
        out.extend(b"PK\x05\x06\0\0\0\0");
        out.extend((files.len() as u16).to_le_bytes().repeat(2));
        out.extend((list.len() as u32).to_le_bytes());
        out.extend(at.to_le_bytes());
        out.extend([0; 2]);
        out
    }

    #[test]
    fn words_come_out_of_a_document() {
        let xml = concat!(
            r#"<?xml version="1.0"?><w:document><w:body><w:p><w:pPr><w:pStyle w:val="1"/></w:pPr><w:r><w:t>标题 &amp; 一</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:t xml:space="preserve">甲 </w:t><w:tab/><w:t>乙&#x21;</w:t></w:r></w:p></w:body></w:document>"#
        );
        let doc = zip(&[("word/document.xml", xml)]);
        assert_eq!(text("docx", &doc).unwrap().unwrap(), "标题 & 一\n甲 \t乙!");
        assert!(text("docx", b"not a zip").unwrap().is_err() && text("docx", &doc[..40]).unwrap().is_err());
        assert!(text("txt", b"hi").is_none());
    }

    #[test]
    fn cells_stay_in_their_columns() {
        let strings = "<sst><si><t>名字</t></si><si><r><t>小</t></r><r><t>明</t></r></si></sst>";
        let sheet = concat!(
            r#"<worksheet><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="C1"><f>1+2.5</f><v>3.5</v></c></row>"#,
            r#"<row r="2"><c r="B2" t="s"><v>1</v></c><c r="C2" t="inlineStr"><is><t>写的</t></is></c></row></sheetData></worksheet>"#
        );
        let book = zip(&[("xl/sharedStrings.xml", strings), ("xl/worksheets/sheet1.xml", sheet)]);
        assert_eq!(text("xlsx", &book).unwrap().unwrap(), "# 工作表 1\n名字\t\t3.5\n\t小明\t写的");
    }

    #[test]
    fn slides_come_in_order() {
        let slide = |s: &str| format!("<p:sld><a:p><a:r><a:t>{s}</a:t></a:r></a:p></p:sld>");
        let (a, b, j) = (slide("一"), slide("二"), slide("十"));
        let show = zip(&[("ppt/slides/slide10.xml", &j), ("ppt/slides/slide2.xml", &b), ("ppt/slides/slide1.xml", &a)]);
        assert_eq!(text("pptx", &show).unwrap().unwrap(), "# 第 1 页\n一\n\n# 第 2 页\n二\n\n# 第 10 页\n十");
        // A number written two ways is one slide.
        let twice = zip(&[("ppt/slides/slide1.xml", &a), ("ppt/slides/slide01.xml", &b)]);
        assert_eq!(text("pptx", &twice).unwrap().unwrap(), "# 第 1 页\n一");
    }

    #[test]
    fn what_is_not_part_of_the_text_is_left_out() {
        let doc = concat!(
            r#"<w:document><w:p><w:pPr><w:tabs><w:tab w:val="left" w:pos="720"/></w:tabs></w:pPr><w:r><w:t>甲</w:t></w:r></w:p><w:p/>"#,
            r#"<w:p><w:ruby><w:rt><w:r><w:t>hàn</w:t></w:r></w:rt><w:rubyBase><w:r><w:t>汉</w:t></w:r></w:rubyBase></w:ruby></w:p>"#,
            r#"<w:p><mc:AlternateContent><mc:Choice><w:t>框</w:t></mc:Choice><mc:Fallback><w:t>框</w:t></mc:Fallback></mc:AlternateContent></w:p></w:document>"#
        );
        assert_eq!(text("docx", &zip(&[("word/document.xml", doc)])).unwrap().unwrap(), "甲\n\n汉\n框");
        let strings = "<sst><si><t>漢字</t><rPh sb=\"0\" eb=\"2\"><t>カンジ</t></rPh></si></sst>";
        let sheet =
            r#"<worksheet><sheetData><row><c t="s"><v>0</v></c><c><v>2</v></c><c r="E1"><v>5</v></c></row></sheetData></worksheet>"#;
        let book = zip(&[("xl/sharedStrings.xml", strings), ("xl/worksheets/sheet1.xml", sheet)]);
        assert_eq!(text("xlsx", &book).unwrap().unwrap(), "# 工作表 1\n漢字\t2\t\t\t5");
    }

    #[test]
    fn a_file_that_unpacks_to_too_much_is_read_only_so_far() {
        // Each sheet small packed, big unpacked: together more than may be unpacked.
        let big = format!("<worksheet><sheetData><row><c><v>1</v></c></row></sheetData>{}</worksheet>", " ".repeat(MAX_PART - 100));
        let names: Vec<String> = (1..=3).map(|n| format!("xl/worksheets/sheet{n}.xml")).collect();
        let files: Vec<(&str, &str)> = names.iter().map(|n| (n.as_str(), big.as_str())).collect();
        // Packed, every one of them.
        let packed: Vec<(&str, &str)> = files.iter().flat_map(|f| [*f, ("skip", "")]).collect();
        let read = text("xlsx", &zip(&packed)).unwrap().unwrap();
        assert!(read.starts_with("# 工作表 1\n1\n\n# 工作表 2\n1") && read.ends_with(CUT) && !read.contains("工作表 3"), "{read}");
        // Nothing at all: too big, not broken.
        let one = format!("<w:document>{}</w:document>", " ".repeat(MAX_PART + 1));
        assert_eq!(text("docx", &zip(&[("word/document.xml", &one)])).unwrap(), Err(TOO_BIG.into()));
    }

    #[test]
    fn words_a_sheet_points_to_many_times_stop_where_the_text_does() {
        // A long string, and more cells pointing to it than there is room for.
        let strings = format!("<sst><si><t>{}</t></si></sst>", "字".repeat(100_000));
        let cell = r#"<c t="s"><v>0</v></c>"#;
        let sheet = format!("<worksheet><sheetData><row>{}</row></sheetData></worksheet>", cell.repeat(1000));
        let book = zip(&[("xl/sharedStrings.xml", &strings), ("xl/worksheets/sheet1.xml", &sheet), ("xl/worksheets/sheet2.xml", &sheet)]);
        let read = text("xlsx", &book).unwrap().unwrap();
        assert!(read.ends_with(CUT) && read.len() <= MAX_TEXT + CUT.len() && !read.contains("工作表 2"), "{}", read.len());
        // Cut where the cells have gaps between them, which the end loses: still the last one.
        // (Rows of 50 + 100 tabs + 2: with its heading, the first sheet stops among the tabs.)
        let row = format!("<row><c r=\"A1\"><v>{}</v></c><c r=\"CW1\"><v>x</v></c></row>", "x".repeat(50));
        let wide = format!("<worksheet><sheetData>{}</sheetData></worksheet>", row.repeat(MAX_TEXT / 100));
        let small = r#"<worksheet><sheetData><row><c><v>SHEET2DATA</v></c></row></sheetData></worksheet>"#;
        let book = zip(&[("xl/worksheets/sheet1.xml", &wide), ("xl/worksheets/sheet2.xml", small)]);
        let read = text("xlsx", &book).unwrap().unwrap();
        assert!(read.ends_with(CUT) && !read.contains("工作表 2"), "{}", &read[read.len() - 60..]);
        // A cut in the middle of a character leaves the whole of it out.
        let mut out = Text::new(4);
        out.push("一二");
        assert!(out.cut && out.done() == "一");
    }
}
