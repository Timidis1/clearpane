//! What is inside a file, to be looked at beside the list: the words of a text, the pages of a PDF.
use crate::image::{self, Pixels};
use windows::core::*;
use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
use windows::Storage::StorageFile;
use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Sight {
    /// It may have a picture, which is asked for elsewhere.
    #[default]
    None,
    Text(String),
    /// How wide and high each page is.
    Pages(Vec<(f32, f32)>),
}

/// More of a text than this nobody reads here.
const TEXT: u64 = 256 << 10;
const PAGES: u32 = 500;

pub fn sight(path: &str) -> Sight {
    if !crate::about::here(path) {
        return Sight::None;
    }
    if path.to_lowercase().ends_with(".pdf") {
        return pages(path).map_or(Sight::None, Sight::Pages);
    }
    crate::about::beginning(path, TEXT).map_or(Sight::None, Sight::Text)
}
fn pdf(path: &str) -> Result<PdfDocument> {
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path))?.join()?;
    PdfDocument::LoadFromFileAsync(&file)?.join()
}
fn pages(path: &str) -> Result<Vec<(f32, f32)>> {
    let d = pdf(path)?;
    let size = |n| d.GetPage(n)?.Size();
    (0..d.PageCount()?.min(PAGES)).map(|n| size(n).map(|s| (s.Width.max(1.0), s.Height.max(1.0)))).collect()
}
/// One page of a PDF, so many pixels wide.
pub fn page(path: &str, n: u32, wide: u32) -> Option<Pixels> {
    let draw = || -> Result<Pixels> {
        let p = pdf(path)?.GetPage(n)?;
        let how = PdfPageRenderOptions::new()?;
        how.SetDestinationWidth(wide)?;
        let out = InMemoryRandomAccessStream::new()?;
        p.RenderWithOptionsToStreamAsync(&out, &how)?.join()?;
        let size = out.Size()? as u32;
        let r = DataReader::CreateDataReader(&out.GetInputStreamAt(0)?)?;
        r.LoadAsync(size)?.join()?;
        let mut b = vec![0; size as usize];
        r.ReadBytes(&mut b)?;
        image::decode(&b, 0)
    };
    draw().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A PDF of two empty pages.
    fn paper() -> Vec<u8> {
        let parts =
            ["<</Type/Catalog/Pages 2 0 R>>", "<</Type/Pages/Kids[3 0 R 4 0 R]/Count 2>>", "<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 600]>>", "<</Type/Page/Parent 2 0 R/MediaBox[0 0 600 300]>>"];
        let mut s = String::from("%PDF-1.4\n");
        let mut at = vec![];
        for (n, p) in parts.iter().enumerate() {
            at.push(s.len());
            s += &format!("{} 0 obj{p}endobj\n", n + 1);
        }
        let start = s.len();
        s += "xref\n0 5\n0000000000 65535 f \n";
        at.iter().for_each(|a| s += &format!("{a:010} 00000 n \n"));
        s += &format!("trailer<</Size 5/Root 1 0 R>>\nstartxref\n{start}\n%%EOF");
        s.into_bytes()
    }
    #[test]
    fn texts_and_pages_are_seen() {
        let dir = std::env::temp_dir().join(format!("clearpane-sight-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let put = |name: &str, b: &[u8]| {
            let p = dir.join(name);
            std::fs::write(&p, b).unwrap();
            p.to_string_lossy().into_owned()
        };
        let all = [put("a.pdf", &paper()), put("b.pdf", b"no paper"), put("c.txt", "words\n".repeat(3000).as_bytes()), put("d.bin", &[0, 1, 2])];
        let (tell, told) = std::sync::mpsc::channel();
        crate::fileop::alone(move || {
            let first = page(&all[0], 0, 150).map(|p| (p.w, p.h));
            let _ = tell.send((all.iter().map(|p| sight(p)).collect::<Vec<_>>(), first, page(&all[0], 9, 150).is_none()));
        });
        let (seen, first, none) = told.recv().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let Sight::Pages(p) = &seen[0] else { panic!("{seen:?}") };
        assert!(p.len() == 2 && p[0].0 < p[0].1 && p[1].0 > p[1].1, "{p:?}");
        assert_eq!((first, none), (Some((150, 300)), true));
        assert_eq!((&seen[1], &seen[3]), (&Sight::None, &Sight::None));
        assert!(matches!(&seen[2], Sight::Text(t) if t.len() == 18_000), "all of it, not only the beginning");
    }
}
