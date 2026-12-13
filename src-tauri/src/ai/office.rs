//! The words in Word, Excel and PowerPoint files (.docx, .xlsx, .pptx): a zip of XML each, of
//! which only the text is taken, with a line for each paragraph or row.

use miniz_oxide::inflate::decompress_to_vec_with_limit;

/// One file of the zip unpacked, at most.
const MAX_PART: usize = 64 * 1024 * 1024;
/// Cells left empty before one that isn't, at most, kept as tabs.
const MAX_GAP: usize = 100;
const BROKEN: &str = "这个文件打不开，可能坏了或者加了密";

/// The text of a file with extension `kind`; None when it isn't one of these.
pub fn text(kind: &str, bytes: &[u8]) -> Option<Result<String, String>> {
    let read = match kind {
        "docx" | "docm" => word,
        "xlsx" | "xlsm" => sheets,
        "pptx" | "pptm" => slides,
        _ => return None,
    };
    Some(Zip::new(bytes).and_then(|zip| read(&zip)).ok_or_else(|| BROKEN.into()))
}

fn word(zip: &Zip) -> Option<String> {
    Some(paragraphs(&zip.part("word/document.xml")?))
}

fn slides(zip: &Zip) -> Option<String> {
    let all: Vec<String> =
        zip.numbered("ppt/slides/slide").into_iter().map(|(n, xml)| format!("# 第 {n} 页\n{}", paragraphs(&xml))).collect();
    (!all.is_empty()).then(|| all.join("\n\n"))
}

fn sheets(zip: &Zip) -> Option<String> {
    // The words in cells, kept apart from the sheets, which have their numbers.
    let mut shared: Vec<String> = Vec::new();
    for tag in tags(&zip.part("xl/sharedStrings.xml").unwrap_or_default()) {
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
    let all: Vec<String> =
        zip.numbered("xl/worksheets/sheet").into_iter().map(|(n, xml)| format!("# 工作表 {n}\n{}", rows(&xml, &shared))).collect();
    (!all.is_empty()).then(|| all.join("\n\n"))
}

/// A sheet's rows as lines, with tabs between their cells.
fn rows(xml: &str, shared: &[String]) -> String {
    let mut out = String::new();
    // What the cell holds ("s": the number of one of `shared`), its column, and the column
    // the line has got to; the first is 1.
    let (mut kind, mut column, mut at) = ("", 1, 1);
    for tag in tags(xml) {
        match (tag.name, tag.closes) {
            ("row", false) => at = 1,
            ("row", true) => out.push('\n'),
            ("c", false) => {
                kind = tag.attribute("t");
                let letters = tag.attribute("r").bytes().take_while(u8::is_ascii_alphabetic).take(3);
                column = letters.fold(0, |n, b| n * 26 + (b & 31) as usize).max(1);
            }
            // Its value, or the words in it; how it was worked out ("f") is left out.
            ("v" | "t", false) => {
                let gap = column.saturating_sub(at).min(MAX_GAP);
                out.extend(std::iter::repeat_n('\t', gap));
                at = at.max(column);
                let said = plain(tag.text);
                match kind {
                    "s" => out.push_str(said.trim().parse().ok().and_then(|i: usize| shared.get(i)).map_or("", String::as_str)),
                    _ => out.push_str(&said),
                }
            }
            _ => {}
        }
    }
    out.trim_end().to_owned()
}

/// What is written in a document, a line for each paragraph.
fn paragraphs(xml: &str) -> String {
    let mut out = String::new();
    for tag in tags(xml) {
        match (tag.name, tag.closes) {
            ("t", false) => out.push_str(&plain(tag.text)),
            ("tab", false) => out.push('\t'),
            ("p", true) | ("br" | "cr", false) => out.push('\n'),
            _ => {}
        }
    }
    out.trim_end().to_owned()
}

/// A tag of the XML, its name without its namespace, and the text right after it.
struct Tag<'a> {
    name: &'a str,
    closes: bool,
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
        let (name, attributes) = tag.split_once(char::is_whitespace).unwrap_or((tag, ""));
        let bare = name.trim_start_matches('/').trim_end_matches('/');
        Some(Tag { name: bare.rsplit(':').next().unwrap_or(bare), closes: name.starts_with('/'), attributes, text })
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
        Some(Zip { bytes, files })
    }

    fn part(&self, name: &str) -> Option<String> {
        let Entry { how, at, len, .. } = *self.files.iter().find(|f| f.name == name)?;
        // Its name is written again before it, with something of its own after that.
        let start = at + 30 + half(self.bytes, at + 26)? + half(self.bytes, at + 28)?;
        let packed = self.bytes.get(start..start.checked_add(len)?)?;
        let bytes = match how {
            0 => packed.to_vec(),
            8 => decompress_to_vec_with_limit(packed, MAX_PART).ok()?,
            _ => return None,
        };
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// The files called `start`, a number and ".xml", in the order of their numbers.
    fn numbered(&self, start: &str) -> Vec<(u32, String)> {
        let number = |f: &Entry| f.name.strip_prefix(start)?.strip_suffix(".xml")?.parse().ok();
        let mut all: Vec<u32> = self.files.iter().filter_map(number).collect();
        all.sort_unstable();
        all.into_iter().filter_map(|n| Some((n, self.part(&format!("{start}{n}.xml"))?))).collect()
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
    }
}
