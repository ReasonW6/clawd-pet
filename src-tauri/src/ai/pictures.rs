//! Pictures and PDF pages the user gives the chat, as the JPEGs that go to the model: decoded
//! and drawn by Windows itself, and no bigger than a model looks at. For a model that takes no
//! pictures, the words in them: Windows can take the text out of a PDF, and recognise what is
//! only drawn.

#[cfg(windows)]
pub use imp::{page_words, pages, picture, picture_words, serve_written, SERVE_WRITTEN};

/// The words on a page of a PDF.
pub struct Page {
    pub text: String,
    /// They were recognised, which gets some wrong.
    pub guessed: bool,
}

#[cfg(windows)]
mod imp {
    use super::Page;
    use crate::lock::Locked;
    use crate::log::OrLog;
    use crate::screen::{fit, jpeg};
    use windows::core::{Interface, GUID, PWSTR};
    use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
    use windows::Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapInterpolationMode, BitmapPixelFormat, BitmapTransform, ColorManagementMode,
        ExifOrientationMode, SoftwareBitmap,
    };
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
    use windows::Win32::Foundation::E_FAIL;
    use windows::Win32::Storage::IndexServer::{IFilter, CHUNK_TEXT, FILTER_S_LAST_TEXT, STAT_CHUNK};
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER, STGM_READ};
    use windows::Win32::UI::Shell::{PropertiesSystem::IInitializeWithStream, SHCreateMemStream};

    /// A page of a PDF is drawn this much bigger than on paper at most: there is nothing to
    /// lose in that, as there is with a picture.
    const MAGNIFY: f64 = 4.0;

    /// How much bigger than it is a picture (or a page than on paper) is made for its words to
    /// be recognised: small print is missed otherwise. And the longest edge (px) that may give.
    const READ_AT: f64 = 3.0;
    const READ_EDGE: f64 = 3600.0;

    /// What Windows' own search reads PDFs with ("Reader Search Handler", Windows.Data.Pdf.dll).
    const PDF_FILTER: GUID = GUID::from_u128(0x6c337b26_3e38_4f98_813b_fba18bab64f5);

    /// Run with this, the pet only takes the text out of the PDF given it (`serve_written`).
    pub const SERVE_WRITTEN: &str = "--pdf-text";

    /// BGRA pixels, and how wide and high.
    type Pixels = (Vec<u8>, i32, i32);

    const BAD_PICTURE: &str = "这张图打不开，可能坏了，或者系统不认识这种格式";
    const BAD_PDF: &str = "这个 PDF 打不开，可能坏了或者加了密";

    pub fn picture(bytes: &[u8]) -> Result<Vec<u8>, String> {
        let (bgra, w, h) = stream(bytes).and_then(|s| decode(&s)).map_err(|e| failed("a picture", e, BAD_PICTURE))?;
        jpeg(&bgra, w, h)
    }

    /// At most `most` pages of a PDF from page `from` (the first is 1) on, and how many it has.
    pub fn pages(bytes: &[u8], from: usize, most: usize) -> Result<(Vec<Vec<u8>>, usize), String> {
        let (drawn, all) = open(bytes)
            .and_then(|pdf| {
                let all = pdf.PageCount()? as usize;
                let drawn = (from - 1..all).take(most).map(|n| decode(&draw(&pdf, n, |w, h| fit(w, h, MAGNIFY))?));
                Ok((drawn.collect::<windows::core::Result<Vec<Pixels>>>()?, all))
            })
            .map_err(|e| failed("a PDF", e, BAD_PDF))?;
        let jpegs = drawn.iter().map(|(bgra, w, h)| jpeg(bgra, *w, *h)).collect::<Result<_, _>>()?;
        Ok((jpegs, all))
    }

    /// The words in a picture; None where Windows has no recognition for the user's languages.
    pub fn picture_words(bytes: &[u8]) -> Result<Option<String>, String> {
        let Ok(reader) = OcrEngine::TryCreateFromUserProfileLanguages() else { return Ok(None) };
        stream(bytes).and_then(|s| recognise(&reader, &s, READ_AT)).map(Some).map_err(|e| failed("the words in a picture", e, BAD_PICTURE))
    }

    /// The words on the pages of a PDF from page `from` (the first is 1) on, and how many it has:
    /// as many pages as come to `room` characters, and no more than `most` to be recognised,
    /// which is slow. None if they all need that and there is no recognition (as above).
    pub fn page_words(bytes: &[u8], from: usize, room: usize, most: usize) -> Result<Option<(Vec<Page>, usize)>, String> {
        words_on(bytes, from, room, most).map_err(|e| failed("the words in a PDF", e, BAD_PDF))
    }

    fn words_on(bytes: &[u8], from: usize, room: usize, most: usize) -> windows::core::Result<Option<(Vec<Page>, usize)>> {
        let pdf = open(bytes)?;
        let all = pdf.PageCount()? as usize;
        let mut written = written(bytes);
        // One piece a page; were it not so, there would be no telling whose the words are.
        if written.len() != all {
            written.clear();
        }
        let reader = OcrEngine::TryCreateFromUserProfileLanguages().ok();
        let (mut pages, mut long, mut drawn) = (Vec::new(), 0, 0);
        for n in from - 1..all {
            let page = match (written.get(n).map(|text| text.trim()), &reader) {
                (Some(text), _) if !text.is_empty() => Page { text: text.to_owned(), guessed: false },
                _ if drawn == most => break,
                (_, reader) => {
                    drawn += 1;
                    let text = match reader {
                        // Drawn as big as it needs to be.
                        Some(reader) => recognise(reader, &draw(&pdf, n, |w, h| to_read(w, h, READ_AT))?, 1.0)?,
                        None => String::new(),
                    };
                    Page { text, guessed: true }
                }
            };
            long += page.text.chars().count();
            if long > room && !pages.is_empty() {
                break;
            }
            pages.push(page);
        }
        let blind = reader.is_none() && !pages.is_empty() && pages.iter().all(|p| p.guessed);
        Ok((!blind).then_some((pages, all)))
    }

    /// The text in a PDF, a piece for each page: empty for one that is only a picture; none if
    /// it can't be had. As it was taken out the last few times, for the same PDF read on from
    /// further down.
    fn written(bytes: &[u8]) -> Vec<String> {
        use std::hash::{Hash, Hasher};
        use std::sync::{Arc, Mutex};
        static KEPT: Mutex<Vec<(u64, Arc<Vec<String>>)>> = Mutex::new(Vec::new());
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        bytes.hash(&mut hash);
        let key = hash.finish();
        if let Some((_, pages)) = KEPT.locked().iter().find(|(k, _)| *k == key) {
            return pages.to_vec();
        }
        let pages = Arc::new(written_apart(bytes).unwrap_or_default());
        let mut kept = KEPT.locked();
        kept.insert(0, (key, pages.clone()));
        kept.truncate(4);
        pages.to_vec()
    }

    /// The same by another run of the pet (`serve_written`): the filter is someone else's code
    /// reading whatever the PDF has in it, and if that goes wrong, only that one goes with it.
    #[cfg(not(test))]
    fn written_apart(bytes: &[u8]) -> Result<Vec<String>, String> {
        use std::io::{Read, Write};
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};
        let mut child = Command::new(std::env::current_exe().map_err(|e| e.to_string())?)
            .arg(SERVE_WRITTEN)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
            .spawn()
            .map_err(|e| e.to_string())?;
        let (mut input, mut output) = (child.stdin.take().ok_or("no stdin")?, child.stdout.take().ok_or("no stdout")?);
        let bytes = bytes.to_vec();
        // Each on a thread of its own: one that hangs is let go of with the run.
        std::thread::spawn(move || input.write_all(&bytes).or_log("hand a PDF over"));
        let (tell, told) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut said = Vec::new();
            tell.send(output.read_to_end(&mut said).map(|_| said)).ok();
        });
        // How long that has.
        let said = told.recv_timeout(std::time::Duration::from_secs(30));
        child.kill().ok(); // done by now, or never to be
        child.wait().or_log("wait for the PDF text");
        let said = said.map_err(|_| "taking the text out took too long".to_owned())?.map_err(|e| e.to_string())?;
        serde_json::from_slice(&said).map_err(|e| e.to_string())
    }

    /// A test is no pet to run, so it's done here.
    #[cfg(test)]
    fn written_apart(bytes: &[u8]) -> Result<Vec<String>, String> {
        written_here(bytes).map_err(|e| e.to_string())
    }

    /// What a run with `SERVE_WRITTEN` does: the PDF comes in, the pieces of its text go out.
    pub fn serve_written() {
        use std::io::{Read, Write};
        let mut bytes = Vec::new();
        if std::io::stdin().read_to_end(&mut bytes).is_err() {
            return;
        }
        let pages = written_here(&bytes).unwrap_or_default();
        let said = serde_json::to_vec(&pages).unwrap_or_default();
        std::io::stdout().write_all(&said).ok();
    }

    /// The same as `written`, done in this run.
    fn written_here(bytes: &[u8]) -> windows::core::Result<Vec<String>> {
        // Safety: plain COM calls, in the process-wide apartment, kept for the rest of the run.
        unsafe {
            static MTA: std::sync::Once = std::sync::Once::new();
            MTA.call_once(|| {
                windows::Win32::System::Com::CoIncrementMTAUsage().or_log("join COM's process-wide apartment");
            });
            let filter: IFilter = CoCreateInstance(&PDF_FILTER, None, CLSCTX_INPROC_SERVER)?;
            let stream = SHCreateMemStream(Some(bytes)).ok_or(E_FAIL)?;
            filter.cast::<IInitializeWithStream>()?.Initialize(&stream, STGM_READ.0)?;
            let mut flags = 0;
            windows::core::HRESULT(filter.Init(0, &[], &mut flags)).ok()?;
            let mut pages = Vec::new();
            let mut chunk = STAT_CHUNK::default();
            while filter.GetChunk(&mut chunk) >= 0 {
                // The others are its title, author and such.
                if chunk.flags.0 & CHUNK_TEXT.0 == 0 {
                    continue;
                }
                let mut page = Vec::new();
                loop {
                    let mut part = [0u16; 4096];
                    let mut n = part.len() as u32;
                    let done = filter.GetText(&mut n, PWSTR(part.as_mut_ptr()));
                    if done < 0 {
                        break;
                    }
                    page.extend_from_slice(&part[..(n as usize).min(part.len())]);
                    if done == FILTER_S_LAST_TEXT.0 || n == 0 {
                        break;
                    }
                }
                pages.push(String::from_utf16_lossy(&page).replace('\0', ""));
            }
            Ok(pages)
        }
    }

    /// The size (px) something `w` by `h` is recognised at, no more than `most` times bigger.
    fn to_read(w: f64, h: f64, most: f64) -> (i32, i32) {
        let scale = (READ_EDGE / w.max(h)).min(most);
        (((w * scale) as i32).max(1), ((h * scale) as i32).max(1))
    }

    /// What is written in the picture in `stream`, line by line, made bigger by no more than
    /// `most` times first.
    fn recognise(reader: &OcrEngine, stream: &InMemoryRandomAccessStream, most: f64) -> windows::core::Result<String> {
        let decoder = BitmapDecoder::CreateAsync(stream)?.join()?;
        let (w, h) = (decoder.PixelWidth()? as f64, decoder.PixelHeight()? as f64);
        let how = scaled(to_read(w, h, most))?;
        let picture: SoftwareBitmap = decoder
            .GetSoftwareBitmapTransformedAsync(
                BitmapPixelFormat::Bgra8,
                BitmapAlphaMode::Premultiplied,
                &how,
                ExifOrientationMode::RespectExifOrientation,
                ColorManagementMode::ColorManageToSRgb,
            )?
            .join()?;
        let mut text = String::new();
        for line in reader.RecognizeAsync(&picture)?.join()?.Lines()? {
            for word in line.Words()? {
                let word = word.Text()?.to_string();
                // It takes each Chinese character for a word.
                let wide = |c: Option<char>| c.is_none_or(|c| c == '\n' || c >= '\u{2e80}');
                if !wide(text.chars().last()) && !wide(word.chars().next()) {
                    text.push(' ');
                }
                text += &word;
            }
            text.push('\n');
        }
        Ok(text.trim_end().to_owned())
    }

    fn scaled((w, h): (i32, i32)) -> windows::core::Result<BitmapTransform> {
        let how = BitmapTransform::new()?;
        how.SetScaledWidth(w as u32)?;
        how.SetScaledHeight(h as u32)?;
        how.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
        Ok(how)
    }

    fn failed(what: &str, e: windows::core::Error, say: &str) -> String {
        crate::log::error(format_args!("chat, {what}: {e}"));
        say.to_owned()
    }

    fn open(bytes: &[u8]) -> windows::core::Result<PdfDocument> {
        PdfDocument::LoadFromStreamAsync(&stream(bytes)?)?.join()
    }

    /// Page `n` (the first is 0) of a PDF as a picture, as big as `to` has it.
    fn draw(pdf: &PdfDocument, n: usize, to: impl Fn(f64, f64) -> (i32, i32)) -> windows::core::Result<InMemoryRandomAccessStream> {
        let page = pdf.GetPage(n as u32)?;
        let size = page.Size()?;
        let (w, h) = to(size.Width as f64, size.Height as f64);
        let how = PdfPageRenderOptions::new()?;
        how.SetDestinationWidth(w as u32)?;
        how.SetDestinationHeight(h as u32)?;
        let on = InMemoryRandomAccessStream::new()?;
        page.RenderWithOptionsToStreamAsync(&on, &how)?.join()?;
        Ok(on)
    }

    fn stream(bytes: &[u8]) -> windows::core::Result<InMemoryRandomAccessStream> {
        let stream = InMemoryRandomAccessStream::new()?;
        let writer = DataWriter::CreateDataWriter(&stream)?;
        writer.WriteBytes(bytes)?;
        writer.StoreAsync()?.join()?;
        writer.DetachStream()?;
        stream.Seek(0)?;
        Ok(stream)
    }

    /// The picture in `stream` the right way up, on white where it is see-through.
    fn decode(stream: &InMemoryRandomAccessStream) -> windows::core::Result<Pixels> {
        let decoder = BitmapDecoder::CreateAsync(stream)?.join()?;
        // It is scaled before it is turned.
        let (w, h) = fit(decoder.PixelWidth()? as f64, decoder.PixelHeight()? as f64, 1.0);
        let turned = decoder.OrientedPixelWidth()? != decoder.PixelWidth()?;
        let how = scaled((w, h))?;
        let pixels = decoder
            .GetPixelDataTransformedAsync(
                BitmapPixelFormat::Bgra8,
                BitmapAlphaMode::Straight,
                &how,
                ExifOrientationMode::RespectExifOrientation,
                ColorManagementMode::ColorManageToSRgb,
            )?
            .join()?;
        let mut bgra = pixels.DetachPixelData()?.to_vec();
        for p in bgra.as_chunks_mut::<4>().0.iter_mut().filter(|p| p[3] < 255) {
            let a = p[3] as u32;
            for c in &mut p[..3] {
                *c = ((*c as u32 * a + 255 * (255 - a)) / 255) as u8;
            }
        }
        Ok(if turned { (bgra, h, w) } else { (bgra, w, h) })
    }
}

#[cfg(not(windows))]
pub fn picture(_bytes: &[u8]) -> Result<Vec<u8>, String> {
    Err("这个系统上还看不了图片".into())
}

#[cfg(not(windows))]
pub fn pages(_bytes: &[u8], _from: usize, _most: usize) -> Result<(Vec<Vec<u8>>, usize), String> {
    Err("这个系统上还看不了 PDF".into())
}

#[cfg(not(windows))]
pub fn picture_words(_bytes: &[u8]) -> Result<Option<String>, String> {
    Ok(None)
}

#[cfg(not(windows))]
pub fn page_words(_bytes: &[u8], _from: usize, _room: usize, _most: usize) -> Result<Option<(Vec<Page>, usize)>, String> {
    Ok(None)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// How wide and high a JPEG is, by its frame header.
    fn size(jpeg: &[u8]) -> (u16, u16) {
        let at = jpeg.windows(2).position(|w| w == [0xff, 0xc0]).unwrap();
        let half = |i: usize| u16::from_be_bytes([jpeg[at + i], jpeg[at + i + 1]]);
        (half(7), half(5))
    }

    #[test]
    fn a_big_picture_is_made_smaller() {
        // A 24-bit BMP, all black.
        let (w, h) = (3000u32, 1500u32);
        let data = (w * 3).next_multiple_of(4) * h;
        let mut bmp = b"BM".to_vec();
        for n in [54 + data, 0, 54, 40, w, h, 1 | 24 << 16, 0, data, 0, 0, 0, 0] {
            bmp.extend(n.to_le_bytes());
        }
        bmp.resize((54 + data) as usize, 0);
        assert_eq!(size(&picture(&bmp).unwrap()), (1516, 758));
        assert!(picture(b"nothing").is_err());
    }

    /// A PDF of three pages, the last on its side, each with its number written on it.
    fn three_pages() -> String {
        pdf_of(None)
    }

    /// The same, with nothing written on page `blank`, as on one that was scanned.
    fn pdf_of(blank: Option<usize>) -> String {
        let page = |n: usize, size: &str| {
            format!("<</Type/Page/Parent 2 0 R/MediaBox[0 0 {size}]/Contents {} 0 R/Resources<</Font<</F 9 0 R>>>>>>", n + 5)
        };
        let words = |n: usize| {
            let draw = if blank == Some(n) { String::new() } else { format!("BT /F 24 Tf 72 400 Td (This is page {n}) Tj ET") };
            format!("<</Length {}>>stream\n{draw}\nendstream ", draw.len())
        };
        let objects = [
            "<</Type/Catalog/Pages 2 0 R>>".to_owned(),
            "<</Type/Pages/Kids[3 0 R 4 0 R 5 0 R]/Count 3>>".to_owned(),
            page(1, "595 842"),
            page(2, "595 842"),
            page(3, "842 595"),
            words(1),
            words(2),
            words(3),
            "<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".to_owned(),
        ];
        let mut pdf = "%PDF-1.4\n".to_owned();
        let mut at = String::new();
        for (i, what) in objects.iter().enumerate() {
            at += &format!("{:010} 00000 n \n", pdf.len());
            pdf += &format!("{} 0 obj{what}endobj\n", i + 1);
        }
        let list = pdf.len();
        pdf + &format!("xref\n0 10\n0000000000 65535 f \n{at}trailer<</Root 1 0 R/Size 10>>\nstartxref\n{list}\n%%EOF\n")
    }

    #[test]
    fn a_pdf_comes_by_the_page() {
        let pdf = three_pages();
        let (some, all) = pages(pdf.as_bytes(), 2, 6).unwrap();
        assert_eq!((some.len(), all), (2, 3));
        let ((uw, uh), (sw, sh)) = (size(&some[0]), size(&some[1]));
        assert!(uw < uh && sw > sh && uh > 1200, "{uw}x{uh} {sw}x{sh}");
        assert!(pages(pdf.as_bytes(), 4, 6).unwrap().0.is_empty());
        assert!(pages(b"nothing", 1, 6).is_err());
    }

    #[test]
    fn the_words_in_a_pdf_are_its_own() {
        let pdf = three_pages();
        let read = |from, room| {
            let (pages, all) = page_words(pdf.as_bytes(), from, room, 0).unwrap().unwrap();
            assert!(all == 3 && pages.iter().all(|p| !p.guessed));
            pages.into_iter().map(|p| p.text).collect::<Vec<_>>()
        };
        assert_eq!(read(2, 100), ["This is page 2", "This is page 3"]);
        // One at least, whatever the room.
        assert_eq!(read(1, 5), ["This is page 1"]);
        assert!(read(4, 100).is_empty());
        assert!(page_words(b"nothing", 1, 100, 0).is_err());
    }

    #[test]
    fn a_page_with_no_words_moves_none_of_the_others() {
        let pdf = pdf_of(Some(2));
        // None recognised: it stops at the page that has no words, or, with no telling whose
        // the words are, at the first.
        let read = |from| {
            page_words(pdf.as_bytes(), from, 100, 0).unwrap().map(|(pages, _)| pages.into_iter().map(|p| p.text).collect::<Vec<_>>())
        };
        let first = read(1).unwrap_or_default();
        assert!(first.is_empty() || first == ["This is page 1"], "{first:?}");
        let last = read(3).unwrap_or_default();
        assert!(last.is_empty() || last == ["This is page 3"], "{last:?}");
    }
}
